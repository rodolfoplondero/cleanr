use crate::cleaner::Target;
use std::path::PathBuf;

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
        dirs: || vec![appdata().join("npm-cache")],
        native_clean: Some(("npm", &["cache", "clean", "--force"])),
    },
    Target {
        name: "npx",
        in_all: true,
        dirs: || vec![local_appdata().join("npm-cache").join("_npx")],
        native_clean: None,
    },
    Target {
        name: "nuget",
        in_all: true,
        dirs: || {
            vec![
                home().join(".nuget").join("packages"),
                local_appdata().join("NuGet").join("v3-cache"),
                local_appdata().join("NuGet").join("plugins-cache"),
                local_appdata().join("NuGet").join("http-cache"),
            ]
        },
        native_clean: Some(("dotnet", &["nuget", "locals", "all", "--clear"])),
    },
    Target {
        name: "pip",
        in_all: true,
        dirs: || vec![local_appdata().join("pip").join("Cache")],
        native_clean: Some(("pip", &["cache", "purge"])),
    },
    Target {
        name: "yarn",
        in_all: true,
        dirs: || vec![local_appdata().join("Yarn").join("Cache")],
        native_clean: Some(("yarn", &["cache", "clean"])),
    },
    Target {
        name: "pnpm",
        in_all: true,
        dirs: || vec![local_appdata().join("pnpm-store")],
        native_clean: Some(("pnpm", &["store", "prune"])),
    },
    Target {
        name: "cargo",
        in_all: true,
        dirs: || {
            vec![
                home().join(".cargo").join("registry").join("cache"),
                home().join(".cargo").join("registry").join("src"),
            ]
        },
        native_clean: None,
    },
    Target {
        name: "gradle",
        in_all: true,
        dirs: || vec![home().join(".gradle").join("caches")],
        native_clean: None,
    },
    Target {
        name: "maven",
        in_all: false, // holds resolved deps, not pure cache — opt-in only
        dirs: || vec![home().join(".m2").join("repository")],
        native_clean: None,
    },
    Target {
        name: "choco",
        in_all: true,
        dirs: || {
            vec![
                PathBuf::from(r"C:\ProgramData\chocolatey\lib-bad"),
                local_appdata().join("Temp").join("chocolatey"),
            ]
        },
        native_clean: None,
    },
    Target {
        name: "temp",
        in_all: true,
        dirs: || {
            vec![
                std::env::temp_dir(),
                PathBuf::from(r"C:\Windows\Temp"),
            ]
        },
        native_clean: None,
    },
    Target {
        name: "go",
        in_all: true,
        dirs: || vec![local_appdata().join("go-build")],
        native_clean: Some(("go", &["clean", "-cache"])),
    },
    Target {
        name: "composer",
        in_all: true,
        dirs: || vec![appdata().join("Composer").join("cache")],
        native_clean: Some(("composer", &["clear-cache"])),
    },
    Target {
        name: "poetry",
        in_all: true,
        dirs: || vec![local_appdata().join("pypoetry").join("Cache")],
        native_clean: None,
    },
    Target {
        name: "conda",
        in_all: true,
        dirs: || {
            vec![
                home().join("Anaconda3").join("pkgs"),
                home().join("Miniconda3").join("pkgs"),
                appdata().join("conda").join("pkgs"),
            ]
        },
        native_clean: Some(("conda", &["clean", "--all", "--yes"])),
    },
    Target {
        name: "vscode",
        in_all: true,
        dirs: || {
            vec![
                appdata().join("Code").join("Cache"),
                appdata().join("Code").join("CachedData"),
                appdata().join("Code").join("CachedExtensionVSIXs"),
                appdata().join("Code").join("logs"),
            ]
        },
        native_clean: None,
    },
    Target {
        name: "jetbrains",
        in_all: true,
        dirs: || vec![local_appdata().join("JetBrains")],
        native_clean: None,
    },
    Target {
        name: "thumbnails",
        in_all: true,
        dirs: || {
            vec![local_appdata()
                .join("Microsoft")
                .join("Windows")
                .join("Explorer")]
        },
        native_clean: None,
    },
    Target {
        name: "winupdate",
        in_all: false, // system-owned, needs services stopped to clear cleanly — opt-in only
        dirs: || vec![PathBuf::from(r"C:\Windows\SoftwareDistribution\Download")],
        native_clean: None,
    },
    Target {
        name: "docker",
        in_all: false, // prunes running Docker state, not a plain file cache — opt-in only
        dirs: || vec![],
        native_clean: Some(("docker", &["system", "prune", "-f"])),
    },
];

pub fn find(name: &str) -> Option<&'static Target> {
    ALL_TARGETS.iter().find(|t| t.name.eq_ignore_ascii_case(name))
}
