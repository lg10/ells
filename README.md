<p align="center">
  <img src="docs/images/banner-en.png" alt="ells — SSH belongs in the terminal" width="100%">
</p>

<p align="center">
  <a href="https://github.com/lg10/ells/actions/workflows/ci.yml"><img src="https://github.com/lg10/ells/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-green" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/rust-1.85%2B-orange?logo=rust&logoColor=white" alt="Rust 1.85+">
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-blue" alt="Windows / macOS / Linux">
  <a href="https://github.com/lg10/ells/releases"><img src="https://img.shields.io/github/v/release/lg10/ells?label=release&color=blue" alt="Release"></a>
  <a href="https://github.com/lg10/ells/releases"><img src="https://img.shields.io/github/downloads/lg10/ells/total?label=downloads" alt="Downloads"></a>
  <a href="CHANGELOG.md"><img src="https://img.shields.io/badge/changelog-keep%20a%20changelog-informational" alt="Changelog"></a>
  <a href="SECURITY.md"><img src="https://img.shields.io/badge/security-policy-red" alt="Security policy"></a>
</p>

<p align="center"><a href="README_zh.md">简体中文</a> · <b>English</b></p>

<p align="center">Homepage <a href="https://ells.cn">ells.cn</a> · Repo <a href="https://github.com/lg10/ells">GitHub</a> · <a href="CHANGELOG.md">CHANGELOG</a> · <a href="SECURITY.md">SECURITY</a></p>

**ells** is an all-in-one terminal SSH client written in pure Rust. It embeds a real terminal emulator (vt100) inside a fast TUI, so remote sessions keep their colors and programs like `vim`/`htop` render correctly — while adding the workflow features a plain `ssh` lacks: an encrypted credential vault, SFTP file browsing, Xshell-style `sz`/`rz` transfer interception, local port forwarding with a tunnel manager, an operation log and session transcripts you can actually read back, and a headless CLI so the same vault works from scripts and CI. All of it driven with a few keystrokes or the mouse.

![ells TUI demo](docs/images/demo.gif)
*Recorded from the real binary: filter hosts with `/`, open tunnels with `t`, global settings with `s` — every frame replayed from the original pty byte stream.*

## Why another SSH client?

`ssh` only takes care of getting you connected. Where the password is written down, which key format you have, opening a second window just to move a file, tunnels that silently die, what actually ran on that box yesterday — none of that is its job, so it all ends up scattered across your memory, your scripts and another terminal.

ells pulls it into one terminal: the vault holds credentials, SFTP moves files, the tunnel manager owns forwards, the audit log keeps what happened, and the headless CLI lets the same things run from scripts. One binary, one vault — the TUI and your scripts see the same hosts.

## Features

### Credentials & hosts

- 🔐 **Encrypted vault** — hosts and passwords live in `~/.ells/vault.bin`, protected by a master password (Argon2id KDF + XChaCha20Poly1305 AEAD). Optional auto-unlock and in-app master-password change.
- 🗂 **Host manager** — aliases, per-host auth (password / private key / **ssh-agent & Pageant**), notes, groups, tags and one-alias-per-line **ProxyJump bastions** with loop detection.
- ⌨️ **Auth formats that just work** — PKCS#8, PKCS#1 RSA (`BEGIN RSA PRIVATE KEY`), OpenSSH keys, and legacy **DEK-Info / 3DES-encrypted PEM** decrypted natively.
- 🧭 **Groups · tags · favorites · fuzzy filter** — sectioned by group, four sort modes, collapsible groups, match highlighting in aliases, a right-aligned last-used stamp and `hits n/m` while filtering.

<p align="center">
  <img src="docs/images/en/host-list.png" alt="ells host list">
  <br>
  <sub>Host list — groups, favorites, live sessions, per-host forwards and a last-used stamp on every row.</sub>
</p>

### Terminal

- 🖥 **Embedded terminal** — a real vt100 emulator with ANSI/256/true-color, configurable keepalive (5–3600 s), `Ctrl-Q` for a raw **passthrough** escape hatch and `Ctrl-L` to redraw.
- 🪟 **Multi-session tabs** — one process, several servers. Background tabs keep their own output, transfers and state; `Ctrl-G` pops back to the host list without dropping a connection.
- 🎨 **Output highlighting** — `docker ps` columns, `kubectl`, log levels, HTTP methods, IPv4 addresses and percentages are colorized on the fly, without overriding a program's own ANSI colors.
- 🖱 **Mouse & clipboard** — drag-release copies (writes the system clipboard on macOS, OSC 52 elsewhere), and `Cmd+C` / `Ctrl+Shift+C` copies the selection again; wheel scrollback with colors, clickable tabs and buttons, and a terminal tab title that follows the page.

<p align="center">
  <img src="docs/images/en/session.png" alt="Session view">
  <br>
  <sub>Session view — embedded terminal, column-coloured <code>docker ps</code>, and the remote metrics row.</sub>
</p>

### Files, tunnels & health

- 📦 **`sz` / `rz` interception** — protocol-level ZMODEM detection (tuned against real `lrzsz` byte streams) reroutes transfers over SFTP with progress bars and native Save-As / file pickers. No ZMODEM daemon on the remote side.
- 📁 **SFTP browser** — `Ctrl-S` opens a remote file browser with mouse support, aggregated progress, upload (file or whole directory), download, mkdir, rename, chmod, delete, cancel-in-flight and local editing that uploads on save.
- 🔀 **Local port forwarding** — `-L` / `-D` rules per host with a cell-by-cell table editor, a port map showing the ports actually bound, and auto-allocated local ports (leave one blank) so two hosts stop fighting over 8080.
- 🔁 **Auto-reconnect** — exponential backoff from 1 s to 60 s (±20% jitter) for sessions and tunnels. A noisy link heals itself; a refused host key still stops and asks, and a session you ended yourself is never retried.
- 📊 **Remote host metrics** — a fixed bottom row with CPU / memory / disk and load average, collected over the connection you already authenticated (SFTP first, one-shot `df` fallback). No second SSH connection and no touching the PTY you are typing into.

<p align="center">
  <img src="docs/images/en/sftp.png" width="49%" alt="SFTP browser">
  <img src="docs/images/en/tunnels.png" width="49%" alt="Port forwarding panel">
  <br>
  <sub>SFTP browser · Port forwarding with the live port map.</sub>
</p>

### Scripts, safety & traceability

- 🖧 **Headless CLI** — `list` / `exec` / `sftp` / `tunnel` / `export` / `completions` with a fixed exit-code contract (0 OK · 1 failure · 2 usage or safety gate · 124 timeout). Same vault as the TUI; no password or key material is ever printed.
- 🧳 **Temporary connection (`ells temp`)** — an outer program can launch the UI straight to a host from the local terminal; the host lives in memory only (no vault, audit log or session logs). Auth supports `--auth agent|none|key|password|auto` (default `agent`; secrets are read from environment variables only, never argv), host keys are still verified, and `--host-key` / `--insecure-host-key` adjust the host-key policy.
- 🔑 **Host-key TOFU** — first-seen keys are confirmed and recorded in `~/.ells/known_hosts` (OpenSSH format; existing `~/.ssh/known_hosts` entries are honoured). A changed key blocks the session; `-y` / `ELLS_YES=1` auto-accepts first-seen keys for scripts.
- 📜 **Audit log & transcripts** — an append-only operation log (connects, transfers, tunnels, vault saves, master-password changes) and per-session transcripts in `~/.ells/logs`, both readable in-app.
- 🪪 **Known-hosts panel** — see and forget entries in ells's own `known_hosts`; `~/.ssh/known_hosts` is displayed read-only and never modified.

### Install & collaboration

- 🔄 **In-app updates** — one HEAD request per start across parallel mirrors, streamed SHA256 verification and an in-place swap. A checksum mismatch never touches the running binary.
- 📥 **Two-way `~/.ssh/config`** — import existing hosts with `i` (only aliases you don't have; nothing you filled in is overwritten) and export an ssh_config snippet with `x` — including forwards, **never a password**.
- 🌏 **Bilingual UI** — Simplified Chinese or English, following the system locale or pinned in Settings (`ELLS_LANG=zh|en` overrides). Four themes, native OS dialogs, zero telemetry.

## Platforms

| Platform | Artifact | Status | Notes |
| --- | --- | --- | --- |
| Windows 10/11 (x86_64) | `ells-windows-x86_64.exe` | ✅ primary dev target | Use **Windows Terminal**: legacy conhost has poor mouse / OSC 52 support |
| macOS (x86_64 / Apple Silicon) | `ells-macos-universal` | ✅ prebuilt universal binary | The one-line installer picks the right build. Prefer **iTerm2** (Terminal.app works too: copying on macOS writes the system clipboard directly) |
| Linux (x86_64) | `ells-linux-x86_64` | ✅ prebuilt binary | Native file dialogs need a desktop session (X11/Wayland); headless TTY can't open pickers |
| Linux (aarch64) | no prebuilt package | build from source | The install script fails with "only x86_64 is published"; in-app updates point you at the installer instead of swapping in a binary that cannot run |

Release assets are cross-built on tag: Linux x86_64, Windows x86_64, and macOS aarch64 + x86_64 (lipo'd into one universal binary). Nothing in the codebase is platform-specific by design (`ring` crypto backend, pure-Rust terminal stack).

## Quick start

### One-line install

**macOS / Linux** (bash / zsh):

```bash
curl -fsSL https://raw.githubusercontent.com/lg10/ells/main/install.sh | sh
```

**Windows** (PowerShell):

```powershell
irm https://raw.githubusercontent.com/lg10/ells/main/install.ps1 | iex
```

Reopen your terminal afterwards, and both `ells` and the short command `s` are ready (the installer sets up PATH; on PowerShell it also registers an `s` function in your profile — cmd needs nothing extra). Both installers verify `SHA256SUMS.txt` and refuse to run on a mismatch.

### First run

First run asks you to create a master password and a vault (`Tab` toggles plaintext echo, and the bar under the field runs on this machine's measured key-derivation time). Add a host with `a`, then press Enter to connect.

### Pin a version / custom dir / update sources

macOS / Linux:

```bash
ELLS_VERSION=v0.3.0 curl -fsSL https://raw.githubusercontent.com/lg10/ells/main/install.sh | sh
ELLS_INSTALL_DIR=/usr/local/bin curl -fsSL https://raw.githubusercontent.com/lg10/ells/main/install.sh | sh
ELLS_UPDATE_SOURCES="https://gh-proxy.com,https://ghfast.top" curl -fsSL https://raw.githubusercontent.com/lg10/ells/main/install.sh | sh
```

Windows PowerShell:

```powershell
$env:ELLS_VERSION="v0.3.0"; irm https://raw.githubusercontent.com/lg10/ells/main/install.ps1 | iex
$env:ELLS_INSTALL_DIR="$env:USERPROFILE\bin"; irm https://raw.githubusercontent.com/lg10/ells/main/install.ps1 | iex
$env:ELLS_UPDATE_SOURCES="https://gh-proxy.com,https://ghfast.top"; irm https://raw.githubusercontent.com/lg10/ells/main/install.ps1 | iex
```

`ELLS_UPDATE_SOURCES` takes a comma / semicolon / whitespace separated list of `github` (direct) or mirror prefixes such as `https://gh-proxy.com`. Leave it empty to use the built-in direct source plus several public accelerators; sources are probed in parallel, ranked by version and latency, and retried in turn when one fails, with checksums cross-checked across sources. If installation misbehaves, run `sh diagnose.sh` — it prints the shell, curl, architecture and proxy decisions the installer is about to make.

### Building from source

Requires **Rust 1.85+** (edition 2024):

```bash
cargo build --release -p ells   # binary at target/release/ells(.exe)
cargo test                      # unit tests (vault crypto, zmodem, highlight…)
```

On Linux, install the system packages `pkg-config libwayland-dev` first (rfd's XDG-portal stack links against wayland). Prebuilt binaries / the one-line installer need none of this.

Local integration testing uses `tests/fake_sshd.py`, a paramiko-based throwaway SSH/SFTP server (Python 3 + `pip install paramiko`).

## Updating in place

Once installed you rarely need the installer again. ells checks for a newer release in the background on **every start** — no binary download, no anonymous API quota. When there is something newer, the host list grows a `[vX.Y.Z update available]` badge; click it (or press Enter on the **Auto-update** row in Settings) and the confirm dialog:

1. downloads the asset for your platform (`ells-linux-x86_64` / `ells-macos-universal` / `ells-windows-x86_64.exe`) next to the running binary;
2. hashes it with SHA256 **while streaming** and compares against the release's `SHA256SUMS.txt`: the direct GitHub checksum wins, otherwise at least two sources must agree. On a mismatch, a short body, or content that is not a native binary, the temp file is deleted, the next source is tried, and **nothing is replaced**;
3. swaps the new binary in. A running image on Windows cannot be deleted but can be renamed, so `ells.exe` becomes `ells.exe.old` and the new file takes its place; your current session keeps running, and a failed swap is renamed back;
4. tells you the new version is in place — the file on disk is new, the process is still old. Press Enter / **Restart now** to reload it. The dialog says up front how many live sessions that would drop.

`Esc` / **Cancel download** aborts a download in progress and cleans up the temp file. The startup check fails **silently** (no network should not block you); explicit checks report a reason in the UI language. The next start sweeps leftover `.old` files and temp files older than a day.

- Prefer not to be checked: `←` on the **Auto-update** row (`auto_update=false`). Enter still checks by hand.
- `ells --check-update` prints the result and exits — no download, no TUI, no terminal state touched.
- The last check is cached in `~/.ells/update.cache` (a version and a timestamp, nothing about your hosts).
- Sources: `ELLS_UPDATE_SOURCES` or `update_sources=` in `settings.ini` — the same contract the installers use. The old `ELLS_API_URL` / `ELLS_DOWNLOAD_URL` / `ELLS_RELEASE_URL` are deprecated and ignored.
- Platforms with no prebuilt package (e.g. Linux aarch64) are pointed at the install scripts instead of being overwritten with something that cannot run.

## Uninstall

```bash
curl -fsSL https://raw.githubusercontent.com/lg10/ells/main/uninstall.sh | sh
# also delete ~/.ells (irreversible):
curl -fsSL https://raw.githubusercontent.com/lg10/ells/main/uninstall.sh | sh -s -- --purge
```

```powershell
irm https://raw.githubusercontent.com/lg10/ells/main/uninstall.ps1 | iex
$env:ELLS_PURGE="1"; irm https://raw.githubusercontent.com/lg10/ells/main/uninstall.ps1 | iex
```

Uninstalling removes the binaries, the PATH entry and the PowerShell `s` function, but **keeps `~/.ells`** (vault, `known_hosts`, settings) — removing a binary must not destroy credentials. ells writes no registry keys and installs no services, so removing the `ells` / `s` binaries by hand is just as clean. Use `--purge` / `ELLS_PURGE=1` only once you are sure: a master password can never be recovered.

## Headless CLI

The same vault, without starting the UI — for scripts, CI and troubleshooting:

```
ells [ALIAS] [--dev] [-y] [--check-update]
ells <subcommand> …    headless, for scripts and CI: list · exec · sftp · tunnel · export · completions
ells temp --host H [--auth mode] [--user U] [--port 22] [--label name] [-y]    temporary connection (UI; nothing saved)
```

| Subcommand | What it does |
| --- | --- |
| `list` | List the hosts in the vault (`--format table\|json`, optional `--filter`) |
| `exec` | Run a remote command non-interactively (`--tty`, `--stdin`, `--timeout`); the remote command's exit code is passed through |
| `sftp` | `ls` / `get` / `put` / `rm` / `chmod`; overwrite needs `--yes`, directories need `--recursive` |
| `tunnel` | Run just the configured forwards and stay up; Ctrl-C stops them. Every status line carries the local ports actually bound, auto-allocated ones marked |
| `export` | Write the vault out as ssh_config (stdout by default, `--out` for a file) |
| `completions` | Print a shell completion script: `ells completions bash` |

Run `ells <subcommand> --help` for every flag. Exit codes are part of the contract: **0** OK · **1** failure (connect, auth or host-key refusal, or the remote command returned non-zero) · **2** usage or safety gate (a missing `--yes`, with the reason on stderr) · **124** `--timeout` hit. One red line: no password, private key material or master password is ever printed — `--format json` only carries public metadata.

TUI flags:

- `ALIAS` — connect to this host alias right after unlock (the installed short command `s <alias>` does the same).
- `--dev` — load plaintext hosts from `~/.ells/hosts.dev.toml` (development only, nothing is persisted).
- `-y, --yes` — auto-accept and record a first-seen host key; key *changes* are still refused.
- `--check-update` — print whether a newer release exists and exit — no download, no TUI.

### Temporary connection (`ells temp`)

An outer program can open the UI in the local terminal straight to one host without leaving a trace in the vault:

```bash
ells temp --host 10.0.0.5 --user root [--port 22] [--label name] [--auth mode] [-y]
```

- The host lives in memory only: nothing is written to `vault.bin`, `audit.log` or session logs; master-password unlocking and `~/.ells` startup chores are skipped, and host-editing keys (add / edit / delete / import, etc.) are blocked in the list. Missing options or credentials fail immediately without prompting, and the vault is never read.
- `--auth` modes (default `agent`, identical to 0.3.3):
  - `agent` — ssh-agent / Pageant only (`ssh-add` first).
  - `none` — send a single `none` user-auth request, for inner proxies that allow it; a rejection lists the server's remaining methods.
  - `key` — use `--identity <private key path>`; a passphrase comes from `ELLS_IDENTITY_PASSPHRASE`.
  - `password` — the password comes from `ELLS_PASSWORD` (plaintext on the command line is not accepted).
  - `auto` — try `none → agent → (key when --identity is given)`, recording every failed step's reason in the error.
- Host keys are still verified and recorded in `~/.ells/known_hosts`. `--host-key record|accept-new|reject` (default `record`): under `record`, `-y` / `ELLS_YES=1` auto-accepts a first-seen key while key changes are still refused; `accept-new` accepts and overwrites first-seen and changed keys; `reject` only accepts a recorded matching key. `--insecure-host-key` is an alias for `accept-new` and **must only be used for caller-owned loopback endpoints such as `127.0.0.1`**, never for real remote hosts.
- Capability probe: `ells --version --json` prints `version` and `features` (including `temp-auth-none`, `temp-auth-key`, `temp-auth-auto`), and `ells temp --help` always lists `--auth`.

Environment: `ELLS_LOG=1` logs to stderr; `ELLS_ZMODEM_LOG=1` additionally writes sz/rz interception diagnostics to `~/.ells/zmodem.log`; `ELLS_YES=1` == `-y`; `ELLS_MASTER` feeds the master password to the headless subcommands (the first stdin line works too when you pipe); `ELLS_IDENTITY_PASSPHRASE` supplies the key passphrase for `ells temp --auth key` / `auto`; `ELLS_PASSWORD` supplies the password for `ells temp --auth password`; `ELLS_UPDATE_SOURCES` selects update sources (`github` or mirror prefixes, comma / semicolon separated); `ELLS_LANG=zh|en` overrides the UI language (the default follows the system).

Config lives in `~/.ells/`: `vault.bin` (credentials), `settings.ini`, `known_hosts`, `audit.log` (operation log), `logs/` (session transcripts), `ssh_config.export` (the `x` output), `update.cache` (last update check).

### Key bindings (essentials)

| Screen | Keys |
|----------|------|
| Host list | `↑↓/j k` select · `Enter` connect (a host already connected just switches back to its tab) · `a` add (with the selected host as template: user/port/auth/key/jump/group/tags/forwards carry over, alias, hostname and passwords stay blank) · `e` edit · `d` delete (with confirm) · `s` settings · `i` import `~/.ssh/config` · `x` export ssh_config (never a password) · `p` edit the selected host's forward rules as a table · `m` port map · `/` filter (header shows `hits n/m`, matched letters light up) · `f` favorite · `Space` fold/unfold the current group · `z` fold or unfold every group · `o` cycle sort mode (default · recent · alias · group) · `t` tunnels · `h` known hosts · `l` audit log · `v` session transcripts · `?`/`F1` help · `q`/`Ctrl-C` quit; group headers read `▾ prod (3)`, rows are prefixed `●` connected / `○` dialing, each row ends with its last-used stamp, and the tab bar on top clicks you back into a session |
| Panels | `t` tunnel manager: `space`/`s` start or stop the selected host · `Enter` edit its rules as a table · `m` port map (the button on top is clickable too) · `x` stop all (`▲` ready `◐` dialing/reconnecting `▼` failed) · `h` known keys: `d` forget an entry in `~/.ells/known_hosts` (`~/.ssh/known_hosts` is read-only and never touched) · `l` audit log: `↑↓`/`PgUp`/`PgDn` scroll `~/.ells/audit.log` · `v` session transcripts: `↑↓` pick a file, `Enter` read it, `d` delete it. All close with `Esc`/`q`/their own key |
| Rule table | Opened by `p` on the host list or `Enter` in the tunnel manager: `↑↓` rows · `←→`/`Tab` cells (on the first column `←→` cycles the kind `L`/`D`/`R`) · `Ctrl-N` add row · `Ctrl-D` delete row · `Ctrl-C` clear the cell · `Enter` save · `Esc` discard everything; an empty **local port** cell means "let the OS pick one", and a row that collides with another rule gets a `⚠` plus a line naming which host shares that port. Saving while the tunnel runs restarts it with the new rules |
| Port map | `m` (host list or tunnel manager): four columns — `host / rule / actually listening / state`. The ports an auto-allocated rule landed on are only visible here (marked `(auto)`); when two hosts want the same fixed port the button on the tunnel manager turns into `⚠ 8080 shared by several hosts`. Close with `m`/`Esc`/`q` |
| Tabs | `F2` new tab · `F5` next · `F6` previous · click the tab bar to switch, `+` to create · `Ctrl-]` close current tab (back to the list when it is the only one; press twice while a transfer runs) · `Ctrl-G` hop to the host list without dropping the connection, press again to return |
| Session | any key → remote · `Ctrl-Q` embedded/passthrough · `Ctrl-S` SFTP browser · `Ctrl-L` redraw · `Ctrl-]` close tab · `Ctrl-G` host list (stays connected) · wheel = scrollback · drag = select, copies on release (system clipboard on macOS, OSC 52 elsewhere); `Cmd+C`/`Ctrl+Shift+C` copies the selection again · `F3` search scrollback (`/` works while scrolled, `n`/`N` step through hits) · `F1` help; the fixed bottom row shows the remote host's CPU/memory/disk percentages (auto-hidden on hosts that yield nothing) |
| Browser | `Enter` open/download · `u` upload file · `U` upload a whole directory · `d` download · `e` edit locally (uploads on save) · `m` mkdir · `n` rename · `c` chmod (octal `600`/`0644`, permission bits only) · `D` delete (recursive, confirmed) · `Ctrl-C` cancel all transfers · `r` refresh · `Backspace` up · `Esc` back · the tab bar up top works here too |
| Form | `Tab/↑↓` move · `←→` switch auth method · `Ctrl-F` pick private key · `Ctrl-J` pick bastion host · `Ctrl-R` reveal the password / key passphrase while the cursor is on it · `Enter` on those two fields opens the picker directly · save via the **Save** button or Enter when focused; the three `＊` fields (alias, host, user) are required and a rejected save names only what is actually missing; for password auth the password may be left empty — ells asks for it when connecting (used for that connection only, never written to the vault); while the cursor sits on **Group** the line below lists every existing group with its host count — type a known name to join it, a new one to create it; **Tags** are comma-separated and **Forwards** holds ssh-style `-L`/`-D` rules separated by spaces (a rule may drop its local port: `-L db:5432`); rather than counting spaces, cancel the form and press `p` on the host list to fill the same rules cell by cell |
| Dialogs | `←→/Tab` switch option · `Enter` confirm · `Esc` cancel |

`?` (list / browser) and `F1` (session) open the full in-app help page.

The tab and session chords above (`F2`/`F5`/`F6`/`Ctrl-]`/`Ctrl-G`/`Ctrl-S`/`Ctrl-Q`/`Ctrl-L`/`F3`) are defaults only. Remap them from the host list via `s` → settings → **Shortcuts**: focus a row, press Enter, then hit the new key. F2–F9 and Ctrl/Alt combinations are accepted — `F1` stays on the help page. A chord already taken by another action swaps the two, and every change is written to `~/.ells/settings.ini` right away.

Chords are normalized to the same byte on all three platforms: terminals on macOS and Linux send `Ctrl-]` as the control byte crossterm reports as `Ctrl-5`, so ells treats the two as one binding and the defaults now fire on Windows, macOS and Linux alike. `Ctrl+digits`, `Ctrl+Space` and `Ctrl-/` are rejected because they collide with other bytes or with Windows Terminal's own shortcuts, and the panel footer prints the caveats for the platform you are running on.

## Themes and settings

Colors are a setting too: `s` → settings → **Theme** cycles four palettes with `Enter` or `←→` — **follow-terminal** (ells paints no background at all and reuses your terminal's own theme — fits macOS Terminal, iTerm2, WezTerm and Windows Terminal alike, and **the default on every platform**), **dark** (painted black/dark-gray backgrounds, a safe fallback when you don't know what the terminal's palette is), **high contrast** (no small gray text; hierarchy comes from bold and reverse) and **light** (dark text for light-background terminals). A switch previews immediately and is only written to `theme=` in `~/.ells/settings.ini` when you hit **Save**; **Cancel** reverts the preview.

Three more settings rows decide what you can look up afterwards, whether ells keeps the bottom row for itself, and whether a drop heals itself:

- **Session logs** — `Enter` toggles writing `~/.ells/logs` files (`session_log=`, on by default). Turning it off only affects connections made afterwards; existing transcripts stay readable in `v` and are still pruned after 30 days.
- **Host metrics** — `Enter` toggles the CPU/memory/disk row at the bottom of the session page (`metrics=`, on by default). Off — or a host that yields nothing — gives that row back to the terminal: viewport height, the PTY `SIGWINCH` and mouse hit-testing all read the same row count, so the remote screen is never clipped by one row. Turning it on retro-arms sessions that are already up.
- **Auto-reconnect** — `Enter` cycles `off → 1 → 2 → 3 → 5 → unlimited`, `←→` steps; written as `reconnect_attempts=` (`0` = ask me each time, `9999` is shown as unlimited). The backoff curve itself is tuned in `settings.ini`: `reconnect_initial_ms` (default 1000), `reconnect_max_ms` (default 60000), `reconnect_stable_secs` (how long a session must survive before the ladder restarts at attempt 1, default 30) and `reconnect_jitter` (0–0.5, default 0.2 — it only ever pushes a retry later, never earlier, so a fleet of connections doesn't retry in the same second). While a retry is queued the status line reads "reconnecting in N s (attempt n/m) · Ctrl-] to stop". Two cases never auto-retry: a session you ended yourself, and a refused host key — that is a security event, so it stops and asks.

## How it works

```
crates/
  ells-core        SSH (russh) client, vault crypto, host model, keepalive, host-key
                   TOFU, port forwarding + tunnel manager, ssh_config both directions,
                   audit log, session transcripts, atomic writes, reconnect backoff,
                   fuzzy filter
  ells-term        vt100 emulator wrapper (screen, scrollback, DSR/DA answers)
  ells-transfer    SFTP upload/download engine with throttled progress + chmod parsing
  ells-lang        the zh/en string catalog: a Chinese source sentence is the key,
                   looked up only at render time
  ells             the TUI application and headless CLI (ratatui + crossterm): UI,
                   zmodem interception, settings, keybindings
install.sh / install.ps1      one-line install: latest release, SHA256 verify,
                              PATH setup, `s` registration
uninstall.sh / uninstall.ps1  removal; keeps ~/.ells unless --purge / ELLS_PURGE=1
diagnose.sh        one-shot install-environment report (shell, curl, arch, proxy)
scripts/smoke.*    build the debug binary, seed hosts.dev.toml, launch the UI
tools/             repo self-checks (e.g. the bash-3.2 expansion-adjacency lint)
tests/fake_sshd.py headless SSH+SFTP+ZMODEM test server
.github/workflows/ ci.yml (3-platform build + test + install smoke),
                   release.yml (tag → four target artifacts + SHA256SUMS.txt, release
                   notes cut from CHANGELOG)
```

One vault, two front ends: the TUI handles interaction and the headless CLI handles scripts — both read and write the same files under `~/.ells/` (`vault.bin`, `settings.ini`, `known_hosts`, `audit.log`). The installers share the same update-source contract, so installing, updating and checking a version all go through one path.

## Status

ells is at **0.3.2**. It is stable enough for daily use, but during 0.x the internals may still change — the `ELLSVAULT` v1 vault file format stays compatible.

- Host management, vault, SFTP, ZMODEM interception, port forwarding, multi-session tabs, auto-reconnect, audit log and transcripts, and the headless CLI have landed.
- The UI is bilingual: it follows the system language by default and can be pinned to Chinese or English in Settings.
- Windows / macOS / Linux packages are built by CI on tag push, with in-app self-updates (streamed SHA256 verification; a mismatch never replaces the binary).
- `-R` remote forwarding is not supported yet — see the roadmap below.

## Roadmap

- `-R` remote port forwarding (such rules are stored, editable in the table and exported to `ssh_config`, but ells refuses to start them with an explicit "not supported" instead of silently doing nothing).
- Multi-select and batch queues in the SFTP browser.

Everything else — the headless CLI, local port forwarding with the tunnel manager, the rule table editor and port map, auto-allocated local ports, groups · tags · favorites · fuzzy filter, the audit log and session transcripts, the known-hosts panel, remote `chmod`, auto-reconnect backoff, host-key TOFU, ssh-agent/Pageant authentication, prebuilt packages for all three platforms and multi-session tabs — has already landed; per-release details live in [CHANGELOG.md](CHANGELOG.md).

## Releasing

Releases are cut by pushing a version tag; [`.github/workflows/release.yml`](.github/workflows/release.yml) cross-builds all three platforms (Linux x86_64, Windows x86_64, a universal macOS binary), produces `SHA256SUMS.txt`, and takes the release notes from the matching `CHANGELOG.md` section.

1. Bump the workspace `version` in `Cargo.toml`, rename the "Unreleased" section in `CHANGELOG.md` to `[x.y.z] - date`, and commit;
2. Tag and push: `git tag v0.3.3 && git push origin v0.3.3`.

## Contributing & security

- Before sending a change, run `cargo test`; CI builds, tests and runs the install smoke on all three platforms.
- Bugs and feature requests use the repo's [issue templates](.github/ISSUE_TEMPLATE) — please update to the latest release first, and scrub hostnames, paths and usernames from any log you attach.
- **Security vulnerabilities go through a private report**, never a public issue: see [SECURITY.md](SECURITY.md).

## License

ells is released under the [MIT License](LICENSE).

---

If this project is useful to you, a star helps other people find it. ⭐