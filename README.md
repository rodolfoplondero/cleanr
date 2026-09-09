# cleanr

`cleanr` is a Rust CLI tool to inspect, audit, and reclaim disk space from package managers, IDE caches, developer build tools, and temporary folders.

By default, cleanup operations run in dry-run mode so you can see what would be removed before deleting anything. Add `--force` to perform the actual deletion.

---

## Features

- Runs in dry-run mode by default, reporting file counts and reclaimable disk space before touching files.
- Uses native CLI commands where available, such as `npm cache clean`, `dotnet nuget locals`, `pip cache purge`, `pnpm store prune`, and `docker system prune`.
- Skips locked or in-use files when cleaning directories.
- Audits local NuGet caches (`~/.nuget/packages`) against UiPath `project.json` manifests to find stale and unused packages.
- Keeps heavier or higher-risk targets (such as `maven`, `winupdate`, and `docker`) opt-in, excluding them from `--all`.

---

## Installation and setup

### Prerequisites

- [Rust](https://www.rust-lang.org/tools/install) (1.70+ recommended, 2021 edition)

### Build from source

```powershell
# Build optimized release binary
cargo build --release

# The compiled executable will be at:
.\target\release\cleanr.exe
```

### Install globally

To run `cleanr` from anywhere in PowerShell or Command Prompt:

```powershell
cargo install --path .
```

> [!NOTE]
> In PowerShell, typing `clean` and pressing <kbd>Tab</kbd> can autocomplete to Windows Disk Cleanup (`cleanmgr.exe`). Use `cleanr` or `cargo run -- <command>`.

---

## Usage

### 1. Inspect cache sizes (`list`)

Shows each supported target, whether it exists on the system, its path, and how much space it uses:

```powershell
cleanr list
```

*(or with Cargo: `cargo run -- list`)*

---

### 2. Clean targets (`clean`)

#### Dry run (preview mode)

Preview cleaning all default targets:

```powershell
cleanr clean --all
```

Preview cleaning specific targets:

```powershell
cleanr clean npm pip cargo
```

#### Actual deletion (`--force`)

Run with `--force` to delete cached files:

```powershell
# Clean all standard targets
cleanr clean --all --force

# Clean specific targets
cleanr clean temp nuget npm --force
```

---

### 3. UiPath and NuGet package auditor (`packages`)

Scan for UiPath `project.json` files and check package usage against your local NuGet cache (`~/.nuget/packages`):

```powershell
# Scan from user profile (default)
cleanr packages

# Scan a specific directory
cleanr packages C:\Users\Username\Projects

# Include paths to projects using each package
cleanr packages --show-projects
```

The auditor groups cached packages into three states:

- `used`: Pinned by at least one scanned project.
- `stale`: The package ID is referenced by a project, but for a different version.
- `UNUSED`: No scanned project references this package.

---

## Supported targets

| Target | Description | Default in `--all` | Cleanup strategy |
| :--- | :--- | :---: | :--- |
| `npm` | Node package manager cache (`%AppData%\npm-cache`) | Yes | Native: `npm cache clean --force` |
| `npx` | NPX cache (`%LocalAppData%\npm-cache\_npx`) | Yes | Directory clean |
| `nuget` | NuGet global packages & v3/http caches | Yes | Native: `dotnet nuget locals all --clear` |
| `pip` | Python pip cache (`%LocalAppData%\pip\Cache`) | Yes | Native: `pip cache purge` |
| `yarn` | Yarn cache (`%LocalAppData%\Yarn\Cache`) | Yes | Native: `yarn cache clean` |
| `pnpm` | PNPM content-addressable store | Yes | Native: `pnpm store prune` |
| `cargo` | Rust Cargo registry cache and extracted sources | Yes | Directory clean |
| `gradle` | Gradle cache directory (`~/.gradle/caches`) | Yes | Directory clean |
| `maven` | Maven local repository (`~/.m2/repository`) | No (opt-in) | Directory clean |
| `choco` | Chocolatey bad packages & temp files | Yes | Directory clean |
| `temp` | Windows user and system temp folders | Yes | Directory clean (skips locked files) |
| `go` | Go build cache (`%LocalAppData%\go-build`) | Yes | Native: `go clean -cache` |
| `composer` | Composer cache (`%AppData%\Composer\cache`) | Yes | Native: `composer clear-cache` |
| `poetry` | Python Poetry cache | Yes | Directory clean |
| `conda` | Conda package cache | Yes | Native: `conda clean --all --yes` |
| `vscode` | VS Code cache, logs, and extension VSIXs | Yes | Directory clean |
| `jetbrains` | JetBrains IDE caches (`%LocalAppData%\JetBrains`) | Yes | Directory clean |
| `thumbnails` | Windows Explorer thumbnail cache | Yes | Directory clean |
| `winupdate` | Windows Update download cache | No (opt-in) | Directory clean |
| `docker` | Unused Docker containers, images, volumes | No (opt-in) | Native: `docker system prune -f` |

---

## License

MIT / Apache-2.0
