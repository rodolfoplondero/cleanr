mod cleaner;
#[cfg(feature = "gui")]
mod gui;
mod packages;
mod targets;

use clap::{Parser, Subcommand};
use cleaner::{human_size, scan_dirs, CleanOutcome, OpenAppAction, TargetGroup};
use comfy_table::{
    presets::UTF8_FULL, Cell, CellAlignment, ColumnConstraint, ContentArrangement, Table, Width,
};
use indicatif::{ProgressBar, ProgressStyle};
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use targets::{find, reset_project_cache, ALL_TARGETS};

#[derive(Parser)]
#[command(
    name = "cleanr",
    about = "Clean dev tool caches and temp folders. Without a command, opens the window.",
    // Without the window feature there is nothing to open, so a command is required.
    subcommand_required = cfg!(not(feature = "gui")),
    arg_required_else_help = cfg!(not(feature = "gui"))
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// List all known targets, detected status, and size.
    List,
    /// Clean one or more targets. Dry-run unless --force is passed.
    Clean {
        /// Target names to clean; run `cleanr list` to see them all
        targets: Vec<String>,
        /// Clean every default target (opt-in ones like maven, venv or node_modules must be named explicitly)
        #[arg(long)]
        all: bool,
        /// Actually delete files instead of dry-run
        #[arg(long)]
        force: bool,
        /// Targets to leave out of --all, comma separated. `browsers` stands for chrome, edge,
        /// brave, island and firefox.
        #[arg(long, value_delimiter = ',')]
        except: Vec<String>,
        /// Never ask about open apps: leave them running and skip the files they hold open.
        /// For scheduled runs.
        #[arg(long)]
        unattended: bool,
    },
    /// Scan for UiPath project.json files and tally NuGet package usage.
    Packages {
        /// Root folder to scan (defaults to your user profile folder)
        root: Option<PathBuf>,
        /// Also print the project.json paths using each package
        #[arg(long)]
        show_projects: bool,
    },
    /// Open the desktop UI.
    #[cfg(feature = "gui")]
    Gui,
}

fn main() {
    let cli = Cli::parse();
    #[cfg(feature = "gui")]
    let Some(command) = cli.command else {
        hide_console();
        open_window();
        return;
    };
    #[cfg(not(feature = "gui"))]
    let Some(command) = cli.command else { return };
    match command {
        Commands::List => list(),
        Commands::Clean {
            targets,
            all,
            force,
            except,
            unattended,
        } => clean(targets, all, force, except, unattended),
        Commands::Packages { root, show_projects } => {
            let root = root.unwrap_or_else(|| dirs::home_dir().unwrap_or_default());
            list_packages(&root, show_projects);
        }
        #[cfg(feature = "gui")]
        Commands::Gui => open_window(),
    }
}

#[cfg(feature = "gui")]
fn open_window() {
    if let Err(e) = gui::run() {
        eprintln!("Failed to start UI: {e}");
        std::process::exit(1);
    }
}

/// Double-clicking the exe opens a console too; drop it so only the window shows.
#[cfg(all(feature = "gui", windows))]
fn hide_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn FreeConsole() -> i32;
    }
    // SAFETY: plain Win32 call with no arguments; failing just leaves the console attached.
    unsafe {
        FreeConsole();
    }
}

#[cfg(all(feature = "gui", not(windows)))]
fn hide_console() {}

fn list_packages(root: &Path, show_projects: bool) {
    println!("Scanning {} for project.json files...\n", root.display());
    let usages = packages::scan_packages(root);

    if usages.is_empty() {
        println!("No UiPath project.json dependencies found under {}.", root.display());
        return;
    }

    const MAX_VERSIONS_SHOWN: usize = 9;

    for u in &usages {
        println!("{}  ({} projects)", u.name, u.projects.len());

        let mut versions: Vec<(&String, &u32)> = u.version_counts.iter().collect();
        versions.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));

        println!("    {:<32} {:>8}", "VERSION", "PROJECTS");
        for (v, c) in versions.iter().take(MAX_VERSIONS_SHOWN) {
            println!("    {v:<32} {c:>8}");
        }
        if versions.len() > MAX_VERSIONS_SHOWN {
            let rest = versions.len() - MAX_VERSIONS_SHOWN;
            println!("    (+{rest} more version{})", if rest == 1 { "" } else { "s" });
        }

        if show_projects {
            for p in &u.projects {
                println!("    - {}", p.display());
            }
        }
        println!();
    }

    println!(
        "{} distinct packages across scanned projects.",
        usages.len()
    );

    let nuget_dir = dirs::home_dir().unwrap_or_default().join(".nuget").join("packages");
    if !nuget_dir.exists() {
        println!("\nNo .nuget\\packages cache found at {}.", nuget_dir.display());
        return;
    }

    let used_index = packages::used_version_index(&usages);
    let mut cached = packages::scan_nuget_cache(&nuget_dir);
    cached.sort_by_key(|b| std::cmp::Reverse(b.size_bytes));

    println!(
        "\n--- .nuget\\packages cache ({}) ---",
        nuget_dir.display()
    );
    println!("{:<55} {:>10}  {:<9}  VERSIONS CACHED", "PACKAGE", "SIZE", "STATUS");

    let mut unused_bytes = 0u64;
    let mut unused_count = 0u32;

    for pkg in &cached {
        let status = packages::cache_status(pkg, &used_index);
        let status_label = match status {
            packages::CacheUsageStatus::Used => "used",
            packages::CacheUsageStatus::StaleVersion => "stale",
            packages::CacheUsageStatus::Unused => {
                unused_bytes += pkg.size_bytes;
                unused_count += 1;
                "UNUSED"
            }
        };
        println!(
            "{:<55} {:>10}  {:<9}  {}",
            pkg.id,
            human_size(pkg.size_bytes),
            status_label,
            pkg.versions.join(", ")
        );
    }

    println!(
        "\n{unused_count} package(s) totally unused by any scanned project — {} reclaimable.\n\
         'stale' = package used, but not the cached version — safe to remove that version's folder manually.\n\
         (`cleanr clean nuget --force` clears the whole cache; this list is for manual, package-level pruning.)",
        human_size(unused_bytes)
    );
}

fn make_table(headers: &[&str], fixed_widths: &[u16]) -> Table {
    let mut table = Table::new();
    table
        .load_preset(UTF8_FULL)
        .set_content_arrangement(ContentArrangement::DynamicFullWidth)
        .set_width(120)
        .set_header(headers.iter().copied());
    for (i, &w) in fixed_widths.iter().enumerate() {
        if let Some(col) = table.column_mut(i) {
            col.set_constraint(ColumnConstraint::UpperBoundary(Width::Fixed(w)));
        }
    }
    table
}

fn list() {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    reset_project_cache();
    let spinner = ProgressBar::new_spinner();
    spinner.set_style(ProgressStyle::with_template("{spinner} scanning {msg}").unwrap());

    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<(&str, bool, u64, String)>> =
        Mutex::new(Vec::with_capacity(ALL_TARGETS.len()));
    let workers = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .clamp(2, 8);

    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some(t) = ALL_TARGETS.get(next.fetch_add(1, Relaxed)) {
                    spinner.set_message(t.name);
                    spinner.tick();
                    let detected = t.detected();
                    let dirs = (t.dirs)();
                    let size_bytes = if detected { scan_dirs(&dirs).size_bytes } else { 0 };
                    let paths = if dirs.is_empty() {
                        "(native command only)".to_string()
                    } else {
                        dirs.iter()
                            .map(|d| d.display().to_string())
                            .collect::<Vec<_>>()
                            .join("; ")
                    };
                    results
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push((t.name, detected, size_bytes, paths));
                }
            });
        }
    });
    spinner.finish_and_clear();

    let mut rows = results.into_inner().unwrap_or_else(|e| e.into_inner());
    rows.sort_by_key(|(_, _, size_bytes, _)| std::cmp::Reverse(*size_bytes));

    let mut table = make_table(&["Target", "Detected", "Size", "Path"], &[12, 9, 11]);

    for (name, detected, size_bytes, paths) in rows {
        let size = if detected {
            human_size(size_bytes)
        } else {
            "-".to_string()
        };
        table.add_row(vec![
            Cell::new(name),
            Cell::new(if detected { "yes" } else { "no" }),
            Cell::new(size).set_alignment(CellAlignment::Right),
            Cell::new(paths),
        ]);
    }

    println!("{table}");
}

/// Ask what to do about apps holding a target's files open. Without a terminal, clean anyway.
fn ask_open_apps(target: &str, open: &[&str]) -> OpenAppAction {
    if !std::io::stdin().is_terminal() {
        return OpenAppAction::Ignore;
    }
    let labels: Vec<&str> = open.iter().map(|a| targets::app_label(a)).collect();
    println!("\n{target}: {} is open and uses these files.", labels.join(", "));
    loop {
        print!("  [c]lose it  [f]orce close (unsaved work is lost)  [i]gnore (skip files in use)  [s]kip target > ");
        let _ = std::io::stdout().flush();
        let mut answer = String::new();
        if std::io::stdin().read_line(&mut answer).unwrap_or(0) == 0 {
            return OpenAppAction::Ignore;
        }
        match answer.trim().to_lowercase().as_str() {
            "c" | "close" => return OpenAppAction::Close,
            "f" | "force" => return OpenAppAction::ForceClose,
            "i" | "ignore" => return OpenAppAction::Ignore,
            "s" | "skip" => return OpenAppAction::Skip,
            _ => {}
        }
    }
}

fn clean(names: Vec<String>, all: bool, force: bool, except: Vec<String>, unattended: bool) {
    let mut skip: Vec<String> = vec![];
    for e in except {
        let e = e.trim().to_lowercase();
        if e == "browsers" {
            skip.extend(
                ALL_TARGETS
                    .iter()
                    .filter(|t| t.group == TargetGroup::Browser)
                    .map(|t| t.name.to_string()),
            );
        } else if find(&e).is_some() {
            skip.push(e);
        } else {
            eprintln!("Unknown target in --except: {e}");
            std::process::exit(1);
        }
    }
    let selected: Vec<&cleaner::Target> = if all {
        ALL_TARGETS
            .iter()
            .filter(|t| t.in_all && !skip.iter().any(|s| s == t.name))
            .collect()
    } else {
        names
            .iter()
            .filter_map(|n| match find(n) {
                Some(t) => Some(t),
                None => {
                    eprintln!("Unknown target: {n}");
                    None
                }
            })
            .collect()
    };

    if selected.is_empty() {
        eprintln!("No targets selected. Use `cleanr list` to see available targets.");
        std::process::exit(1);
    }

    let mut total_bytes = 0u64;
    let mut total_skipped = 0u64;
    let mut rows: Vec<(&str, String, String)> = vec![];

    let bar = ProgressBar::new(selected.len() as u64);
    bar.set_style(
        ProgressStyle::with_template("{bar:40.cyan/blue} {pos}/{len} {msg}")
            .unwrap()
            .progress_chars("##-"),
    );

    let mut running = if force { cleaner::running_processes() } else { Default::default() };

    for t in &selected {
        bar.set_message(t.name);
        let open = t.open_apps(&running);
        let outcome = if open.is_empty() {
            t.clean(force)
        } else {
            let action = if unattended {
                OpenAppAction::Ignore
            } else {
                bar.suspend(|| ask_open_apps(t.name, &open))
            };
            let outcome = t.clean_with_open_apps(&open, action);
            // Closing apps changes what's running for the targets still to come (e.g. office after outlook).
            running = cleaner::running_processes();
            outcome
        };
        let size = match outcome {
            CleanOutcome::NotDetected => "-".to_string(),
            CleanOutcome::ReportOnly { bytes, .. } => human_size(bytes),
            _ => human_size(outcome.bytes()),
        };
        rows.push((t.name, size, outcome.describe()));
        total_bytes += outcome.bytes();
        total_skipped += outcome.skipped();
        bar.inc(1);
    }
    bar.finish_and_clear();

    let mut table = make_table(&["Target", "Size", "Result"], &[12, 11]);
    for (name, size, result) in rows {
        table.add_row(vec![
            Cell::new(name),
            Cell::new(size).set_alignment(CellAlignment::Right),
            Cell::new(result),
        ]);
    }
    println!("{table}");

    if force {
        println!(
            "Reclaimed {} total ({} files skipped in use)",
            human_size(total_bytes),
            total_skipped
        );
    } else {
        println!(
            "Dry-run total: {} would be reclaimed. Re-run with --force to delete.",
            human_size(total_bytes)
        );
    }
}
