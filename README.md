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
- Opens a desktop window by default (run `cleanr` or double-click the exe) for scanning, selecting, and cleaning targets with a click. The command line is available through subcommands (`list`, `clean`, `packages`).

---

## Installation and setup

### Prerequisites

- [Rust](https://www.rust-lang.org/tools/install) (1.70+ recommended, 2021 edition)

### Build from source

```powershell
# Build optimized release binary (or run build.bat to also copy to dist\cleanr.exe)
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

# Clean all standard targets except browsers and the Recycle Bin, without prompting for open apps
cleanr clean --all --except browsers,recyclebin --unattended --force

# Clean specific targets
cleanr clean temp nuget npm --force
```

Flags:
- `--except <list>`: comma-separated targets to omit from `--all`. `browsers` expands to `chrome`, `edge`, `brave`, `island`, and `firefox`.
- `--unattended`: never prompt about open apps (leaves them running and skips locked files). Intended for scheduled tasks — see `scripts/daily-clean.ps1` and `scripts/daily-clean.vbs`.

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

### 4. Desktop UI (default)

```powershell
cleanr        # same as: cleanr gui
```

Running the exe with no command opens a window with two tabs (use `list`, `clean` or `packages` to stay in the terminal):

- **Caches**: scans every target in parallel (rows appear as each finishes), with a treemap of sizes and sortable columns. Click a square to select that target. Checkboxes start on the `--all` set. Report-only targets are shown in a separate "Remove manually" section. **Dry run** previews; **Clean selected…** asks for confirmation (and prompts about any open apps) before deleting.
- **Packages**: the same NuGet/UiPath audit as `cleanr packages`, with a treemap, sortable columns, filter for unused/stale packages, quick select (**Unused** / **Unused + stale**), and **Remove selected…** with confirmation and automatic rescan.

The UI is behind the default `gui` cargo feature. For a CLI-only binary, build with `cargo build --release --no-default-features`.

---

## Supported targets

| Target | Description | Default in `--all` | Cleanup strategy |
| :--- | :--- | :---: | :--- |
| `npm` | Node package manager cache (`%AppData%\npm-cache`) | Yes | Native: `npm cache clean --force` |
| `npx` | NPX cache (`%LocalAppData%\npm-cache\_npx`) | Yes | Directory clean |
| `nuget` | NuGet global packages & v3/http caches | Yes | Native: `dotnet nuget locals all --clear` |
| `pip` | Python pip cache (`%LocalAppData%\pip\Cache`) | Yes | Native: `pip cache purge` |
| `uv` | Python `uv` cache (`%LocalAppData%\uv\cache`) | Yes | Native: `uv cache clean` |
| `yarn` | Yarn cache (`%LocalAppData%\Yarn\Cache`) | Yes | Native: `yarn cache clean` |
| `pnpm` | PNPM content-addressable store | Yes | Native: `pnpm store prune` |
| `bun` | Bun install cache (`~/.bun/install/cache`) | Yes | Native: `bun pm cache rm` |
| `deno` | Deno cache (`%LocalAppData%\deno`) | Yes | Directory clean |
| `cargo` | Rust Cargo registry cache and extracted sources | Yes | Directory clean |
| `rustup` | rustup downloads/tmp and non-default toolchains | No (opt-in) | Directory clean |
| `gradle` | Gradle cache directory (`~/.gradle/caches`) | Yes | Directory clean |
| `maven` | Maven local repository (`~/.m2/repository`) | No (opt-in) | Directory clean |
| `choco` | Chocolatey bad packages & temp files | Yes | Directory clean |
| `temp` | Windows user and system temp folders | Yes | Directory clean (skips locked files) |
| `go` | Go build cache (`%LocalAppData%\go-build`) | Yes | Native: `go clean -cache` |
| `composer` | Composer cache (`%AppData%\Composer\cache`) | Yes | Native: `composer clear-cache` |
| `poetry` | Python Poetry cache | Yes | Directory clean |
| `conda` | Conda package cache | Yes | Native: `conda clean --all --yes` |
| `playwright` | Playwright & Puppeteer browser binaries | No (opt-in) | Directory clean |
| `vscode` | VS Code cache, logs, and extension VSIXs | Yes | Directory clean |
| `visualstudio` | Visual Studio `ComponentModelCache` | Yes | Directory clean |
| `jetbrains` | JetBrains IDE caches (`%LocalAppData%\JetBrains`) | Yes | Directory clean |
| `uipath` | UiPath logs, `.cache`, and `NuGetResolveResults` | Yes | Directory clean |
| `thumbnails` | Windows Explorer thumbnail cache | Yes | Directory clean |
| `recyclebin` | Per-user `$Recycle.Bin` folders across drives | Yes | Directory clean |
| `wer` | Windows Error Reporting archives & crash dumps | Yes | Directory clean |
| `shadercache` | DirectX, NVIDIA, AMD, and Intel shader caches | Yes | Directory clean |
| `winupdate` | Windows Update download cache | No (opt-in) | Directory clean |
| `deliveryopt` | Windows Delivery Optimization cache | No (opt-in) | Directory clean |
| `docker` | Unused Docker containers, images, volumes | No (opt-in) | Native: `docker system prune -f` |
| `chrome` | Chrome profile caches (`Cache`, `Code Cache`) | Yes | Directory clean |
| `edge` | Edge profile caches (`Cache`, `Code Cache`) | Yes | Directory clean |
| `brave` | Brave profile caches (`Cache`, `Code Cache`) | Yes | Directory clean |
| `island` | Island profile caches (`Cache`, `Code Cache`) | Yes | Directory clean |
| `firefox` | Firefox profile caches (`cache2`) | Yes | Directory clean |
| `teams` | New & classic Microsoft Teams caches | Yes | Directory clean |
| `slack` | Slack Electron caches | Yes | Directory clean |
| `discord` | Discord Electron caches | Yes | Directory clean |
| `spotify` | Spotify local storage & data caches | Yes | Directory clean |
| `zoom` | Zoom logs (`%AppData%\Zoom\logs`) | Yes | Directory clean |
| `office` | Microsoft Office file/Wef caches & Outlook RoamCache | Yes | Directory clean |
| `outlook` | New Outlook page caches/logs & classic opened attachments | Yes | Directory clean |
| `venv` | Python `.venv` / `venv` directories under home | No (opt-in) | Directory clean |
| `node_modules` | `node_modules` directories under home | No (opt-in) | Directory clean |
| `rust-target` | Rust `target/` directories under home | No (opt-in) | Directory clean |
| `dotnet-build` | .NET `bin/` and `obj/` build folders under home | No (opt-in) | Directory clean |
| `windowsold` | `C:\Windows.old` | No (report-only) | Measured only (use Disk Cleanup) |
| `vhdx` | WSL / Docker virtual disks (`.vhdx`) | No (report-only) | Measured only (`wsl --shutdown` + compact) |
| `outlook-data` | Outlook mailbox copies (`.ost`/`.nst`) | No (report-only) | Measured only (manual re-sync) |
| `huggingface` | Hugging Face model cache (`~/.cache/huggingface`) | No (report-only) | Measured only (`huggingface-cli delete-cache`) |
| `torch` | PyTorch model weights (`~/.cache/torch`) | No (report-only) | Measured only (manual delete) |
| `ollama` | Ollama installed models (`~/.ollama/models`) | No (report-only) | Measured only (`ollama rm <model>`) |

---

## License

MIT / Apache-2.0
