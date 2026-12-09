mod caches_tab;
mod modals;
mod packages_tab;
mod theme;
mod treemap;

use caches_tab::{CachesAction, CachesState, CleanSummary, OpenAppChoice, TargetRow};
use packages_tab::{
    scan_package_report, PackageReport, PackagesAction, PackagesState, RemoveSummary,
};
use theme::apply_theme;

use crate::cleaner::{scan_dirs, CleanOutcome, OpenAppAction};
use crate::packages;
use crate::targets::{reset_project_cache, ALL_TARGETS};
use eframe::egui;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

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
            apply_theme(&cc.egui_ctx);
            Ok(Box::new(App::default()))
        }),
    )
}

#[derive(PartialEq, Clone, Copy, Default)]
enum Tab {
    #[default]
    Caches,
    Packages,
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
}

#[derive(Default)]
struct App {
    tab: Tab,
    caches: CachesState,
    packages: PackagesState,
    worker: Option<Receiver<Msg>>,
    status: String,
    /// (items finished, total items) of the running job, for the progress bar.
    progress: Option<(usize, usize)>,
}

/// Measure every target, streaming each row to the UI as soon as it's ready.
fn scan_targets(send: &(dyn Fn(Msg) + Sync)) {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    reset_project_cache();
    let (next, done, total) = (AtomicUsize::new(0), AtomicUsize::new(0), ALL_TARGETS.len());
    // Disk listing is I/O bound, so several targets are measured at once.
    let workers = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .clamp(2, 8);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some(t) = ALL_TARGETS.get(next.fetch_add(1, Relaxed)) {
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
    fn busy(&self) -> bool {
        self.worker.is_some()
    }

    /// Run `job` on a background thread; its messages are drained each frame by `poll_worker`.
    fn spawn(
        &mut self,
        ctx: &egui::Context,
        job: impl FnOnce(&(dyn Fn(Msg) + Sync)) + Send + 'static,
    ) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let send = |m: Msg| {
                let _ = tx.send(m);
                ctx.request_repaint();
            };
            job(&send);
            ctx.request_repaint();
        });
        self.worker = Some(rx);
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
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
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
        self.spawn(ctx, move |send| {
            let total = selected.len();
            for (i, t) in selected.into_iter().enumerate() {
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
                send(Msg::Cleaned {
                    name: t.name,
                    outcome,
                });
            }
            if force {
                // Refresh sizes so the table reflects what's left.
                scan_targets(send);
            }
        });
    }

    fn start_package_scan(&mut self, ctx: &egui::Context) {
        let root = PathBuf::from(self.packages.root.trim());
        self.status = format!("Scanning {}…", root.display());
        self.progress = None;
        self.spawn(ctx, move |send| send(Msg::Packages(scan_package_report(root))));
    }

    /// Delete the ticked packages from the NuGet cache, then rescan so the list reflects what's left.
    fn start_package_remove(&mut self, ctx: &egui::Context) {
        let Some(report) = &self.packages.report else { return };
        let mut ids: Vec<String> = self.packages.selected.iter().cloned().collect();
        ids.sort();
        let nuget_dir = report.nuget_dir.clone();
        let root = report.root.clone();
        self.packages.remove_summary = None;
        self.spawn(ctx, move |send| {
            let (mut bytes, mut skipped) = (0u64, 0u64);
            for (i, id) in ids.iter().enumerate() {
                send(Msg::Progress {
                    text: format!("removing {id}"),
                    step: Some((i, ids.len())),
                });
                let (b, s) = packages::remove_cached_package(&nuget_dir, id);
                bytes += b;
                skipped += s;
            }
            send(Msg::PackagesRemoved(RemoveSummary { bytes, skipped }));
            send(Msg::Progress {
                text: format!("rescanning {}", root.display()),
                step: None,
            });
            send(Msg::Packages(scan_package_report(root)));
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
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_worker();
        let busy = self.busy();
        let ctx = ui.ctx().clone();

        egui::Panel::top("tabs").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.heading("cleanr");
                ui.separator();
                ui.selectable_value(&mut self.tab, Tab::Caches, "Caches");
                ui.selectable_value(&mut self.tab, Tab::Packages, "Packages");
                if busy && self.progress.is_none() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spinner();
                        ui.label(&self.status);
                    });
                }
            });
            if let (true, Some((done, total))) = (busy, self.progress) {
                ui.add_space(4.0);
                let fraction = if total == 0 {
                    0.0
                } else {
                    done as f32 / total as f32
                };
                ui.add(
                    egui::ProgressBar::new(fraction)
                        .animate(true)
                        .text(format!("{done}/{total} · {}", self.status)),
                );
            }
            ui.add_space(4.0);
        });

        egui::CentralPanel::default().show(ui, |ui| match self.tab {
            Tab::Caches => {
                let action = self.caches.ui(ui, busy);
                self.handle_caches_action(&ctx, action);
            }
            Tab::Packages => {
                let action = self.packages.ui(ui, busy);
                self.handle_packages_action(&ctx, action);
            }
        });

        let caches_action = self.caches.dialogs(&ctx);
        self.handle_caches_action(&ctx, caches_action);

        let packages_action = self.packages.dialogs(&ctx);
        self.handle_packages_action(&ctx, packages_action);
    }
}
