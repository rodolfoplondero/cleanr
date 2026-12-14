mod caches_tab;
mod disk_tab;
mod duplicates_tab;
mod explorer_tab;
mod git_tab;
mod history_tab;
mod large_tab;
mod modals;
mod models_docker_tab;
mod packages_tab;
mod projects_tab;
mod theme;
mod treemap;

use caches_tab::{CachesAction, CachesState, CleanSummary, OpenAppChoice, TargetRow};
use disk_tab::{scan_vhdx_report, DiskAction, DiskState, NtfsMeasurement, VhdxReport};
use duplicates_tab::{
    scan_duplicates_report, DuplicatesAction, DuplicatesRemoveSummary, DuplicatesReport,
    DuplicatesState,
};
use explorer_tab::{ExplorerAction, ExplorerState};
use git_tab::{scan_git_report, GcSummary, GitAction, GitReport, GitState};
use history_tab::{HistoryAction, HistoryState};
use large_tab::{scan_large_report, LargeAction, LargeRemoveSummary, LargeReport, LargeState};
use models_docker_tab::{ModelsDockerAction, ModelsDockerReport, ModelsDockerState};
use packages_tab::{
    scan_package_report, PackageReport, PackagesAction, PackagesState, RemoveSummary,
};
use projects_tab::{
    scan_projects_report, ProjectsAction, ProjectsRemoveSummary, ProjectsReport, ProjectsState,
};
use theme::apply_theme;

use crate::cleaner::{human_size, scan_dirs, CleanOutcome, OpenAppAction};
use crate::disk;
use crate::docker;
use crate::explorer;
use crate::git;
use crate::history;
use crate::models;
use crate::packages;
use crate::projects;
use crate::schedule;
use crate::settings;
use crate::targets::{reset_project_cache, ALL_TARGETS};
use crate::trash;
use eframe::egui;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

pub fn run() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1000.0, 680.0])
            .with_min_inner_size([640.0, 400.0]),
        ..Default::default()
    };
    eframe::run_native(
        "cleanr",
        options,
        Box::new(|cc| {
            let app = App::from_settings(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
}

#[derive(PartialEq, Clone, Copy, Default)]
enum Tab {
    #[default]
    Caches,
    Explorer,
    Projects,
    LargeFiles,
    Duplicates,
    Git,
    Packages,
    ModelsDocker,
    Disk,
    History,
}

/// Messages sent from the background worker thread to the UI.
enum Msg {
    /// What the worker is on now; `step` is (items finished, total items) when the job is countable.
    Progress {
        text: String,
        step: Option<(usize, usize)>,
    },
    Scanned(TargetRow),
    ScanDone,
    Cleaned {
        name: &'static str,
        outcome: CleanOutcome,
    },
    Packages(PackageReport),
    PackagesRemoved(RemoveSummary),
    GitRepos(GitReport),
    GitCompacted {
        path: PathBuf,
        outcome: git::GcOutcome,
    },
    GitDone(GcSummary),
    Projects(ProjectsReport),
    ProjectsRemoved(ProjectsRemoveSummary),
    LargeFiles(LargeReport),
    LargeRemoved(LargeRemoveSummary),
    Duplicates(DuplicatesReport),
    DuplicatesRemoved(DuplicatesRemoveSummary),
    Vhdx(VhdxReport),
    VhdxCompacted {
        path: PathBuf,
        outcome: disk::DiskOutcome,
    },
    NtfsMeasured(NtfsMeasurement),
    NtfsCompacted(disk::DiskOutcome),
    ExplorerTree(explorer::DirNode),
    ModelsDocker(ModelsDockerReport),
    ModelsDockerStatus(String),
    HistoryReloaded(Vec<history::HistoryEntry>),
}

#[derive(Default)]
struct App {
    tab: Tab,
    dark_mode: bool,
    caches: CachesState,
    explorer: ExplorerState,
    packages: PackagesState,
    git: GitState,
    projects: ProjectsState,
    large: LargeState,
    duplicates: DuplicatesState,
    models_docker: ModelsDockerState,
    disk: DiskState,
    history: HistoryState,
    worker: Option<Receiver<Msg>>,
    cancel: Option<Arc<AtomicBool>>,
    status: String,
    /// (items finished, total items) of the running job, for the progress bar.
    progress: Option<(usize, usize)>,
}

/// Measure every target, streaming each row to the UI as soon as it's ready.
fn scan_targets(send: &(dyn Fn(Msg) + Sync), cancel: &AtomicBool) {
    use std::sync::atomic::AtomicUsize;
    reset_project_cache();
    let (next, done, total) = (AtomicUsize::new(0), AtomicUsize::new(0), ALL_TARGETS.len());
    // Disk listing is I/O bound, so several targets are measured at once.
    let workers = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .clamp(2, 8);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while !cancel.load(Relaxed) {
                    let Some(t) = ALL_TARGETS.get(next.fetch_add(1, Relaxed)) else {
                        break;
                    };
                    send(Msg::Progress {
                        text: format!("scanning {}", t.name),
                        step: Some((done.load(Relaxed), total)),
                    });
                    let detected = t.detected();
                    let paths = (t.dirs)();
                    let size_bytes = if detected { scan_dirs(&paths).size_bytes } else { 0 };
                    send(Msg::Scanned(TargetRow {
                        target: t,
                        detected,
                        size_bytes,
                        paths,
                        selected: TargetRow::default_selected(t, detected),
                        result: None,
                    }));
                    let finished = done.fetch_add(1, Relaxed) + 1;
                    send(Msg::Progress {
                        text: format!("scanned {}", t.name),
                        step: Some((finished, total)),
                    });
                }
            });
        }
    });
    send(Msg::ScanDone);
}

impl App {
    fn from_settings(ctx: &egui::Context) -> Self {
        let saved = settings::load();
        let mut app = Self::default();
        app.dark_mode = saved.dark_mode.unwrap_or_else(|| ctx.global_style().visuals.dark_mode);
        ctx.set_visuals(if app.dark_mode {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        });
        apply_theme(ctx);

        app.large.use_recycle_bin = saved.use_recycle_bin;
        app.duplicates.use_recycle_bin = saved.use_recycle_bin;
        if let Some(r) = saved.packages_root {
            app.packages.root = r;
        }
        if let Some(r) = saved.git_root {
            app.git.root = r;
        }
        if let Some(r) = saved.projects_root {
            app.projects.root = r;
        }
        if let Some(r) = saved.large_root {
            app.large.root = r;
        }
        if let Some(r) = saved.duplicates_root {
            app.duplicates.root = r;
        }
        if let Some(r) = saved.explorer_root {
            app.explorer.root = r;
        }
        if let Some(r) = saved.ntfs_path {
            app.disk.ntfs_path = r;
        }
        app
    }

    fn persist_settings(&self) {
        let s = settings::Settings {
            dark_mode: Some(self.dark_mode),
            use_recycle_bin: self.large.use_recycle_bin,
            packages_root: Some(self.packages.root.clone()),
            git_root: Some(self.git.root.clone()),
            projects_root: Some(self.projects.root.clone()),
            large_root: Some(self.large.root.clone()),
            duplicates_root: Some(self.duplicates.root.clone()),
            explorer_root: Some(self.explorer.root.clone()),
            ntfs_path: Some(self.disk.ntfs_path.clone()),
        };
        settings::save(&s);
    }

    fn toggle_theme(&mut self, ctx: &egui::Context) {
        self.dark_mode = !self.dark_mode;
        ctx.set_visuals(if self.dark_mode {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        });
        apply_theme(ctx);
        self.persist_settings();
    }

    fn busy(&self) -> bool {
        self.worker.is_some()
    }

    fn request_cancel(&mut self) {
        if let Some(flag) = &self.cancel {
            flag.store(true, Relaxed);
            self.status = "Cancelling…".to_string();
        }
    }

    fn is_cancelling(&self) -> bool {
        self.cancel.as_ref().is_some_and(|f| f.load(Relaxed))
    }

    /// Run `job` on a background thread; its messages are drained each frame by `poll_worker`.
    fn spawn(
        &mut self,
        ctx: &egui::Context,
        job: impl FnOnce(&(dyn Fn(Msg) + Sync), &AtomicBool) + Send + 'static,
    ) {
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_worker = cancel.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let send = |m: Msg| {
                let _ = tx.send(m);
                ctx.request_repaint();
            };
            job(&send, &cancel_worker);
            ctx.request_repaint();
        });
        self.worker = Some(rx);
        self.cancel = Some(cancel);
    }

    fn poll_worker(&mut self) {
        let Some(rx) = &self.worker else { return };
        loop {
            match rx.try_recv() {
                Ok(Msg::Progress { text, step }) => {
                    self.status = format!("{text}…");
                    self.progress = step;
                }
                Ok(Msg::Scanned(mut row)) => {
                    // Keep the user's selection and last result across rescans.
                    match self
                        .caches
                        .rows
                        .iter_mut()
                        .find(|o| o.target.name == row.target.name)
                    {
                        Some(old) => {
                            row.selected = old.selected && row.detected;
                            row.result = old.result.take();
                            *old = row;
                        }
                        None => self.caches.rows.push(row),
                    }
                }
                Ok(Msg::ScanDone) => {
                    self.caches
                        .rows
                        .sort_by_key(|r| std::cmp::Reverse(r.size_bytes));
                }
                Ok(Msg::Cleaned { name, outcome }) => {
                    if let Some(summary) = &mut self.caches.clean_summary {
                        summary.bytes += outcome.bytes();
                        summary.skipped += outcome.skipped();
                    }
                    if let Some(row) = self.caches.rows.iter_mut().find(|r| r.target.name == name) {
                        row.result = Some(outcome.describe());
                    }
                }
                Ok(Msg::Packages(report)) => {
                    // Drop selections for packages that are no longer cached.
                    let cached: HashSet<&str> = report
                        .cache
                        .iter()
                        .flatten()
                        .map(|(p, _)| p.id.as_str())
                        .collect();
                    self.packages
                        .selected
                        .retain(|id| cached.contains(id.as_str()));
                    self.packages.report = Some(report);
                }
                Ok(Msg::PackagesRemoved(summary)) => {
                    self.packages.remove_summary = Some(summary);
                }
                Ok(Msg::GitRepos(report)) => {
                    let valid: HashSet<PathBuf> = report
                        .repos
                        .iter()
                        .filter(|r| r.busy_reason.is_none())
                        .map(|r| r.path.clone())
                        .collect();
                    self.git.selected.retain(|p| valid.contains(p));
                    self.git.report = Some(report);
                }
                Ok(Msg::GitCompacted { path, outcome }) => {
                    self.git.results.insert(path, outcome);
                }
                Ok(Msg::GitDone(summary)) => {
                    self.git.summary = Some(summary);
                }
                Ok(Msg::Projects(report)) => {
                    let valid: HashSet<PathBuf> =
                        report.artifacts.iter().map(|a| a.path.clone()).collect();
                    self.projects.selected.retain(|p| valid.contains(p));
                    self.projects.report = Some(report);
                }
                Ok(Msg::ProjectsRemoved(summary)) => {
                    self.projects.summary = Some(summary);
                }
                Ok(Msg::LargeFiles(report)) => {
                    let valid: HashSet<PathBuf> =
                        report.files.iter().map(|f| f.path.clone()).collect();
                    self.large.selected.retain(|p| valid.contains(p));
                    self.large.report = Some(report);
                }
                Ok(Msg::LargeRemoved(summary)) => {
                    self.large.summary = Some(summary);
                }
                Ok(Msg::Duplicates(report)) => {
                    let valid: HashSet<PathBuf> = report
                        .groups
                        .iter()
                        .flat_map(|g| g.paths.iter().cloned())
                        .collect();
                    self.duplicates.selected.retain(|p| valid.contains(p));
                    self.duplicates.report = Some(report);
                }
                Ok(Msg::DuplicatesRemoved(summary)) => {
                    self.duplicates.summary = Some(summary);
                }
                Ok(Msg::Vhdx(report)) => {
                    let valid: HashSet<PathBuf> =
                        report.disks.iter().map(|d| d.path.clone()).collect();
                    self.disk.vhdx_selected.retain(|p| valid.contains(p));
                    if self.disk.vhdx_selected.is_empty() && report.is_admin {
                        self.disk.vhdx_selected = valid;
                    }
                    self.disk.vhdx_report = Some(report);
                }
                Ok(Msg::VhdxCompacted { path, outcome }) => {
                    self.disk.vhdx_results.insert(path, outcome);
                }
                Ok(Msg::NtfsMeasured(m)) => {
                    self.disk.ntfs_measurement = Some(m);
                }
                Ok(Msg::NtfsCompacted(outcome)) => {
                    self.disk.ntfs_result = Some(outcome);
                }
                Ok(Msg::ExplorerTree(tree)) => {
                    self.explorer.nav.clear();
                    self.explorer.tree = Some(tree);
                }
                Ok(Msg::ModelsDocker(report)) => {
                    self.models_docker.selected_models.clear();
                    self.models_docker.selected_images.clear();
                    self.models_docker.selected_volumes.clear();
                    self.models_docker.report = Some(report);
                }
                Ok(Msg::ModelsDockerStatus(msg)) => {
                    self.models_docker.status_msg = Some(msg);
                }
                Ok(Msg::HistoryReloaded(entries)) => {
                    self.history.entries = entries;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.cancel = None;
                    self.status.clear();
                    self.progress = None;
                    break;
                }
            }
        }
    }

    fn start_scan(&mut self, ctx: &egui::Context) {
        self.spawn(ctx, scan_targets);
    }

    /// Clean the selected targets; `open` says what to do about targets whose apps are open.
    fn start_clean(&mut self, ctx: &egui::Context, force: bool, open: Vec<OpenAppChoice>) {
        let selected = self.caches.selected_targets();
        for row in &mut self.caches.rows {
            if row.selected {
                row.result = None;
            }
        }
        self.caches.clean_summary = Some(CleanSummary {
            bytes: 0,
            skipped: 0,
            forced: force,
        });
        self.spawn(ctx, move |send, cancel| {
            let total = selected.len();
            let mut reclaimed = 0u64;
            for (i, t) in selected.into_iter().enumerate() {
                if cancel.load(Relaxed) {
                    break;
                }
                let outcome = match open.iter().find(|c| c.target.name == t.name) {
                    Some(choice) => {
                        let verb = match choice.action {
                            OpenAppAction::Close | OpenAppAction::ForceClose => "closing apps for",
                            _ => "cleaning",
                        };
                        send(Msg::Progress {
                            text: format!("{verb} {}", t.name),
                            step: Some((i, total)),
                        });
                        t.clean_with_open_apps(&choice.apps, choice.action)
                    }
                    None => {
                        send(Msg::Progress {
                            text: format!("cleaning {}", t.name),
                            step: Some((i, total)),
                        });
                        t.clean(force)
                    }
                };
                if force {
                    reclaimed += outcome.bytes();
                }
                send(Msg::Cleaned {
                    name: t.name,
                    outcome,
                });
            }
            if force {
                history::record("caches", reclaimed, format!("{total} target(s)"));
                send(Msg::HistoryReloaded(history::load()));
                if !cancel.load(Relaxed) {
                    // Refresh sizes so the table reflects what's left.
                    scan_targets(send, cancel);
                }
            }
        });
    }

    fn start_package_scan(&mut self, ctx: &egui::Context) {
        self.persist_settings();
        let root = PathBuf::from(self.packages.root.trim());
        self.status = format!("Scanning {}…", root.display());
        self.progress = None;
        self.spawn(ctx, move |send, cancel| {
            let report = scan_package_report(root, cancel);
            if !cancel.load(Relaxed) {
                send(Msg::Packages(report));
            }
        });
    }

    /// Delete the ticked packages from the NuGet cache, then rescan so the list reflects what's left.
    fn start_package_remove(&mut self, ctx: &egui::Context) {
        let Some(report) = &self.packages.report else { return };
        let mut ids: Vec<String> = self.packages.selected.iter().cloned().collect();
        ids.sort();
        let nuget_dir = report.nuget_dir.clone();
        let root = report.root.clone();
        self.packages.remove_summary = None;
        self.spawn(ctx, move |send, cancel| {
            let (mut bytes, mut skipped) = (0u64, 0u64);
            for (i, id) in ids.iter().enumerate() {
                if cancel.load(Relaxed) {
                    break;
                }
                send(Msg::Progress {
                    text: format!("removing {id}"),
                    step: Some((i, ids.len())),
                });
                let (b, s) = packages::remove_cached_package(&nuget_dir, id);
                bytes += b;
                skipped += s;
            }
            send(Msg::PackagesRemoved(RemoveSummary { bytes, skipped }));
            history::record("packages", bytes, format!("{} package(s)", ids.len()));
            send(Msg::HistoryReloaded(history::load()));
            if !cancel.load(Relaxed) {
                send(Msg::Progress {
                    text: format!("rescanning {}", root.display()),
                    step: None,
                });
                let report = scan_package_report(root, cancel);
                if !cancel.load(Relaxed) {
                    send(Msg::Packages(report));
                }
            }
        });
    }

    fn handle_caches_action(&mut self, ctx: &egui::Context, action: CachesAction) {
        match action {
            CachesAction::None => {}
            CachesAction::Scan => self.start_scan(ctx),
            CachesAction::DryRun => self.start_clean(ctx, false, vec![]),
            CachesAction::Clean(open) => self.start_clean(ctx, true, open),
        }
    }

    fn handle_packages_action(&mut self, ctx: &egui::Context, action: PackagesAction) {
        match action {
            PackagesAction::None => {}
            PackagesAction::Scan => self.start_package_scan(ctx),
            PackagesAction::Remove => self.start_package_remove(ctx),
        }
    }

    fn start_git_scan(&mut self, ctx: &egui::Context) {
        self.persist_settings();
        let root = PathBuf::from(self.git.root.trim());
        self.status = format!("Scanning {} for Git repos…", root.display());
        self.progress = None;
        self.git.results.clear();
        self.git.summary = None;
        self.spawn(ctx, move |send, cancel| {
            let report = scan_git_report(root, cancel);
            if !cancel.load(Relaxed) {
                send(Msg::GitRepos(report));
            }
        });
    }

    fn start_git_compact(&mut self, ctx: &egui::Context, aggressive: bool) {
        let Some(report) = &self.git.report else { return };
        let repos: Vec<git::GitRepo> = report
            .repos
            .iter()
            .filter(|r| self.git.selected.contains(&r.path) && r.busy_reason.is_none())
            .cloned()
            .collect();
        if repos.is_empty() {
            return;
        }
        let root = report.root.clone();
        self.git.results.clear();
        self.git.summary = None;
        self.spawn(ctx, move |send, cancel| {
            let total = repos.len();
            let mut reclaimed_bytes = 0u64;
            let mut processed = 0usize;
            let mut skipped = 0usize;
            let mut failed = 0usize;
            for (i, repo) in repos.iter().enumerate() {
                if cancel.load(Relaxed) {
                    break;
                }
                send(Msg::Progress {
                    text: format!("compacting {}", repo.name),
                    step: Some((i, total)),
                });
                let outcome = git::run_gc(repo, aggressive);
                reclaimed_bytes += outcome.reclaimed_bytes();
                processed += 1;
                match &outcome {
                    git::GcOutcome::Skipped { .. } => skipped += 1,
                    git::GcOutcome::Failed { .. } => failed += 1,
                    git::GcOutcome::Success { .. } => {}
                }
                send(Msg::GitCompacted {
                    path: repo.path.clone(),
                    outcome,
                });
            }
            send(Msg::GitDone(GcSummary {
                reclaimed_bytes,
                processed,
                skipped,
                failed,
            }));
            history::record("git-gc", reclaimed_bytes, format!("{processed} repo(s)"));
            send(Msg::HistoryReloaded(history::load()));
            if !cancel.load(Relaxed) {
                send(Msg::Progress {
                    text: format!("rescanning {}", root.display()),
                    step: None,
                });
                let report = scan_git_report(root, cancel);
                if !cancel.load(Relaxed) {
                    send(Msg::GitRepos(report));
                }
            }
        });
    }

    fn handle_git_action(&mut self, ctx: &egui::Context, action: GitAction) {
        match action {
            GitAction::None => {}
            GitAction::Scan => self.start_git_scan(ctx),
            GitAction::Compact { aggressive } => self.start_git_compact(ctx, aggressive),
        }
    }

    fn handle_projects_action(&mut self, ctx: &egui::Context, action: ProjectsAction) {
        match action {
            ProjectsAction::None => {}
            ProjectsAction::Scan => {
                self.persist_settings();
                let root = PathBuf::from(self.projects.root.trim());
                self.status = format!("Scanning {} for project artifacts…", root.display());
                self.progress = None;
                self.projects.summary = None;
                self.spawn(ctx, move |send, cancel| {
                    let report = scan_projects_report(root, cancel);
                    if !cancel.load(Relaxed) {
                        send(Msg::Projects(report));
                    }
                });
            }
            ProjectsAction::Remove => {
                let Some(report) = &self.projects.report else { return };
                let paths: Vec<PathBuf> = report
                    .artifacts
                    .iter()
                    .filter(|a| self.projects.selected.contains(&a.path))
                    .map(|a| a.path.clone())
                    .collect();
                let root = report.root.clone();
                self.projects.summary = None;
                self.spawn(ctx, move |send, cancel| {
                    let total = paths.len();
                    let (mut bytes, mut skipped, mut count) = (0u64, 0u64, 0usize);
                    for (i, p) in paths.iter().enumerate() {
                        if cancel.load(Relaxed) {
                            break;
                        }
                        send(Msg::Progress {
                            text: format!("removing {}", p.display()),
                            step: Some((i, total)),
                        });
                        let (b, s) = projects::remove_artifact(p);
                        bytes += b;
                        skipped += s;
                        count += 1;
                    }
                    send(Msg::ProjectsRemoved(ProjectsRemoveSummary {
                        bytes,
                        skipped,
                        count,
                    }));
                    history::record("projects", bytes, format!("{count} folder(s)"));
                    send(Msg::HistoryReloaded(history::load()));
                    if !cancel.load(Relaxed) {
                        send(Msg::Progress {
                            text: format!("rescanning {}", root.display()),
                            step: None,
                        });
                        let report = scan_projects_report(root, cancel);
                        if !cancel.load(Relaxed) {
                            send(Msg::Projects(report));
                        }
                    }
                });
            }
        }
    }

    fn handle_large_action(&mut self, ctx: &egui::Context, action: LargeAction) {
        match action {
            LargeAction::None => {}
            LargeAction::Scan => {
                self.persist_settings();
                let root = PathBuf::from(self.large.root.trim());
                let min_mb = self.large.min_mb;
                let min_days = self.large.min_days;
                self.status = format!("Scanning {} for large files…", root.display());
                self.progress = None;
                self.large.summary = None;
                self.spawn(ctx, move |send, cancel| {
                    let report = scan_large_report(root, min_mb, min_days, cancel);
                    if !cancel.load(Relaxed) {
                        send(Msg::LargeFiles(report));
                    }
                });
            }
            LargeAction::Remove => {
                let Some(report) = &self.large.report else { return };
                let paths: Vec<PathBuf> = report
                    .files
                    .iter()
                    .filter(|f| self.large.selected.contains(&f.path))
                    .map(|f| f.path.clone())
                    .collect();
                let root = report.root.clone();
                let min_mb = self.large.min_mb;
                let min_days = self.large.min_days;
                let use_trash = self.large.use_recycle_bin;
                self.persist_settings();
                self.large.summary = None;
                self.spawn(ctx, move |send, cancel| {
                    let total = paths.len();
                    let (mut bytes, mut removed, mut failed) = (0u64, 0usize, 0usize);
                    for (i, p) in paths.iter().enumerate() {
                        if cancel.load(Relaxed) {
                            break;
                        }
                        send(Msg::Progress {
                            text: format!("deleting {}", p.display()),
                            step: Some((i, total)),
                        });
                        match trash::remove_file_option(p, use_trash) {
                            Ok(b) => {
                                bytes += b;
                                removed += 1;
                            }
                            Err(_) => failed += 1,
                        }
                    }
                    send(Msg::LargeRemoved(LargeRemoveSummary {
                        bytes,
                        removed,
                        failed,
                    }));
                    history::record("large-files", bytes, format!("{removed} file(s)"));
                    send(Msg::HistoryReloaded(history::load()));
                    if !cancel.load(Relaxed) {
                        send(Msg::Progress {
                            text: format!("rescanning {}", root.display()),
                            step: None,
                        });
                        let report = scan_large_report(root, min_mb, min_days, cancel);
                        if !cancel.load(Relaxed) {
                            send(Msg::LargeFiles(report));
                        }
                    }
                });
            }
        }
    }

    fn handle_duplicates_action(&mut self, ctx: &egui::Context, action: DuplicatesAction) {
        match action {
            DuplicatesAction::None => {}
            DuplicatesAction::Scan => {
                self.persist_settings();
                let root = PathBuf::from(self.duplicates.root.trim());
                let min_mb = self.duplicates.min_mb;
                self.status = format!("Scanning {} for duplicate files…", root.display());
                self.progress = None;
                self.duplicates.summary = None;
                self.spawn(ctx, move |send, cancel| {
                    let report = scan_duplicates_report(root, min_mb, cancel);
                    if !cancel.load(Relaxed) {
                        send(Msg::Duplicates(report));
                    }
                });
            }
            DuplicatesAction::Remove => {
                let Some(report) = &self.duplicates.report else { return };
                let paths: Vec<PathBuf> = report
                    .groups
                    .iter()
                    .flat_map(|g| g.paths.iter())
                    .filter(|p| self.duplicates.selected.contains(*p))
                    .cloned()
                    .collect();
                let root = report.root.clone();
                let min_mb = self.duplicates.min_mb;
                let use_trash = self.duplicates.use_recycle_bin;
                self.large.use_recycle_bin = use_trash;
                self.persist_settings();
                self.duplicates.summary = None;
                self.spawn(ctx, move |send, cancel| {
                    let total = paths.len();
                    let (mut bytes, mut removed, mut failed) = (0u64, 0usize, 0usize);
                    for (i, p) in paths.iter().enumerate() {
                        if cancel.load(Relaxed) {
                            break;
                        }
                        send(Msg::Progress {
                            text: format!("deleting {}", p.display()),
                            step: Some((i, total)),
                        });
                        match trash::remove_file_option(p, use_trash) {
                            Ok(b) => {
                                bytes += b;
                                removed += 1;
                            }
                            Err(_) => failed += 1,
                        }
                    }
                    send(Msg::DuplicatesRemoved(DuplicatesRemoveSummary {
                        bytes,
                        removed,
                        failed,
                    }));
                    history::record("duplicates", bytes, format!("{removed} copy(ies)"));
                    send(Msg::HistoryReloaded(history::load()));
                    if !cancel.load(Relaxed) {
                        send(Msg::Progress {
                            text: format!("rescanning {}", root.display()),
                            step: None,
                        });
                        let report = scan_duplicates_report(root, min_mb, cancel);
                        if !cancel.load(Relaxed) {
                            send(Msg::Duplicates(report));
                        }
                    }
                });
            }
        }
    }

    fn handle_disk_action(&mut self, ctx: &egui::Context, action: DiskAction) {
        match action {
            DiskAction::None => {}
            DiskAction::ScanVhdx => {
                self.status = "Scanning for .vhdx virtual disks…".to_string();
                self.progress = None;
                self.disk.vhdx_results.clear();
                self.spawn(ctx, move |send, cancel| {
                    let report = scan_vhdx_report();
                    if !cancel.load(Relaxed) {
                        send(Msg::Vhdx(report));
                    }
                });
            }
            DiskAction::CompactVhdx => {
                let Some(report) = &self.disk.vhdx_report else { return };
                let disks: Vec<disk::VhdxInfo> = report
                    .disks
                    .iter()
                    .filter(|d| self.disk.vhdx_selected.contains(&d.path))
                    .cloned()
                    .collect();
                self.disk.vhdx_results.clear();
                self.spawn(ctx, move |send, cancel| {
                    let total = disks.len();
                    let mut reclaimed = 0u64;
                    for (i, d) in disks.iter().enumerate() {
                        if cancel.load(Relaxed) {
                            break;
                        }
                        send(Msg::Progress {
                            text: format!("compacting {}", d.name),
                            step: Some((i, total)),
                        });
                        let outcome = disk::compact_vhdx(&d.path);
                        reclaimed += outcome.reclaimed_bytes();
                        send(Msg::VhdxCompacted {
                            path: d.path.clone(),
                            outcome,
                        });
                    }
                    history::record("vhdx", reclaimed, format!("{total} disk(s)"));
                    send(Msg::HistoryReloaded(history::load()));
                    if !cancel.load(Relaxed) {
                        send(Msg::Vhdx(scan_vhdx_report()));
                    }
                });
            }
            DiskAction::MeasureNtfs => {
                self.persist_settings();
                let path = PathBuf::from(self.disk.ntfs_path.trim());
                self.status = format!("Measuring {}…", path.display());
                self.progress = None;
                self.spawn(ctx, move |send, cancel| {
                    let (logical_bytes, on_disk_bytes) = disk::measure_disk_usage(&path);
                    if !cancel.load(Relaxed) {
                        send(Msg::NtfsMeasured(NtfsMeasurement {
                            path,
                            logical_bytes,
                            on_disk_bytes,
                        }));
                    }
                });
            }
            DiskAction::CompactNtfs { uncompact } => {
                let path = PathBuf::from(self.disk.ntfs_path.trim());
                self.status = format!(
                    "{} {}…",
                    if uncompact { "Decompressing" } else { "Compressing" },
                    path.display()
                );
                self.progress = None;
                self.disk.ntfs_result = None;
                self.spawn(ctx, move |send, cancel| {
                    let outcome = disk::ntfs_compact(&path, uncompact);
                    history::record("ntfs-compact", outcome.reclaimed_bytes(), path.display().to_string());
                    send(Msg::HistoryReloaded(history::load()));
                    send(Msg::NtfsCompacted(outcome));
                    if !cancel.load(Relaxed) {
                        let (logical_bytes, on_disk_bytes) = disk::measure_disk_usage(&path);
                        send(Msg::NtfsMeasured(NtfsMeasurement {
                            path,
                            logical_bytes,
                            on_disk_bytes,
                        }));
                    }
                });
            }
        }
    }

    fn handle_explorer_action(&mut self, ctx: &egui::Context, action: ExplorerAction) {
        if let ExplorerAction::Scan = action {
            self.persist_settings();
            let root = PathBuf::from(self.explorer.root.trim());
            self.status = format!("Analyzing {}…", root.display());
            self.progress = None;
            self.spawn(ctx, move |send, cancel| {
                if let Some(tree) = explorer::scan_tree(&root, cancel) {
                    if !cancel.load(Relaxed) {
                        send(Msg::ExplorerTree(tree));
                    }
                }
            });
        }
    }

    fn handle_models_docker_action(&mut self, ctx: &egui::Context, action: ModelsDockerAction) {
        match action {
            ModelsDockerAction::None => {}
            ModelsDockerAction::Scan => {
                self.status = "Scanning AI models & Docker…".to_string();
                self.progress = None;
                self.models_docker.status_msg = None;
                self.spawn(ctx, move |send, cancel| {
                    let report = ModelsDockerReport {
                        models: models::scan_models(),
                        docker: docker::scan_docker(),
                    };
                    if !cancel.load(Relaxed) {
                        send(Msg::ModelsDocker(report));
                    }
                });
            }
            ModelsDockerAction::RemoveModels => {
                let Some(report) = &self.models_docker.report else { return };
                let chosen: Vec<models::AiModel> = report
                    .models
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| self.models_docker.selected_models.contains(i))
                    .map(|(_, m)| m.clone())
                    .collect();
                self.spawn(ctx, move |send, cancel| {
                    let total = chosen.len();
                    let (mut bytes, mut ok, mut fail) = (0u64, 0usize, 0usize);
                    for (i, m) in chosen.iter().enumerate() {
                        if cancel.load(Relaxed) {
                            break;
                        }
                        send(Msg::Progress {
                            text: format!("removing {}", m.name),
                            step: Some((i, total)),
                        });
                        match models::remove_model(m) {
                            Ok(b) => {
                                bytes += b;
                                ok += 1;
                            }
                            Err(_) => fail += 1,
                        }
                    }
                    history::record("ai-models", bytes, format!("{ok} model(s)"));
                    send(Msg::HistoryReloaded(history::load()));
                    send(Msg::ModelsDockerStatus(format!(
                        "Removed {ok} model(s), ~{} ({fail} failed)",
                        human_size(bytes)
                    )));
                    if !cancel.load(Relaxed) {
                        send(Msg::ModelsDocker(ModelsDockerReport {
                            models: models::scan_models(),
                            docker: docker::scan_docker(),
                        }));
                    }
                });
            }
            ModelsDockerAction::PruneDockerBuildCache => {
                let est = self
                    .models_docker
                    .report
                    .as_ref()
                    .map(|r| r.docker.build_cache_reclaimable)
                    .unwrap_or(0);
                self.status = "Pruning Docker build cache…".to_string();
                self.progress = None;
                self.spawn(ctx, move |send, cancel| {
                    match docker::prune_build_cache() {
                        Ok(msg) => {
                            history::record("docker-build-cache", est, "build cache pruned");
                            send(Msg::HistoryReloaded(history::load()));
                            send(Msg::ModelsDockerStatus(msg));
                        }
                        Err(e) => send(Msg::ModelsDockerStatus(format!("Prune failed: {e}"))),
                    }
                    if !cancel.load(Relaxed) {
                        send(Msg::ModelsDocker(ModelsDockerReport {
                            models: models::scan_models(),
                            docker: docker::scan_docker(),
                        }));
                    }
                });
            }
            ModelsDockerAction::RemoveDockerSelected => {
                let imgs: Vec<String> = self
                    .models_docker
                    .selected_images
                    .iter()
                    .cloned()
                    .collect();
                let vols: Vec<String> = self
                    .models_docker
                    .selected_volumes
                    .iter()
                    .cloned()
                    .collect();
                self.spawn(ctx, move |send, cancel| {
                    let total = imgs.len() + vols.len();
                    let (mut ok, mut fail) = (0usize, 0usize);
                    for (i, id) in imgs.iter().enumerate() {
                        if cancel.load(Relaxed) {
                            break;
                        }
                        send(Msg::Progress {
                            text: format!("removing image {id}"),
                            step: Some((i, total)),
                        });
                        if docker::remove_image(id).is_ok() {
                            ok += 1;
                        } else {
                            fail += 1;
                        }
                    }
                    for (j, name) in vols.iter().enumerate() {
                        if cancel.load(Relaxed) {
                            break;
                        }
                        send(Msg::Progress {
                            text: format!("removing volume {name}"),
                            step: Some((imgs.len() + j, total)),
                        });
                        if docker::remove_volume(name).is_ok() {
                            ok += 1;
                        } else {
                            fail += 1;
                        }
                    }
                    send(Msg::ModelsDockerStatus(format!(
                        "Removed {ok} Docker item(s) ({fail} failed/in use)"
                    )));
                    if !cancel.load(Relaxed) {
                        send(Msg::ModelsDocker(ModelsDockerReport {
                            models: models::scan_models(),
                            docker: docker::scan_docker(),
                        }));
                    }
                });
            }
        }
    }

    fn handle_history_action(&mut self, action: HistoryAction) {
        match action {
            HistoryAction::None => {}
            HistoryAction::Refresh => {
                self.history.entries = history::load();
                self.history.schedule = schedule::query_schedule();
            }
            HistoryAction::ClearHistory => {
                history::clear();
                self.history.entries.clear();
            }
            HistoryAction::EnableSchedule => {
                match schedule::enable_schedule(&self.history.schedule_time) {
                    Ok(msg) => self.history.schedule_msg = Some(msg),
                    Err(e) => self.history.schedule_msg = Some(format!("Error: {e}")),
                }
                self.history.schedule = schedule::query_schedule();
            }
            HistoryAction::DisableSchedule => {
                match schedule::disable_schedule() {
                    Ok(msg) => self.history.schedule_msg = Some(msg),
                    Err(e) => self.history.schedule_msg = Some(format!("Error: {e}")),
                }
                self.history.schedule = schedule::query_schedule();
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_worker();
        let busy = self.busy();
        let ctx = ui.ctx().clone();

        egui::Panel::left("sidebar")
            .resizable(false)
            .default_size(172.0)
            .show(ui, |ui| {
                ui.add_space(10.0);
                ui.heading("cleanr");
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(6.0);

                ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.spacing_mut().button_padding = egui::vec2(10.0, 7.0);

                    let items: &[(Tab, &str, &str)] = &[
                        (
                            Tab::Caches,
                            "Caches",
                            "Browser, IDE, package manager, app, and Windows temp caches",
                        ),
                        (
                            Tab::Explorer,
                            "Explorer",
                            "Interactive disk space analyzer (WizTree-style treemap)",
                        ),
                        (
                            Tab::Projects,
                            "Projects",
                            "Clean stale node_modules, target, .venv, bin/obj, .next, etc.",
                        ),
                        (
                            Tab::LargeFiles,
                            "Large Files",
                            "Find oversized or old files in Downloads or any folder",
                        ),
                        (
                            Tab::Duplicates,
                            "Duplicates",
                            "Find byte-identical duplicate files via SHA-256",
                        ),
                        (
                            Tab::Git,
                            "Git",
                            "Scan Git repositories and run `git gc` to shrink .git folders",
                        ),
                        (
                            Tab::Packages,
                            "Packages",
                            "Audit local NuGet cache against UiPath project.json files",
                        ),
                        (
                            Tab::ModelsDocker,
                            "Models & Docker",
                            "Remove Ollama/HuggingFace/PyTorch models and Docker cache/images/volumes",
                        ),
                        (
                            Tab::Disk,
                            "Disk",
                            "Compact WSL2/Docker .vhdx disks and run NTFS LZX compression",
                        ),
                        (
                            Tab::History,
                            "History & Auto",
                            "Reclaimed space history and daily Windows scheduled cleanup",
                        ),
                    ];

                    for &(tab, label, tip) in items {
                        ui.selectable_value(
                            &mut self.tab,
                            tab,
                            egui::RichText::new(label).size(14.5),
                        )
                        .on_hover_text(tip);
                    }
                });

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.add_space(8.0);
                    let theme_label = if self.dark_mode {
                        "Theme: Dark"
                    } else {
                        "Theme: Light"
                    };
                    if ui
                        .add_sized([ui.available_width(), 28.0], egui::Button::new(theme_label))
                        .on_hover_text("Switch between Dark and Light mode")
                        .clicked()
                    {
                        self.toggle_theme(&ctx);
                    }
                    let total = self.history.total_reclaimed();
                    if total > 0 {
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(format!("Reclaimed: {}", human_size(total)))
                                .weak()
                                .small(),
                        );
                    }
                    ui.separator();
                });
            });

        if busy {
            egui::Panel::top("status_bar").show(ui, |ui| {
                ui.add_space(4.0);
                let cancelling = self.is_cancelling();
                let cancel_label = if cancelling { "Cancelling…" } else { "Cancel" };
                if let Some((done, total)) = self.progress {
                    let fraction = if total == 0 {
                        0.0
                    } else {
                        done as f32 / total as f32
                    };
                    ui.horizontal(|ui| {
                        let bar_width = (ui.available_width() - 96.0).max(120.0);
                        ui.add(
                            egui::ProgressBar::new(fraction)
                                .desired_width(bar_width)
                                .animate(true)
                                .text(format!("{done}/{total} · {}", self.status)),
                        );
                        if ui
                            .add_enabled(!cancelling, egui::Button::new(cancel_label))
                            .clicked()
                        {
                            self.request_cancel();
                        }
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(&self.status);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled(!cancelling, egui::Button::new(cancel_label))
                                .clicked()
                            {
                                self.request_cancel();
                            }
                        });
                    });
                }
                ui.add_space(4.0);
            });
        }

        egui::CentralPanel::default().show(ui, |ui| match self.tab {
            Tab::Caches => {
                let action = self.caches.ui(ui, busy);
                self.handle_caches_action(&ctx, action);
            }
            Tab::Explorer => {
                let action = self.explorer.ui(ui, busy);
                self.handle_explorer_action(&ctx, action);
            }
            Tab::Packages => {
                let action = self.packages.ui(ui, busy);
                self.handle_packages_action(&ctx, action);
            }
            Tab::Git => {
                let action = self.git.ui(ui, busy);
                self.handle_git_action(&ctx, action);
            }
            Tab::Projects => {
                let action = self.projects.ui(ui, busy);
                self.handle_projects_action(&ctx, action);
            }
            Tab::LargeFiles => {
                let action = self.large.ui(ui, busy);
                self.handle_large_action(&ctx, action);
            }
            Tab::Duplicates => {
                let action = self.duplicates.ui(ui, busy);
                self.handle_duplicates_action(&ctx, action);
            }
            Tab::ModelsDocker => {
                let action = self.models_docker.ui(ui, busy);
                self.handle_models_docker_action(&ctx, action);
            }
            Tab::Disk => {
                let action = self.disk.ui(ui, busy);
                self.handle_disk_action(&ctx, action);
            }
            Tab::History => {
                let action = self.history.ui(ui, busy);
                self.handle_history_action(action);
            }
        });

        let caches_action = self.caches.dialogs(&ctx);
        self.handle_caches_action(&ctx, caches_action);

        let packages_action = self.packages.dialogs(&ctx);
        self.handle_packages_action(&ctx, packages_action);

        let git_action = self.git.dialogs(&ctx);
        self.handle_git_action(&ctx, git_action);

        let projects_action = self.projects.dialogs(&ctx);
        self.handle_projects_action(&ctx, projects_action);

        let large_action = self.large.dialogs(&ctx);
        self.handle_large_action(&ctx, large_action);

        let duplicates_action = self.duplicates.dialogs(&ctx);
        self.handle_duplicates_action(&ctx, duplicates_action);

        let md_action = self.models_docker.dialogs(&ctx);
        self.handle_models_docker_action(&ctx, md_action);

        let disk_action = self.disk.dialogs(&ctx);
        self.handle_disk_action(&ctx, disk_action);
    }
}
