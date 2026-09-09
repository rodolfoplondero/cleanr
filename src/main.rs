mod cleaner;
mod packages;
mod targets;

use clap::{Parser, Subcommand};
use cleaner::{clean_dir, human_size, scan_dirs};
use std::path::PathBuf;
use targets::{find, ALL_TARGETS};

#[derive(Parser)]
#[command(name = "cleanr", about = "Clean dev tool caches and temp folders")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// List all known targets, detected status, and size.
    List,
    /// Clean one or more targets. Dry-run unless --force is passed.
    Clean {
        /// Target names to clean (npm, npx, nuget, pip, yarn, pnpm, cargo, gradle, maven, choco, temp)
        targets: Vec<String>,
        /// Clean every target except maven (must be named explicitly)
        #[arg(long)]
        all: bool,
        /// Actually delete files instead of dry-run
        #[arg(long)]
        force: bool,
    },
    /// Scan for UiPath project.json files and tally NuGet package usage.
    Packages {
        /// Root folder to scan (defaults to your user profile folder)
        root: Option<PathBuf>,
        /// Also print the project.json paths using each package
        #[arg(long)]
        show_projects: bool,
    },
}

fn main() {
    let cli = Cli::parse();
    match cli.command {
        Commands::List => list(),
        Commands::Clean {
            targets,
            all,
            force,
        } => clean(targets, all, force),
        Commands::Packages { root, show_projects } => {
            let root = root.unwrap_or_else(|| dirs::home_dir().unwrap_or_default());
            list_packages(&root, show_projects);
        }
    }
}

fn list_packages(root: &PathBuf, show_projects: bool) {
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
    cached.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));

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

fn list() {
    println!("{:<11} {:<9} {:>10}  {}", "TARGET", "DETECTED", "SIZE", "PATH");
    for t in ALL_TARGETS {
        let detected = t.detected();
        let dirs = (t.dirs)();
        let size = if detected {
            human_size(scan_dirs(&dirs).size_bytes)
        } else {
            "-".to_string()
        };
        let paths = if dirs.is_empty() {
            "(native command only)".to_string()
        } else {
            dirs.iter()
                .map(|d| d.display().to_string())
                .collect::<Vec<_>>()
                .join("; ")
        };
        println!(
            "{:<11} {:<9} {:>10}  {}",
            t.name,
            if detected { "yes" } else { "no" },
            size,
            paths
        );
    }
}

fn clean(names: Vec<String>, all: bool, force: bool) {
    let selected: Vec<&cleaner::Target> = if all {
        ALL_TARGETS.iter().filter(|t| t.in_all).collect()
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

    for t in &selected {
        if !t.detected() {
            println!("[{}] not detected, skipping", t.name);
            continue;
        }

        let dirs = (t.dirs)();
        let scan = scan_dirs(&dirs);

        if !force {
            println!(
                "[{}] would remove {} across {} files (dry-run)",
                t.name,
                human_size(scan.size_bytes),
                scan.file_count
            );
            total_bytes += scan.size_bytes;
            continue;
        }

        // Prefer the tool's own cache-clear command when available.
        if t.run_native_clean() {
            println!("[{}] cleaned via native command", t.name);
            total_bytes += scan.size_bytes;
            continue;
        }

        let mut removed_bytes = 0u64;
        let mut skipped = 0u64;
        for dir in &dirs {
            let (b, _f, s) = clean_dir(dir);
            removed_bytes += b;
            skipped += s;
        }
        println!(
            "[{}] removed {} ({} files skipped, in use)",
            t.name,
            human_size(removed_bytes),
            skipped
        );
        total_bytes += removed_bytes;
        total_skipped += skipped;
    }

    if force {
        println!(
            "\nReclaimed {} total ({} files skipped in use)",
            human_size(total_bytes),
            total_skipped
        );
    } else {
        println!(
            "\nDry-run total: {} would be reclaimed. Re-run with --force to delete.",
            human_size(total_bytes)
        );
    }
}
