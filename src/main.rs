mod cleaner;
mod disk;
mod docker;
mod duplicates;
mod explorer;
mod git;
#[cfg(feature = "gui")]
mod gui;
mod history;
mod large_files;
mod models;
mod packages;
mod projects;
mod schedule;
mod settings;
mod targets;
mod trash;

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
    /// Scan for Git repositories and run `git gc` to compress `.git` folders. Dry-run unless --force is passed.
    Git {
        /// Root folder to scan (defaults to your user profile folder)
        root: Option<PathBuf>,
        /// Actually run `git gc` instead of dry-run
        #[arg(long)]
        force: bool,
        /// Pass `--aggressive` to `git gc` (recalculates deltas for deeper compression; slower)
        #[arg(long)]
        aggressive: bool,
    },
    /// Find stale project build/dependency folders (node_modules, target, .venv, bin/obj, .next, etc.).
    Projects {
        /// Root folder to scan (defaults to your user profile folder)
        root: Option<PathBuf>,
        /// Only include projects untouched for at least this many days (0 = all)
        #[arg(long, default_value_t = 30)]
        days: u64,
        /// Actually delete matching artifact folders instead of dry-run
        #[arg(long)]
        force: bool,
    },
    /// Find large and/or old files (defaults to your Downloads folder).
    Large {
        /// Root folder to scan (defaults to Downloads)
        root: Option<PathBuf>,
        /// Minimum file size in MB
        #[arg(long, default_value_t = 100)]
        min_mb: u64,
        /// Minimum age in days (0 = any age)
        #[arg(long, default_value_t = 0)]
        days: u64,
        /// Actually delete matching files instead of dry-run
        #[arg(long)]
        force: bool,
    },
    /// Find identical duplicate files using size + SHA-256 hashing (defaults to Downloads).
    Duplicates {
        /// Root folder to scan (defaults to Downloads)
        root: Option<PathBuf>,
        /// Minimum file size in MB
        #[arg(long, default_value_t = 1)]
        min_mb: u64,
        /// Delete duplicate copies (keeps the first/shortest path in each group)
        #[arg(long)]
        force: bool,
    },
    /// List and compact WSL2 / Docker Desktop `.vhdx` virtual disks (compacting requires admin).
    Vhdx {
        /// Actually compact discovered `.vhdx` disks (runs `wsl --shutdown` + `diskpart`)
        #[arg(long)]
        force: bool,
    },
    /// Transparently compress a folder or file on NTFS using LZX (`compact.exe /c /exe:lzx`).
    Compact {
        /// Folder or file to compress
        path: PathBuf,
        /// Actually apply compression instead of measuring logical vs on-disk size
        #[arg(long)]
        force: bool,
        /// Decompress instead of compress (`compact.exe /u`)
        #[arg(long)]
        uncompact: bool,
    },
    /// Inspect disk usage for a folder (top space consumers).
    Explore {
        /// Folder to analyze (defaults to your user profile folder)
        path: Option<PathBuf>,
    },
    /// List locally cached AI models (Ollama, HuggingFace, PyTorch) and their sizes.
    Models,
    /// Inspect Docker build cache, images, and volumes.
    Docker,
    /// Show the history of disk space reclaimed by cleanr.
    History,
    /// View, enable, or disable the daily Windows scheduled cleanup task.
    Schedule {
        /// Enable daily cleanup at HH:MM (24-hour format, e.g. 09:00)
        #[arg(long)]
        enable: Option<String>,
        /// Disable and remove the daily cleanup task
        #[arg(long)]
        disable: bool,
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
        Commands::Git {
            root,
            force,
            aggressive,
        } => {
            let root = root.unwrap_or_else(|| dirs::home_dir().unwrap_or_default());
            run_git(&root, force, aggressive);
        }
        Commands::Projects { root, days, force } => {
            let root = root.unwrap_or_else(|| dirs::home_dir().unwrap_or_default());
            run_projects(&root, days, force);
        }
        Commands::Large {
            root,
            min_mb,
            days,
            force,
        } => {
            let root = root.unwrap_or_else(large_files::default_root);
            run_large(&root, min_mb, days, force);
        }
        Commands::Duplicates {
            root,
            min_mb,
            force,
        } => {
            let root = root.unwrap_or_else(duplicates::default_root);
            run_duplicates(&root, min_mb, force);
        }
        Commands::Vhdx { force } => run_vhdx(force),
        Commands::Compact {
            path,
            force,
            uncompact,
        } => run_compact(&path, force, uncompact),
        Commands::Explore { path } => {
            let path = path.unwrap_or_else(|| dirs::home_dir().unwrap_or_default());
            run_explore(&path);
        }
        Commands::Models => run_models(),
        Commands::Docker => run_docker(),
        Commands::History => run_history(),
        Commands::Schedule { enable, disable } => run_schedule(enable, disable),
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
        history::record("clean", total_bytes, format!("{} target(s)", selected.len()));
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

fn run_git(root: &Path, force: bool, aggressive: bool) {
    if force && !git::git_installed() {
        eprintln!("git is not installed or not on PATH.");
        std::process::exit(1);
    }

    let spinner = ProgressBar::new_spinner();
    spinner.set_style(ProgressStyle::with_template("{spinner} {msg}").unwrap());
    spinner.enable_steady_tick(std::time::Duration::from_millis(100));
    spinner.set_message(format!("scanning {} for Git repositories...", root.display()));
    let repos = git::scan_git_repos(root);
    spinner.finish_and_clear();

    if repos.is_empty() {
        println!("No Git repositories found under {}.", root.display());
        return;
    }

    if !force {
        let mut table = make_table(&["Repository", ".git Size", "Loose", "Status", "Path"], &[22, 11, 11, 20]);
        let mut total_git = 0u64;
        let mut total_loose = 0u64;
        let mut busy_count = 0usize;

        for r in &repos {
            total_git += r.git_size_bytes;
            total_loose += r.loose_bytes;
            let status = match &r.busy_reason {
                Some(reason) => {
                    busy_count += 1;
                    format!("busy ({reason})")
                }
                None => "ready".to_string(),
            };
            let loose = if r.loose_bytes > 0 {
                human_size(r.loose_bytes)
            } else {
                "-".to_string()
            };
            table.add_row(vec![
                Cell::new(&r.name),
                Cell::new(human_size(r.git_size_bytes)).set_alignment(CellAlignment::Right),
                Cell::new(loose).set_alignment(CellAlignment::Right),
                Cell::new(status),
                Cell::new(r.path.display().to_string()),
            ]);
        }

        println!("{table}");
        println!(
            "Found {} repository(ies) — {} total in .git ({} loose{}).",
            repos.len(),
            human_size(total_git),
            human_size(total_loose),
            if busy_count > 0 {
                format!(", {busy_count} busy/skipped")
            } else {
                String::new()
            }
        );
        println!("Dry-run only. Re-run with --force to run `git gc` (add --aggressive for deeper compression).");
        return;
    }

    let bar = ProgressBar::new(repos.len() as u64);
    bar.set_style(
        ProgressStyle::with_template("{bar:40.cyan/blue} {pos}/{len} {msg}")
            .unwrap()
            .progress_chars("##-"),
    );

    let mut total_reclaimed = 0u64;
    let mut skipped = 0usize;
    let mut failed = 0usize;
    let mut table = make_table(&["Repository", "Before", "After", "Result"], &[24, 11, 11]);

    for r in &repos {
        bar.set_message(r.name.clone());
        let outcome = git::run_gc(r, aggressive);
        total_reclaimed += outcome.reclaimed_bytes();
        let (before, after) = match &outcome {
            git::GcOutcome::Success {
                before_bytes,
                after_bytes,
            } => (human_size(*before_bytes), human_size(*after_bytes)),
            git::GcOutcome::Skipped { .. } => {
                skipped += 1;
                (human_size(r.git_size_bytes), "-".to_string())
            }
            git::GcOutcome::Failed { .. } => {
                failed += 1;
                (human_size(r.git_size_bytes), "-".to_string())
            }
        };
        table.add_row(vec![
            Cell::new(&r.name),
            Cell::new(before).set_alignment(CellAlignment::Right),
            Cell::new(after).set_alignment(CellAlignment::Right),
            Cell::new(outcome.describe()),
        ]);
        bar.inc(1);
    }
    bar.finish_and_clear();

    println!("{table}");
    println!(
        "Reclaimed {} across {} repository(ies) ({} skipped, {} failed).",
        human_size(total_reclaimed),
        repos.len(),
        skipped,
        failed
    );
}

fn run_projects(root: &Path, min_days: u64, force: bool) {
    let spinner = ProgressBar::new_spinner();
    spinner.set_style(ProgressStyle::with_template("{spinner} {msg}").unwrap());
    spinner.enable_steady_tick(std::time::Duration::from_millis(100));
    spinner.set_message(format!("scanning {} for project artifacts...", root.display()));
    let all = projects::scan_project_artifacts(root);
    spinner.finish_and_clear();

    let matched: Vec<_> = all
        .into_iter()
        .filter(|a| a.days_inactive >= min_days)
        .collect();

    if matched.is_empty() {
        println!(
            "No project artifacts inactive for >= {min_days} day(s) found under {}.",
            root.display()
        );
        return;
    }

    if !force {
        let mut table = make_table(&["Project", "Kind", "Size", "Inactive", "Path"], &[22, 13, 11, 10]);
        let mut total = 0u64;
        for a in &matched {
            total += a.size_bytes;
            table.add_row(vec![
                Cell::new(&a.project_name),
                Cell::new(a.kind),
                Cell::new(human_size(a.size_bytes)).set_alignment(CellAlignment::Right),
                Cell::new(format!("{}d", a.days_inactive)).set_alignment(CellAlignment::Right),
                Cell::new(a.path.display().to_string()),
            ]);
        }
        println!("{table}");
        println!(
            "Dry-run: {} across {} artifact folder(s) (inactive >= {min_days}d). Re-run with --force to delete.",
            human_size(total),
            matched.len()
        );
        return;
    }

    let bar = ProgressBar::new(matched.len() as u64);
    bar.set_style(
        ProgressStyle::with_template("{bar:40.cyan/blue} {pos}/{len} {msg}")
            .unwrap()
            .progress_chars("##-"),
    );
    let (mut total_bytes, mut total_skipped) = (0u64, 0u64);
    for a in &matched {
        bar.set_message(format!("{}/{}", a.project_name, a.kind));
        let (b, s) = projects::remove_artifact(&a.path);
        total_bytes += b;
        total_skipped += s;
        bar.inc(1);
    }
    bar.finish_and_clear();
    println!(
        "Removed {} across {} artifact folder(s) ({} files skipped in use).",
        human_size(total_bytes),
        matched.len(),
        total_skipped
    );
}

fn run_large(root: &Path, min_mb: u64, min_days: u64, force: bool) {
    let min_bytes = min_mb.saturating_mul(1024 * 1024);
    let spinner = ProgressBar::new_spinner();
    spinner.set_style(ProgressStyle::with_template("{spinner} {msg}").unwrap());
    spinner.enable_steady_tick(std::time::Duration::from_millis(100));
    spinner.set_message(format!(
        "scanning {} for files >= {} MB...",
        root.display(),
        min_mb
    ));
    let files = large_files::scan_large_files(root, min_bytes, min_days);
    spinner.finish_and_clear();

    if files.is_empty() {
        println!(
            "No files >= {min_mb} MB (age >= {min_days}d) found under {}.",
            root.display()
        );
        return;
    }

    if !force {
        let mut table = make_table(&["File", "Size", "Age", "Path"], &[30, 11, 8]);
        let mut total = 0u64;
        for f in &files {
            total += f.size_bytes;
            table.add_row(vec![
                Cell::new(&f.name),
                Cell::new(human_size(f.size_bytes)).set_alignment(CellAlignment::Right),
                Cell::new(format!("{}d", f.age_days)).set_alignment(CellAlignment::Right),
                Cell::new(f.path.display().to_string()),
            ]);
        }
        println!("{table}");
        println!(
            "Dry-run: {} across {} file(s). Re-run with --force to delete.",
            human_size(total),
            files.len()
        );
        return;
    }

    let (mut removed_bytes, mut removed_count, mut failed) = (0u64, 0usize, 0usize);
    for f in &files {
        match large_files::remove_file(&f.path) {
            Ok(b) => {
                removed_bytes += b;
                removed_count += 1;
            }
            Err(_) => failed += 1,
        }
    }
    println!(
        "Removed {} across {} file(s) ({} failed/in use).",
        human_size(removed_bytes),
        removed_count,
        failed
    );
}

fn run_duplicates(root: &Path, min_mb: u64, force: bool) {
    let min_bytes = min_mb.saturating_mul(1024 * 1024);
    let spinner = ProgressBar::new_spinner();
    spinner.set_style(ProgressStyle::with_template("{spinner} {msg}").unwrap());
    spinner.enable_steady_tick(std::time::Duration::from_millis(100));
    spinner.set_message(format!(
        "scanning {} for duplicate files (>= {} MB)...",
        root.display(),
        min_mb
    ));
    let groups = duplicates::scan_duplicates(root, min_bytes);
    spinner.finish_and_clear();

    if groups.is_empty() {
        println!(
            "No duplicate files >= {min_mb} MB found under {}.",
            root.display()
        );
        return;
    }

    let total_reclaimable: u64 = groups.iter().map(|g| g.reclaimable_bytes()).sum();
    let total_dupes: usize = groups.iter().map(|g| g.paths.len() - 1).sum();

    if !force {
        for g in &groups {
            println!(
                "[{}] {} each · {} copies ({} reclaimable)",
                g.hash_short,
                human_size(g.size_bytes),
                g.paths.len(),
                human_size(g.reclaimable_bytes())
            );
            for (idx, p) in g.paths.iter().enumerate() {
                let tag = if idx == 0 { "KEEP" } else { "DUPE" };
                println!("    [{tag}] {}", p.display());
            }
        }
        println!(
            "\nDry-run: {} duplicate file(s) in {} group(s) — {} reclaimable. Re-run with --force to delete copies.",
            total_dupes,
            groups.len(),
            human_size(total_reclaimable)
        );
        return;
    }

    let (mut removed_bytes, mut removed_count, mut failed) = (0u64, 0usize, 0usize);
    for g in &groups {
        for p in g.paths.iter().skip(1) {
            match large_files::remove_file(p) {
                Ok(b) => {
                    removed_bytes += b;
                    removed_count += 1;
                }
                Err(_) => failed += 1,
            }
        }
    }
    println!(
        "Removed {} across {} duplicate file(s) ({} failed/in use).",
        human_size(removed_bytes),
        removed_count,
        failed
    );
}

fn run_vhdx(force: bool) {
    let disks = disk::scan_vhdx();
    if disks.is_empty() {
        println!("No WSL2 or Docker Desktop .vhdx virtual disks found.");
        return;
    }

    if !force {
        let mut table = make_table(&["Disk", "Size", "Path"], &[28, 11]);
        let mut total = 0u64;
        for d in &disks {
            total += d.size_bytes;
            table.add_row(vec![
                Cell::new(&d.name),
                Cell::new(human_size(d.size_bytes)).set_alignment(CellAlignment::Right),
                Cell::new(d.path.display().to_string()),
            ]);
        }
        println!("{table}");
        println!(
            "Found {} virtual disk(s) totaling {}. Re-run as Administrator with --force to compact.",
            disks.len(),
            human_size(total)
        );
        return;
    }

    if !disk::is_admin() {
        eprintln!("Compacting .vhdx disks requires Administrator privileges. Re-run from an elevated terminal.");
        std::process::exit(1);
    }

    let mut table = make_table(&["Disk", "Result"], &[28]);
    let mut reclaimed = 0u64;
    for d in &disks {
        let outcome = disk::compact_vhdx(&d.path);
        reclaimed += outcome.reclaimed_bytes();
        table.add_row(vec![Cell::new(&d.name), Cell::new(outcome.describe())]);
    }
    println!("{table}");
    println!("Reclaimed {} across {} virtual disk(s).", human_size(reclaimed), disks.len());
}

fn run_compact(path: &Path, force: bool, uncompact: bool) {
    if !path.exists() {
        eprintln!("Path does not exist: {}", path.display());
        std::process::exit(1);
    }
    if !force {
        let (logical, on_disk) = disk::measure_disk_usage(path);
        let saved = logical.saturating_sub(on_disk);
        println!("Path:       {}", path.display());
        println!("Logical:    {}", human_size(logical));
        println!("On disk:    {}", human_size(on_disk));
        println!("Compressed: {} saved currently", human_size(saved));
        println!(
            "Dry-run only. Re-run with --force to {} with NTFS LZX.",
            if uncompact { "decompress" } else { "compress" }
        );
        return;
    }
    let outcome = disk::ntfs_compact(path, uncompact);
    history::record("compact", outcome.reclaimed_bytes(), path.display().to_string());
    println!("{}: {}", path.display(), outcome.describe());
}

fn run_explore(path: &Path) {
    let spinner = ProgressBar::new_spinner();
    spinner.set_style(ProgressStyle::with_template("{spinner} {msg}").unwrap());
    spinner.enable_steady_tick(std::time::Duration::from_millis(100));
    spinner.set_message(format!("measuring {}...", path.display()));
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let tree = explorer::scan_tree(path, &cancel);
    spinner.finish_and_clear();

    let Some(root) = tree else {
        println!("Could not read {}.", path.display());
        return;
    };
    let mut table = make_table(&["Name", "Type", "Size", "Share"], &[36, 8, 12]);
    for child in root.children.iter().take(30) {
        let pct = if root.size_bytes > 0 {
            (child.size_bytes as f64 / root.size_bytes as f64) * 100.0
        } else {
            0.0
        };
        table.add_row(vec![
            Cell::new(&child.name),
            Cell::new(if child.is_dir { "dir" } else { "file" }),
            Cell::new(human_size(child.size_bytes)).set_alignment(CellAlignment::Right),
            Cell::new(format!("{pct:.1}%")).set_alignment(CellAlignment::Right),
        ]);
    }
    println!("{table}");
    println!(
        "Total in {}: {} ({} direct entries; showing top 30).",
        root.path.display(),
        human_size(root.size_bytes),
        root.children.len()
    );
}

fn run_models() {
    let found = models::scan_models();
    if found.is_empty() {
        println!("No local Ollama, HuggingFace, or PyTorch models detected.");
        return;
    }
    let mut table = make_table(&["Source", "Model", "Size"], &[14, 52]);
    let mut total = 0u64;
    for m in &found {
        total += m.size_bytes;
        table.add_row(vec![
            Cell::new(m.source.label()),
            Cell::new(&m.name),
            Cell::new(human_size(m.size_bytes)).set_alignment(CellAlignment::Right),
        ]);
    }
    println!("{table}");
    println!(
        "{} model(s) totaling {}. Use the desktop UI (Models & Docker tab) to remove individual models.",
        found.len(),
        human_size(total)
    );
}

fn run_docker() {
    let report = docker::scan_docker();
    if !report.available {
        println!("Docker is not installed or daemon is not running.");
        return;
    }
    println!(
        "Build cache reclaimable: {}",
        if report.build_cache_str.is_empty() {
            "0B"
        } else {
            &report.build_cache_str
        }
    );
    if !report.images.is_empty() {
        let mut table = make_table(&["Image", "ID", "Size"], &[52, 16]);
        for img in &report.images {
            table.add_row(vec![
                Cell::new(&img.repo_tag),
                Cell::new(&img.id),
                Cell::new(&img.size_str).set_alignment(CellAlignment::Right),
            ]);
        }
        println!("\nImages ({}):\n{table}", report.images.len());
    }
    if !report.volumes.is_empty() {
        println!("\nVolumes ({}):", report.volumes.len());
        for v in &report.volumes {
            println!("  {} ({})", v.name, v.driver);
        }
    }
}

fn run_history() {
    let entries = history::load();
    if entries.is_empty() {
        println!("No cleanup history recorded yet.");
        return;
    }
    let total: u64 = entries.iter().map(|e| e.bytes_reclaimed).sum();
    let mut table = make_table(&["When", "Action", "Reclaimed", "Detail"], &[22, 14, 12]);
    for e in entries.iter().rev().take(30) {
        table.add_row(vec![
            Cell::new(history::format_timestamp(e.timestamp_secs)),
            Cell::new(&e.action),
            Cell::new(human_size(e.bytes_reclaimed)).set_alignment(CellAlignment::Right),
            Cell::new(&e.detail),
        ]);
    }
    println!("{table}");
    println!(
        "Total reclaimed across {} run(s): {}.",
        entries.len(),
        human_size(total)
    );
}

fn run_schedule(enable: Option<String>, disable: bool) {
    if disable {
        match schedule::disable_schedule() {
            Ok(msg) => println!("{msg}"),
            Err(e) => {
                eprintln!("Error: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    if let Some(time) = enable {
        match schedule::enable_schedule(&time) {
            Ok(msg) => println!("{msg}"),
            Err(e) => {
                eprintln!("Error: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    let status = schedule::query_schedule();
    println!("Daily schedule ({}): {}", schedule::TASK_NAME, status.detail);
}
