use crate::cleaner::{Target, TargetGroup};
use std::path::{Path, PathBuf};

fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_default()
}

fn appdata() -> PathBuf {
    dirs::data_dir().unwrap_or_default() // %AppData%
}

fn local_appdata() -> PathBuf {
    dirs::data_local_dir().unwrap_or_default() // %LocalAppData%
}

pub const ALL_TARGETS: &[Target] = &[
    Target {
        name: "npm",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || vec![appdata().join("npm-cache")],
        native_clean: Some(("npm", &["cache", "clean", "--force"])),
        apps: &[],
    },
    Target {
        name: "npx",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || vec![local_appdata().join("npm-cache").join("_npx")],
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "nuget",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || {
            vec![
                home().join(".nuget").join("packages"),
                local_appdata().join("NuGet").join("v3-cache"),
                local_appdata().join("NuGet").join("plugins-cache"),
                local_appdata().join("NuGet").join("http-cache"),
            ]
        },
        native_clean: Some(("dotnet", &["nuget", "locals", "all", "--clear"])),
        apps: &[],
    },
    Target {
        name: "pip",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || vec![local_appdata().join("pip").join("Cache")],
        native_clean: Some(("pip", &["cache", "purge"])),
        apps: &[],
    },
    Target {
        name: "uv",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || vec![local_appdata().join("uv").join("cache")],
        native_clean: Some(("uv", &["cache", "clean"])),
        apps: &[],
    },
    Target {
        name: "yarn",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || vec![local_appdata().join("Yarn").join("Cache")],
        native_clean: Some(("yarn", &["cache", "clean"])),
        apps: &[],
    },
    Target {
        name: "pnpm",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || vec![local_appdata().join("pnpm-store")],
        native_clean: Some(("pnpm", &["store", "prune"])),
        apps: &[],
    },
    Target {
        name: "bun",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || vec![home().join(".bun").join("install").join("cache")],
        native_clean: Some(("bun", &["pm", "cache", "rm"])),
        apps: &[],
    },
    Target {
        name: "deno",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || vec![local_appdata().join("deno")],
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "cargo",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || {
            vec![
                home().join(".cargo").join("registry").join("cache"),
                home().join(".cargo").join("registry").join("src"),
            ]
        },
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "rustup",
        in_all: false, // removes non-default toolchains, which per-project overrides may still need — opt-in only
        group: TargetGroup::General,
        report_only: None,
        dirs: rustup_dirs,
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "gradle",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || vec![home().join(".gradle").join("caches")],
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "maven",
        in_all: false, // holds resolved deps, not pure cache — opt-in only
        group: TargetGroup::General,
        report_only: None,
        dirs: || vec![home().join(".m2").join("repository")],
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "choco",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || {
            vec![
                PathBuf::from(r"C:\ProgramData\chocolatey\lib-bad"),
                local_appdata().join("Temp").join("chocolatey"),
            ]
        },
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "temp",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || {
            vec![
                std::env::temp_dir(),
                PathBuf::from(r"C:\Windows\Temp"),
            ]
        },
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "go",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || vec![local_appdata().join("go-build")],
        native_clean: Some(("go", &["clean", "-cache"])),
        apps: &[],
    },
    Target {
        name: "composer",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || vec![appdata().join("Composer").join("cache")],
        native_clean: Some(("composer", &["clear-cache"])),
        apps: &[],
    },
    Target {
        name: "poetry",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || vec![local_appdata().join("pypoetry").join("Cache")],
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "conda",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || {
            vec![
                home().join("Anaconda3").join("pkgs"),
                home().join("Miniconda3").join("pkgs"),
                appdata().join("conda").join("pkgs"),
            ]
        },
        native_clean: Some(("conda", &["clean", "--all", "--yes"])),
        apps: &[],
    },
    Target {
        name: "playwright",
        in_all: false, // browser binaries tests need; re-downloaded on next install — opt-in only
        group: TargetGroup::General,
        report_only: None,
        dirs: || {
            vec![
                local_appdata().join("ms-playwright"),
                home().join(".cache").join("puppeteer"),
            ]
        },
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "vscode",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || {
            vec![
                appdata().join("Code").join("Cache"),
                appdata().join("Code").join("CachedData"),
                appdata().join("Code").join("CachedExtensionVSIXs"),
                appdata().join("Code").join("logs"),
            ]
        },
        native_clean: None,
        apps: &["code.exe"],
    },
    Target {
        name: "visualstudio",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || {
            let base = local_appdata().join("Microsoft").join("VisualStudio");
            profile_subdirs(&base, &["ComponentModelCache"])
        },
        native_clean: None,
        apps: &["devenv.exe"],
    },
    Target {
        name: "jetbrains",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || vec![local_appdata().join("JetBrains")],
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "uipath",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || {
            let base = local_appdata().join("UiPath");
            vec![base.join("Logs"), base.join(".cache"), base.join("NuGetResolveResults")]
        },
        native_clean: None,
        apps: &["uipath.studio.exe", "uipath.assistant.exe"],
    },
    Target {
        name: "thumbnails",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || {
            vec![local_appdata()
                .join("Microsoft")
                .join("Windows")
                .join("Explorer")]
        },
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "recyclebin",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: recycle_bins,
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "wer",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || {
            let wer = PathBuf::from(r"C:\ProgramData\Microsoft\Windows\WER");
            vec![
                wer.join("ReportArchive"),
                wer.join("ReportQueue"),
                local_appdata().join("Microsoft").join("Windows").join("WER"),
                local_appdata().join("CrashDumps"),
            ]
        },
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "shadercache",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || {
            let local = local_appdata();
            vec![
                local.join("D3DSCache"),
                local.join("NVIDIA").join("DXCache"),
                local.join("NVIDIA").join("GLCache"),
                local.join("AMD").join("DxCache"),
                local.join("AMD").join("DxcCache"),
                local.join("AMD").join("VkCache"),
                home().join("AppData").join("LocalLow").join("Intel").join("ShaderCache"),
            ]
        },
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "winupdate",
        in_all: false, // system-owned, needs services stopped to clear cleanly — opt-in only
        group: TargetGroup::General,
        report_only: None,
        dirs: || vec![PathBuf::from(r"C:\Windows\SoftwareDistribution\Download")],
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "deliveryopt",
        in_all: false, // system-owned, needs an elevated prompt — opt-in only
        group: TargetGroup::General,
        report_only: None,
        dirs: || {
            vec![
                PathBuf::from(r"C:\Windows\ServiceProfiles\NetworkService\AppData\Local\Microsoft\Windows\DeliveryOptimization\Cache"),
                PathBuf::from(r"C:\Windows\SoftwareDistribution\DeliveryOptimization"),
            ]
        },
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "windowsold",
        in_all: false,
        group: TargetGroup::General,
        report_only: Some("remove it with Disk Cleanup (Clean up system files)"),
        dirs: || vec![PathBuf::from(r"C:\Windows.old")],
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "docker",
        in_all: false, // prunes running Docker state, not a plain file cache — opt-in only
        group: TargetGroup::General,
        report_only: None,
        dirs: || vec![],
        native_clean: Some(("docker", &["system", "prune", "-f"])),
        apps: &[],
    },
    Target {
        name: "vhdx",
        in_all: false,
        group: TargetGroup::General,
        report_only: Some("compact with `wsl --shutdown` then Optimize-VHD or diskpart (admin)"),
        dirs: find_vhdx,
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "chrome",
        in_all: true,
        group: TargetGroup::Browser,
        report_only: None,
        dirs: || {
            let base = local_appdata().join("Google").join("Chrome").join("User Data");
            profile_subdirs(&base, &["Cache", "Code Cache"])
        },
        native_clean: None,
        apps: &["chrome.exe"],
    },
    Target {
        name: "edge",
        in_all: true,
        group: TargetGroup::Browser,
        report_only: None,
        dirs: || {
            let base = local_appdata().join("Microsoft").join("Edge").join("User Data");
            profile_subdirs(&base, &["Cache", "Code Cache"])
        },
        native_clean: None,
        apps: &["msedge.exe"],
    },
    Target {
        name: "brave",
        in_all: true,
        group: TargetGroup::Browser,
        report_only: None,
        dirs: || {
            let base = local_appdata()
                .join("BraveSoftware")
                .join("Brave-Browser")
                .join("User Data");
            profile_subdirs(&base, &["Cache", "Code Cache"])
        },
        native_clean: None,
        apps: &["brave.exe"],
    },
    Target {
        name: "island",
        in_all: true,
        group: TargetGroup::Browser,
        report_only: None,
        dirs: || {
            let base = local_appdata().join("Island").join("Island").join("User Data");
            profile_subdirs(&base, &["Cache", "Code Cache"])
        },
        native_clean: None,
        apps: &["island.exe"],
    },
    Target {
        name: "firefox",
        in_all: true,
        group: TargetGroup::Browser,
        report_only: None,
        dirs: || {
            let profiles = local_appdata().join("Mozilla").join("Firefox").join("Profiles");
            profile_subdirs(&profiles, &["cache2"])
        },
        native_clean: None,
        apps: &["firefox.exe"],
    },
    Target {
        name: "teams",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || {
            // New Teams (WebView2 profiles) plus classic Teams (Electron).
            let new_teams = local_appdata()
                .join("Packages")
                .join("MSTeams_8wekyb3d8bbwe")
                .join("LocalCache")
                .join("Microsoft")
                .join("MSTeams")
                .join("EBWebView");
            let mut dirs = profile_subdirs(&new_teams, &["Cache", "Code Cache", "GPUCache"]);
            dirs.extend(electron_caches(&appdata().join("Microsoft").join("Teams")));
            dirs
        },
        native_clean: None,
        apps: &["ms-teams.exe", "teams.exe"],
    },
    Target {
        name: "slack",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || electron_caches(&appdata().join("Slack")),
        native_clean: None,
        apps: &["slack.exe"],
    },
    Target {
        name: "discord",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || electron_caches(&appdata().join("discord")),
        native_clean: None,
        apps: &["discord.exe"],
    },
    Target {
        name: "spotify",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || {
            vec![
                local_appdata().join("Spotify").join("Storage"),
                local_appdata().join("Spotify").join("Data"),
                local_appdata()
                    .join("Packages")
                    .join("SpotifyAB.SpotifyMusic_zpdnekdrzrea0")
                    .join("LocalCache")
                    .join("Spotify")
                    .join("Data"),
            ]
        },
        native_clean: None,
        apps: &["spotify.exe"],
    },
    Target {
        name: "zoom",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || vec![appdata().join("Zoom").join("logs")],
        native_clean: None,
        apps: &["zoom.exe"],
    },
    Target {
        name: "office",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || {
            let office = local_appdata().join("Microsoft").join("Office");
            let mut dirs = profile_subdirs(&office, &["OfficeFileCache", "Wef"]);
            let roam = local_appdata().join("Microsoft").join("Outlook").join("RoamCache");
            if roam.exists() {
                dirs.push(roam);
            }
            dirs
        },
        native_clean: None,
        apps: &["winword.exe", "excel.exe", "powerpnt.exe", "outlook.exe", "onenote.exe"],
    },
    Target {
        name: "outlook",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || {
            // New Outlook (WebView2): page caches only — IndexedDB holds offline mail, so it stays.
            let olk = local_appdata().join("Microsoft").join("Olk");
            let mut dirs = profile_subdirs(
                &olk.join("EBWebView"),
                &["Cache", "Code Cache", "GPUCache", r"Service Worker\CacheStorage"],
            );
            dirs.push(olk.join("logs"));
            // Classic Outlook: attachments opened from mail are copied here.
            dirs.push(
                local_appdata()
                    .join("Microsoft")
                    .join("Windows")
                    .join("INetCache")
                    .join("Content.Outlook"),
            );
            dirs
        },
        native_clean: None,
        apps: &["olk.exe", "outlook.exe"],
    },
    Target {
        name: "outlook-data",
        in_all: false,
        group: TargetGroup::General,
        report_only: Some(
            "mailbox copies (.ost/.nst); shrink with the 'Download email for the past' setting, \
             or delete them with Outlook closed and let it re-sync",
        ),
        dirs: || {
            let outlook = local_appdata().join("Microsoft").join("Outlook");
            std::fs::read_dir(outlook)
                .map(|rd| {
                    rd.filter_map(|e| e.ok())
                        .map(|e| e.path())
                        .filter(|p| {
                            p.extension().is_some_and(|x| {
                                x.eq_ignore_ascii_case("ost") || x.eq_ignore_ascii_case("nst")
                            })
                        })
                        .collect()
                })
                .unwrap_or_default()
        },
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "huggingface",
        in_all: false,
        group: TargetGroup::General,
        report_only: Some("large model downloads; prune with `huggingface-cli delete-cache`"),
        dirs: || vec![home().join(".cache").join("huggingface")],
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "torch",
        in_all: false,
        group: TargetGroup::General,
        report_only: Some("downloaded model weights; delete unused ones by hand"),
        dirs: || vec![home().join(".cache").join("torch")],
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "ollama",
        in_all: false,
        group: TargetGroup::General,
        report_only: Some("installed models; remove with `ollama rm <model>`"),
        dirs: || vec![home().join(".ollama").join("models")],
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "venv",
        in_all: false, // deletes whole envs (not pure cache) and scan is slow — opt-in only
        group: TargetGroup::General,
        report_only: None,
        dirs: || project_dirs(ProjectKind::Venv),
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "node_modules",
        in_all: false, // project deps, restored by `npm install`; scan is slow — opt-in only
        group: TargetGroup::General,
        report_only: None,
        dirs: || project_dirs(ProjectKind::NodeModules),
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "rust-target",
        in_all: false, // build output, rebuilt by `cargo build`; scan is slow — opt-in only
        group: TargetGroup::General,
        report_only: None,
        dirs: || project_dirs(ProjectKind::RustTarget),
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "dotnet-build",
        in_all: false, // bin/obj build output, rebuilt on next build; scan is slow — opt-in only
        group: TargetGroup::General,
        report_only: None,
        dirs: || project_dirs(ProjectKind::DotnetBuild),
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "cursor",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || {
            vec![
                appdata().join("Cursor").join("Cache"),
                appdata().join("Cursor").join("CachedData"),
                appdata().join("Cursor").join("CachedExtensionVSIXs"),
                appdata().join("Cursor").join("logs"),
            ]
        },
        native_clean: None,
        apps: &["cursor.exe"],
    },
    Target {
        name: "windsurf",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || {
            vec![
                appdata().join("Windsurf").join("Cache"),
                appdata().join("Windsurf").join("CachedData"),
                appdata().join("Windsurf").join("CachedExtensionVSIXs"),
                appdata().join("Windsurf").join("logs"),
            ]
        },
        native_clean: None,
        apps: &["windsurf.exe"],
    },
    Target {
        name: "scoop",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || vec![home().join("scoop").join("cache")],
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "winget",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || vec![std::env::temp_dir().join("WinGet")],
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "go-mod",
        in_all: false, // downloaded Go module cache — opt-in only
        group: TargetGroup::General,
        report_only: None,
        dirs: || vec![home().join("go").join("pkg").join("mod").join("cache")],
        native_clean: Some(("go", &["clean", "-modcache"])),
        apps: &[],
    },
    Target {
        name: "flutter",
        in_all: false, // Pub package cache — opt-in only
        group: TargetGroup::General,
        report_only: None,
        dirs: || vec![local_appdata().join("Pub").join("Cache")],
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "android",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || {
            vec![
                home().join(".android").join("cache"),
                home().join(".android").join("build-cache"),
            ]
        },
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "notion",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || electron_caches(&appdata().join("Notion")),
        native_clean: None,
        apps: &["notion.exe"],
    },
    Target {
        name: "figma",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || electron_caches(&appdata().join("Figma")),
        native_clean: None,
        apps: &["figma.exe"],
    },
    Target {
        name: "postman",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || electron_caches(&appdata().join("Postman")),
        native_clean: None,
        apps: &["postman.exe"],
    },
    Target {
        name: "insomnia",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || electron_caches(&appdata().join("Insomnia")),
        native_clean: None,
        apps: &["insomnia.exe"],
    },
    Target {
        name: "whatsapp",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: whatsapp_dirs,
        native_clean: None,
        apps: &["whatsapp.exe"],
    },
    Target {
        name: "steam",
        in_all: true,
        group: TargetGroup::General,
        report_only: None,
        dirs: || {
            let steam = PathBuf::from(r"C:\Program Files (x86)\Steam");
            vec![
                steam.join("appcache").join("httpcache"),
                steam.join("depotcache"),
                steam.join("steamapps").join("shadercache"),
                steam.join("logs"),
            ]
        },
        native_clean: None,
        apps: &["steam.exe"],
    },
    Target {
        name: "winsxs",
        in_all: false, // runs DISM component cleanup (requires admin) — opt-in only
        group: TargetGroup::General,
        report_only: None,
        dirs: || vec![],
        native_clean: Some((
            "Dism.exe",
            &["/Online", "/Cleanup-Image", "/StartComponentCleanup"],
        )),
        apps: &[],
    },
    Target {
        name: "hiberfil",
        in_all: false,
        group: TargetGroup::General,
        report_only: Some("hibernation file; disable with `powercfg /h off` (admin) to remove"),
        dirs: || vec![PathBuf::from(r"C:\hiberfil.sys")],
        native_clean: None,
        apps: &[],
    },
    Target {
        name: "windows-logs",
        in_all: false, // system-owned logs (may need admin) — opt-in only
        group: TargetGroup::General,
        report_only: None,
        dirs: || {
            vec![
                PathBuf::from(r"C:\Windows\Logs\CBS"),
                PathBuf::from(r"C:\Windows\Logs\DISM"),
            ]
        },
        native_clean: None,
        apps: &[],
    },
];

#[derive(Clone, Copy)]
enum ProjectKind {
    Venv = 0,
    NodeModules = 1,
    RustTarget = 2,
    DotnetBuild = 3,
}

type Matcher = fn(&Path, &str) -> bool;

/// Project-level dirs the four project targets look for, indexed by `ProjectKind`.
const PROJECT_MATCHERS: [Matcher; 4] = [
    |_, name| name == ".venv" || name == "venv",
    |_, name| name == "node_modules",
    |path, name| name == "target" && path.parent().is_some_and(|p| p.join("Cargo.toml").exists()),
    |path, name| (name == "bin" || name == "obj") && path.parent().is_some_and(has_dotnet_project),
];

type ProjectDirs = std::sync::Arc<[Vec<PathBuf>; 4]>;
static PROJECT_CACHE: std::sync::Mutex<Option<ProjectDirs>> = std::sync::Mutex::new(None);

/// Forget the last home-folder walk, so the next scan looks at the disk again.
pub fn reset_project_cache() {
    *PROJECT_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Matches for `kind`. The home folder is walked once for all four kinds
/// (the walk is the slow part) and shared by whichever targets ask, even from several threads.
fn project_dirs(kind: ProjectKind) -> Vec<PathBuf> {
    let all = PROJECT_CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(|| std::sync::Arc::new(walk_home_for_projects()))
        .clone();
    all[kind as usize].clone()
}

/// One walk of the home folder. Does not descend into matches or into common heavy/irrelevant
/// dirs, and keeps going past folders it can't read.
fn walk_home_for_projects() -> [Vec<PathBuf>; 4] {
    const SKIP: &[&str] = &[
        ".git",
        "node_modules",
        "target",
        "dist",
        "build",
        "AppData",
        "Library",
        ".cache",
        ".cargo",
        ".rustup",
        ".nuget",
    ];

    let mut found: [Vec<PathBuf>; 4] = Default::default();
    let mut walker = walkdir::WalkDir::new(home()).into_iter();
    while let Some(entry) = walker.next() {
        let Ok(entry) = entry else { continue };
        if !entry.file_type().is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(kind) = PROJECT_MATCHERS.iter().position(|m| m(entry.path(), &name)) {
            found[kind].push(entry.path().to_path_buf());
            walker.skip_current_dir();
        } else if SKIP.contains(&name.as_str()) {
            walker.skip_current_dir();
        }
    }
    found
}

/// True when `dir` holds a .NET project file, so its bin/obj are build output.
pub fn has_dotnet_project(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok()).any(|e| {
                let name = e.file_name().to_string_lossy().to_lowercase();
                name.ends_with(".csproj") || name.ends_with(".fsproj") || name.ends_with(".vbproj")
            })
        })
        .unwrap_or(false)
}

/// Chrome/Edge keep caches per browser profile (Default, Profile 1, ...) under `base`.
/// For each profile dir found, append every `subdir` name that exists.
fn profile_subdirs(base: &Path, subdirs: &[&str]) -> Vec<PathBuf> {
    let mut dirs = vec![];
    if let Ok(entries) = std::fs::read_dir(base) {
        for entry in entries.filter_map(|e| e.ok()) {
            if !entry.path().is_dir() {
                continue;
            }
            for sub in subdirs {
                let p = entry.path().join(sub);
                if p.exists() {
                    dirs.push(p);
                }
            }
        }
    }
    dirs
}

/// Cache folders an Electron app keeps directly under its `%AppData%` dir.
fn electron_caches(base: &Path) -> Vec<PathBuf> {
    vec![
        base.join("Cache"),
        base.join("Code Cache"),
        base.join("GPUCache"),
        base.join("Service Worker").join("CacheStorage"),
    ]
}

/// Per-user `$Recycle.Bin` folders on every drive that we're allowed to read.
fn recycle_bins() -> Vec<PathBuf> {
    let mut dirs = vec![];
    for letter in b'A'..=b'Z' {
        let bin = PathBuf::from(format!("{}:\\$Recycle.Bin", letter as char));
        if let Ok(entries) = std::fs::read_dir(&bin) {
            for entry in entries.filter_map(|e| e.ok()) {
                if std::fs::read_dir(entry.path()).is_ok() {
                    dirs.push(entry.path());
                }
            }
        }
    }
    dirs
}

/// rustup download/tmp leftovers plus every toolchain that isn't the configured default.
fn rustup_dirs() -> Vec<PathBuf> {
    let rustup = home().join(".rustup");
    let mut dirs = vec![rustup.join("downloads"), rustup.join("tmp")];

    let default = std::fs::read_to_string(rustup.join("settings.toml"))
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("default_toolchain"))
                .map(|v| v.trim_start_matches([' ', '=']).trim().trim_matches('"').to_string())
        });
    // Without a known default, don't touch toolchains at all.
    let Some(default) = default.filter(|d| !d.is_empty()) else {
        return dirs;
    };

    if let Ok(entries) = std::fs::read_dir(rustup.join("toolchains")) {
        for entry in entries.filter_map(|e| e.ok()) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.path().is_dir() && !name.starts_with(&default) {
                dirs.push(entry.path());
            }
        }
    }
    dirs
}

/// WSL distro and Docker Desktop virtual disks, which grow but never shrink on their own.
pub fn find_vhdx() -> Vec<PathBuf> {
    let local = local_appdata();
    let mut files = vec![];

    if let Ok(entries) = std::fs::read_dir(local.join("Packages")) {
        for entry in entries.filter_map(|e| e.ok()) {
            let disk = entry.path().join("LocalState").join("ext4.vhdx");
            if disk.exists() {
                files.push(disk);
            }
        }
    }

    for base in [local.join("Docker").join("wsl"), local.join("wsl")] {
        for entry in walkdir::WalkDir::new(base).max_depth(3).into_iter().filter_map(|e| e.ok()) {
            let is_vhdx = entry
                .path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("vhdx"));
            if entry.file_type().is_file() && is_vhdx {
                files.push(entry.path().to_path_buf());
            }
        }
    }
    files
}

fn whatsapp_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![];
    if let Ok(entries) = std::fs::read_dir(local_appdata().join("Packages")) {
        for entry in entries.filter_map(|e| e.ok()) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("5319275A.WhatsAppDesktop_") {
                let cache = entry.path().join("LocalCache");
                if cache.exists() {
                    dirs.push(cache);
                }
            }
        }
    }
    dirs
}

/// Friendly name for a process image from `Target::apps`, for prompts.
pub fn app_label(image: &str) -> &str {
    match image {
        "chrome.exe" => "Chrome",
        "msedge.exe" => "Edge",
        "brave.exe" => "Brave",
        "island.exe" => "Island",
        "firefox.exe" => "Firefox",
        "ms-teams.exe" => "Teams",
        "teams.exe" => "Teams (classic)",
        "slack.exe" => "Slack",
        "discord.exe" => "Discord",
        "spotify.exe" => "Spotify",
        "zoom.exe" => "Zoom",
        "olk.exe" => "Outlook (new)",
        "outlook.exe" => "Outlook",
        "winword.exe" => "Word",
        "excel.exe" => "Excel",
        "powerpnt.exe" => "PowerPoint",
        "onenote.exe" => "OneNote",
        "code.exe" => "VS Code",
        "cursor.exe" => "Cursor",
        "windsurf.exe" => "Windsurf",
        "devenv.exe" => "Visual Studio",
        "uipath.studio.exe" => "UiPath Studio",
        "uipath.assistant.exe" => "UiPath Assistant",
        "notion.exe" => "Notion",
        "figma.exe" => "Figma",
        "postman.exe" => "Postman",
        "insomnia.exe" => "Insomnia",
        "whatsapp.exe" => "WhatsApp",
        "steam.exe" => "Steam",
        other => other,
    }
}

pub fn find(name: &str) -> Option<&'static Target> {
    ALL_TARGETS.iter().find(|t| t.name.eq_ignore_ascii_case(name))
}
