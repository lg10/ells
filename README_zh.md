<p align="center">
  <img src="docs/images/banner-zh.png" alt="ells — SSH 这件事，不该离开终端" width="100%">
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

<p align="center"><b>简体中文</b> · <a href="README.md">English</a></p>

<p align="center">官网 <a href="https://ells.cn">ells.cn</a> · 仓库 <a href="https://github.com/lg10/ells">GitHub</a> · 更新日志 <a href="CHANGELOG.md">CHANGELOG</a> · 安全策略 <a href="SECURITY.md">SECURITY</a></p>

**ells** 是一个纯 Rust 编写的一体化终端 SSH 客户端。它在高速 TUI 里内嵌了一个真正的终端模拟器（vt100），远程会话的颜色、`vim`/`htop` 等全屏程序都能正确渲染；同时补齐了原生 `ssh` 缺少的工作流能力：加密凭据保险库、SFTP 文件浏览、Xshell 风格的 `sz`/`rz` 传输拦截、本地端口转发与隧道管理、事后还能回看的操作记录与会话落盘，以及一套能让同一份保险库进脚本和 CI 的无头 CLI——全部只需几个按键或一次鼠标点击。

![ells TUI 演示](docs/images/demo.gif)
*真实录制的 TUI：`/` 过滤主机、`t` 查看端口转发、`s` 打开全局设置——画面由真实二进制在 pty 中输出、按原始字节流逐帧回放。*

## 为什么还要一个 SSH 客户端？

`ssh` 只负责"连上去"。密码记在哪、私钥是什么格式、传个文件要另开 `scp`、隧道断了没人重连、昨天那台机器上到底执行过什么——这些都不在它的职责里，只能散落在你的记忆、脚本和另一个窗口里。

ells 把这些收进同一个终端：保险库管凭据、SFTP 管文件、隧道管理器管转发、操作记录管追溯，无头 CLI 让同一套东西进脚本。一个二进制，一份保险库，TUI 和脚本看到的是同一批主机。

## 功能

### 凭据与主机

- 🔐 **加密保险库** —— 主机与密码存于 `~/.ells/vault.bin`，由主密码保护（Argon2id 派生 + XChaCha20Poly1305 认证加密）；支持免密自动解锁、应用内修改主密码。
- 🗂 **主机管理** —— 别名、按主机的认证方式（密码 / 私钥 / **ssh-agent 与 Pageant**）、备注、分组、标签，以及带循环检测的 **跳板机（ProxyJump）**。
- ⌨️ **广泛兼容的私钥格式** —— PKCS#8、PKCS#1 RSA（`BEGIN RSA PRIVATE KEY`）、OpenSSH 格式，以及旧式 **DEK-Info / 3DES 加密 PEM**（ells 原生解密，无需转换）。
- 🧭 **分组 · 标签 · 收藏 · 模糊过滤** —— 分组分段显示，四档排序、分组折叠，过滤时别名命中字符点亮，标题显示 `命中 n/m`，行尾右对齐最近使用时间。

<p align="center">
  <img src="docs/images/host-list.png" alt="ells 主机列表">
  <br>
  <sub>主机列表——分组、收藏、在线状态、每台机器的转发规则与最近使用时间。</sub>
</p>

### 终端

- 🖥 **内嵌终端** —— 真正的 vt100 模拟器，完整支持 ANSI/256 色/真彩色；可配置 keepalive（5–3600 秒）扛住 NAT 空闲断连，`Ctrl-Q` 切换**直通模式**兜底，`Ctrl-L` 重绘。
- 🪟 **多会话标签页** —— 一个进程同时挂多台服务器，后台标签的输出、传输与状态继续跑；`Ctrl-G` 保持连接回到主机列表，再按一次切回。
- 🎨 **输出高亮** —— `docker ps` 按列分色（容器 ID / 镜像名 / 版本标签 / 容器名各一档，命令弱化）、`kubectl`、日志级别、HTTP 方法、IPv4 地址、百分比即时着色，且绝不覆盖程序自己发出的 ANSI 颜色。
- 🖱 **鼠标与剪贴板** —— 拖选松手即复制（macOS 写系统剪贴板，其余走 OSC 52）、选中后也可用 `Cmd+C` / `Ctrl+Shift+C` 再复制、滚轮回看历史且保留颜色、标签与按钮可点击，终端标签页标题随页面联动。

<p align="center">
  <img src="docs/images/session.png" alt="会话页">
  <br>
  <sub>会话页——内嵌终端、<code>docker ps</code> 分列着色，以及底部远端指标行。</sub>
</p>

### 文件、隧道与体检

- 📦 **`sz` / `rz` 拦截** —— 在远端输出流做协议级 ZMODEM 握手检测（针对真实 `lrzsz` 字节流反复调校），自动改走 SFTP 通道传输：进度条、系统原生"另存为 / 选择文件"对话框，远端无需 ZMODEM 服务端配合。
- 📁 **SFTP 文件浏览器** —— `Ctrl-S` 打开，支持鼠标与滚轮、聚合进度；上传文件或整个目录、下载、新建目录、重命名、改权限、删除、取消在途传输，还能本地编辑远端文件、保存即自动回传。
- 🔀 **本地端口转发** —— 每台主机可配 `-L` / `-D` 规则，表格编辑器逐格修改，端口映射总表列出实际绑定的端口；本地端口**留空交给系统分配**，两台主机想占同一个口也不会互挤。
- 🔁 **自动重连** —— 会话与隧道按指数退避自动重试（1 秒起、封顶 60 秒、±20% 抖动）。链路自己断了就自愈；主机密钥被拒或你自己退出的会话绝不重试，前者停下来问人。
- 📊 **远端主机指标** —— 会话页底部固定一行 CPU / 内存 / 磁盘与平均负载，数据走**那条已经认证好的连接**（优先 SFTP，必要时一次性 `df` 兜底）：不另开 SSH 连接、不碰你正在敲的 PTY、不在远端留进程。

<p align="center">
  <img src="docs/images/sftp.png" width="49%" alt="SFTP 浏览器">
  <img src="docs/images/tunnels.png" width="49%" alt="端口转发面板">
  <br>
  <sub>SFTP 浏览器 · 端口转发与端口映射。</sub>
</p>

### 脚本、安全与追溯

- 🖧 **无头 CLI** —— `list` / `exec` / `sftp` / `tunnel` / `export` / `completions`，退出码固定 0/1/2/124（成功 / 失败 / 用法与安全闸门 / 超时）。和 TUI 共用同一份保险库；**任何密码、私钥内容、主密码都不会被打印**。
- 🧳 **临时连接（`ells temp`）** —— 外层程序可直接在本地终端执行 `ells temp --host H --user U` 打开界面直连；主机只在内存里，不写保险库、操作记录与会话记录。认证支持 `--auth agent|none|key|password|auto`（默认 `agent`；口令类凭据只从环境变量读，不放进命令行），主机密钥照常校验，并可用 `--host-key` / `--insecure-host-key` 调整策略。
- 🔑 **主机密钥 TOFU** —— 首次连接确认并记入 `~/.ells/known_hosts`（OpenSSH 兼容格式，也读 `~/.ssh/known_hosts`）；密钥变化时阻断告警。批量场景用 `-y` / `ELLS_YES=1` 自动接受首次密钥，密钥变更仍然拒绝。
- 📜 **操作记录与会话落盘** —— 只追加的操作日志（连接、传输、隧道、保险库保存、改主密码）与每次连接保存的终端原始输出，都能在界面里回看。
- 🪪 **已知主机密钥管理** —— 查看、删除 ells 自己 `known_hosts` 里的记录；`~/.ssh/known_hosts` 只显示、永不改动。

### 安装与协作

- 🔄 **应用内更新** —— 每次启动只查一次版本（一个 HEAD 请求，不占匿名 API 限额），多个镜像并行探测；确认后边下边校验 SHA256 再原地替换，校验不过绝不碰正在运行的二进制。
- 📥 **`~/.ssh/config` 双向搬砖** —— `i` 导入已有主机（只新增库里没有的别名，绝不覆盖你填好的内容），`x` 导出 ssh_config 片段（含转发规则，**密码一条都不写**）。
- 🌏 **中英双语界面** —— 跟随系统语言自动切换，也可以在设置里固定（`ELLS_LANG=zh|en` 可覆盖），四种配色主题，系统原生文件对话框，零遥测。

## 支持的平台

| 平台 | 安装包 | 状态 | 说明 |
| --- | --- | --- | --- |
| Windows 10/11（x86_64） | `ells-windows-x86_64.exe` | ✅ 主力开发平台 | 建议使用 **Windows Terminal**：旧版 conhost 对鼠标 / OSC 52 支持不佳 |
| macOS（x86_64 / Apple Silicon） | `ells-macos-universal` | ✅ 预编译通用二进制 | 一行安装脚本自动挑对架构；推荐 **iTerm2**（系统自带的终端也能复制：macOS 上拖选松手直接写系统剪贴板） |
| Linux（x86_64） | `ells-linux-x86_64` | ✅ 预编译二进制 | 原生文件对话框需要桌面会话（X11/Wayland），纯无头 TTY 无法弹出 |
| Linux（aarch64） | 暂无预编译包 | 源码构建 | 安装脚本会明确报「仅发布 x86_64」；应用内更新也会提示改用安装脚本，而不是换上一个跑不起来的文件 |

发布资产按 tag 由 CI 交叉构建：Linux x86_64、Windows x86_64、macOS aarch64 + x86_64（lipo 合成通用二进制）。代码库不含平台特定实现（crypto 统一用 `ring`、终端栈纯 Rust）。

## 快速开始

### 一行安装

**macOS / Linux**（bash / zsh）：

```bash
curl -fsSL https://raw.githubusercontent.com/lg10/ells/main/install.sh | sh
```

**Windows**（PowerShell）：

```powershell
irm https://raw.githubusercontent.com/lg10/ells/main/install.ps1 | iex
```

安装完成后**重新打开终端**，`ells` 与短命令 `s` 即可直接使用（脚本会自动配置 PATH；PowerShell 下会在配置文件里注册 `s` 函数，cmd 无需额外处理）。脚本会强制校验 `SHA256SUMS.txt`，校验不过直接退出。

### 首次运行

首次运行会引导你设置主密码并创建保险库（输入时按 `Tab` 切换明文回显；回车后输入框下面那条进度带按本机实测的派生耗时走）。按 `a` 添加主机，回车即可连接。

### 指定版本 / 安装目录 / 更新源

macOS / Linux：

```bash
ELLS_VERSION=v0.3.0 curl -fsSL https://raw.githubusercontent.com/lg10/ells/main/install.sh | sh
ELLS_INSTALL_DIR=/usr/local/bin curl -fsSL https://raw.githubusercontent.com/lg10/ells/main/install.sh | sh
ELLS_UPDATE_SOURCES="https://gh-proxy.com,https://ghfast.top" curl -fsSL https://raw.githubusercontent.com/lg10/ells/main/install.sh | sh
```

Windows PowerShell：

```powershell
$env:ELLS_VERSION='v0.3.0'; irm https://raw.githubusercontent.com/lg10/ells/main/install.ps1 | iex
$env:ELLS_INSTALL_DIR="$env:USERPROFILE\bin"; irm https://raw.githubusercontent.com/lg10/ells/main/install.ps1 | iex
$env:ELLS_UPDATE_SOURCES="https://gh-proxy.com,https://ghfast.top"; irm https://raw.githubusercontent.com/lg10/ells/main/install.ps1 | iex
```

`ELLS_UPDATE_SOURCES` 指定更新源（逗号 / 分号 / 空格分隔）：`github` 表示官方直连，也可以写镜像前缀（如 `https://gh-proxy.com`）。留空则用内置的官方 + 多个公开加速镜像；每次并行测速、按版本与延迟排序，失败自动换源，校验和会跨源核对。安装出问题时先跑 `sh diagnose.sh`，它会打印本机 shell / curl / 架构 / 代理等判定结果。

### 从源码构建

需要 **Rust 1.85+**（edition 2024）：

```bash
cargo build --release -p ells   # 产物在 target/release/ells(.exe)
cargo test                      # 单元测试（保险库加密、zmodem 检测、高亮规则…）
```

Linux 源码构建需先安装系统依赖 `pkg-config libwayland-dev`（文件选择对话框 rfd 的 XDG 门户链路依赖 wayland）；预编译二进制 / 一行安装无需此步骤。

本地集成测试依赖 `tests/fake_sshd.py`——一个基于 paramiko 的一次性 SSH/SFTP/ZMODEM 测试服务器（`pip install paramiko`）。

## 应用内更新

装好之后一般不用再跑安装脚本。ells **每次启动**都在后台问一次"有没有新版本"——内置官方直连与多个公开加速镜像，并行探测版本与延迟，挑版本最新、响应最快的源；失败自动换下一个，全程不下载二进制、也不占匿名 API 限额。有新版本时主机列表顶部会出现 `【vX.Y.Z 可更新】` 徽标，点它（或进设置把光标移到「自动更新」按 Enter）弹确认框，确认后按顺序做四件事：

1. 下载本平台对应的发布资产（`ells-linux-x86_64` / `ells-macos-universal` / `ells-windows-x86_64.exe`）到 ells 所在目录的临时文件；
2. **边下边算 SHA256**，和发布里的 `SHA256SUMS.txt` 比对：官方直连的校验和优先，没有官方结果时要求至少两个源一致；不一致、没下完或内容不像本平台二进制（过小 / HTML 错误页）就删掉临时文件、自动换源，**绝不替换**；
3. 原地换上新二进制。Windows 上正在运行的镜像删不掉但能改名，于是先把 `ells.exe` 改成 `ells.exe.old` 再把新文件换进去，本次会话照常跑完；换失败会原样改回来；
4. 提示"新版本已就位"——盘上是新的了，进程还是旧的，点【立即重启】或按 Enter 换新安。确认框里会先说明这会断开手上几路会话。

下载途中按 `Esc` 或点【取消下载】随时中止，临时文件不留。启动那次自动检查失败是**静默**的（没网不该拦人），只有你主动检查 / 更新才会看到当前界面语言的失败原因；下次启动会顺手清掉残留的 `.old` 和超过一天的临时文件。

- 不想让它自己查：进设置把「自动更新」按 `←` 关掉（写入 `settings.ini` 的 `auto_update=false`），之后仍可在同一行按 Enter 手动检查。
- 脚本 / 排障：`ells --check-update` 只查版本、打印结果就退出，不启动界面、不碰终端。
- 上次检查的时间与版本号缓存于 `~/.ells/update.cache`（只有这两行，没有任何主机信息）。
- 更新源：`ELLS_UPDATE_SOURCES`（逗号 / 分号分隔的 `github` 或镜像前缀），也可以在 `settings.ini` 里写 `update_sources=`；留空用内置列表。和安装脚本同一套约定。旧的 `ELLS_API_URL` / `ELLS_DOWNLOAD_URL` / `ELLS_RELEASE_URL` 已废弃并被忽略。
- 没有预编译包的平台（例如 Linux aarch64）不会尝试自替换，而是提示改用安装脚本。

## 卸载

```bash
curl -fsSL https://raw.githubusercontent.com/lg10/ells/main/uninstall.sh | sh
# 连 ~/.ells 一起删（不可恢复）：
curl -fsSL https://raw.githubusercontent.com/lg10/ells/main/uninstall.sh | sh -s -- --purge
```

```powershell
irm https://raw.githubusercontent.com/lg10/ells/main/uninstall.ps1 | iex
$env:ELLS_PURGE='1'; irm https://raw.githubusercontent.com/lg10/ells/main/uninstall.ps1 | iex
```

卸载只清理二进制、PATH 条目和 PowerShell 里的 `s` 函数，**默认保留 `~/.ells`**（保险库、`known_hosts`、设置）——删二进制不该顺手毁掉凭据。ells 不写注册表，手工删掉安装目录里的 `ells` / `s` 也一样干净。确认不再需要这些主机时才用 `--purge` / `ELLS_PURGE=1`：主密码没有任何找回途径。

## 无头 CLI

同一份保险库，不启动界面也能用——脚本、CI、排障都靠它：

```
ells [ALIAS] [--dev] [-y] [--check-update]
ells <子命令> …            无界面，脚本 / CI 用：list · exec · sftp · tunnel · export · completions
ells temp --host H [--auth 方式] [--user U] [--port 22] [--label 名称] [-y]   临时连接（界面；不落盘）
```

| 子命令 | 作用 |
| --- | --- |
| `list` | 列出保险库里的主机（`--format table\|json`，可按关键词过滤） |
| `exec` | 非交互执行远端命令（`--tty`、`--stdin`、`--timeout`），远端命令的退出码原样透传 |
| `sftp` | `ls` / `get` / `put` / `rm` / `chmod`；覆盖要 `--yes`，删目录要 `--recursive` |
| `tunnel` | 只起配置好的转发并常驻，Ctrl-C 结束；每行状态带着实际绑定的本地端口，自动分配的标「（自动）」 |
| `export` | 把保险库导出成 ssh_config（默认打到标准输出，`--out` 写文件） |
| `completions` | 打印 shell 补全脚本：`ells completions bash` |

`ells <子命令> --help` 可以看全部参数。退出码是对外契约：**0** 成功 · **1** 失败（连不上 / 认证被拒 / 主机密钥被拒 / 远端命令非 0）· **2** 用法或安全闸门（差一个 `--yes` 之类，原因打在 stderr）· **124** `--timeout` 到点。红线只有一条：任何密码、私钥内容、主密码都不会被打印，`--format json` 里能出现的只有可公开的元数据。

TUI 侧的启动参数：

- `ALIAS` —— 解锁后立即连接该别名对应的主机（安装后的短命令 `s <别名>` 同义）。
- `--dev` —— 从 `~/.ells/hosts.dev.toml` 读取明文主机表（仅开发调试，不做持久化）。
- `-y, --yes` —— 首次见到的主机密钥自动接受并记录；密钥变更时仍然拒绝。
- `--check-update` —— 只检查有没有新版本，打印结果就退出（不下载、不启动界面）。

### 临时连接（`ells temp`）

外层程序可以直接在本地终端拉起界面直连一台主机，不在保险库留下痕迹：

```bash
ells temp --host 10.0.0.5 --user root [--port 22] [--label 名称] [--auth 方式] [-y]
```

- 主机只在内存里：不写 `vault.bin`、`audit.log` 与会话记录；跳过主密码解锁与 `~/.ells` 启动杂务，列表里的新增 / 编辑 / 删除 / 导入等写操作键被禁用。缺少参数或凭据时直接报错退出，不交互补问，也不读取保险库。
- `--auth` 认证方式（默认 `agent`，与 0.3.3 相同）：
  - `agent` —— 只走 ssh-agent / Pageant（先 `ssh-add`）。
  - `none` —— 只发一次 `none` 用户认证，适合内层代理直接放行的场景；被拒绝时会列出服务器仍可用的认证方式。
  - `key` —— 用 `--identity <私钥路径>` 指定的私钥；加密私钥的口令从 `ELLS_IDENTITY_PASSPHRASE` 读取。
  - `password` —— 密码从 `ELLS_PASSWORD` 读取（不接受命令行明文口令）。
  - `auto` —— 依次尝试 `none → agent →（给了 --identity 才试）key`，每步失败原因都会写进错误信息。
- 主机密钥照常校验并记入 `~/.ells/known_hosts`。`--host-key record|accept-new|reject`（默认 `record`）：`record` 下 `-y` / `ELLS_YES=1` 只自动接受首次见到的新密钥，密钥变更仍然拒绝；`accept-new` 首次与变更都接受并写入；`reject` 只接受已记录且一致的密钥。`--insecure-host-key` 等同 `accept-new`，**只应用于 `127.0.0.1` 这类调用方自托管的回环端点**，不要用于真实远端主机。
- 能力探测：`ells --version --json` 输出 `version` 与 `features`（含 `temp-auth-none`、`temp-auth-key`、`temp-auth-auto`），`ells temp --help` 始终列出 `--auth`。

环境变量：`ELLS_LOG=1` 把内部日志写到 stderr；`ELLS_ZMODEM_LOG=1` 额外把 sz/rz 拦截诊断写入 `~/.ells/zmodem.log`；`ELLS_YES=1` 等价于 `-y`；`ELLS_MASTER` 给无头子命令喂主密码（管道里也可以把主密码作为 stdin 第一行）；`ELLS_IDENTITY_PASSPHRASE` 给 `ells temp --auth key` / `auto` 提供私钥口令；`ELLS_PASSWORD` 给 `ells temp --auth password` 提供密码；`ELLS_UPDATE_SOURCES` 指定更新源；`ELLS_LANG=zh|en` 覆盖界面语言（默认跟随系统）。

配置文件都在 `~/.ells/`：`vault.bin`（保险库）、`settings.ini`（设置）、`known_hosts`（主机密钥记录）、`audit.log`（操作记录）、`logs/`（会话记录）、`ssh_config.export`（列表页 `x` 的导出件）、`update.cache`（上次更新检查）。

### 快捷键一览

| 界面 | 按键 |
|------|------|
| 主机列表 | `↑↓/j k` 选择 · `Enter` 连接（这台已连着就切回它那一格标签） · `a` 新增（选中那台时预填结构性字段，别名/主机/密码留空） · `e` 编辑 · `d` 删除（二级确认） · `s` 设置 · `i` 导入 `~/.ssh/config` · `x` 导出 ssh_config（永不含密码） · `p` 用表格编辑选中那台的转发规则 · `m` 端口映射总表 · `/` 过滤（标题写 `命中 n/m`，别名里命中的字符点亮） · `f` 收藏置顶 · `Space` 折叠/展开当前分组 · `z` 一键全折叠/全展开 · `o` 循环排序（默认 · 最近使用 · 别名 · 分组） · `t` 端口转发 · `h` 已知主机密钥 · `l` 操作记录 · `v` 会话记录 · `?`/`F1` 帮助 · `q`/`Ctrl-C` 退出；分组段头 `▾ 生产 (3)`，行首 `●` 已连接 / `○` 正在连接，行尾右对齐一列最近使用时间，顶部标签条点一下就切回去 |
| 列表页面板 | `t` 隧道面板：`空格`/`s` 启停选中那台 · `Enter` 进表格改这台的规则 · `m` 端口映射总表（顶部「端口映射」可点） · `x` 全停（`▲` 已就绪 `◐` 连/重连中 `▼` 失败） · `h` 已知主机密钥：`d` 删 `~/.ells/known_hosts` 里的记录（`~/.ssh/known_hosts` 只读，永不改） · `l` 操作记录：`↑↓`/`PgUp`/`PgDn` 翻看 `~/.ells/audit.log` · `v` 会话记录：`↑↓` 选文件、`Enter` 看正文、`d` 删单份、`Esc` 返回；面板都用 `Esc`/`q` 关闭 |
| 转发规则表格 | 列表页 `p` 或隧道面板 `Enter` 打开：`↑↓` 移行 · `←→`/`Tab` 移格（第 1 列「类型」上 `←→` 是 `L`/`D`/`R` 循环） · `Ctrl-N` 加一行 · `Ctrl-D` 删一行 · `Ctrl-C` 清空当前格 · `Enter` 保存 · `Esc` 放弃全部改动；「本地端口」一格留空（或写 `0`）＝系统分配空闲口，撞上别的规则时行尾标 `⚠` 并在表下点名同用的是哪一台；保存后隧道在跑就按新规则自动重启 |
| 端口映射总表 | `m` 打开（列表页、隧道面板都行）：`主机 / 规则 / 实际监听 / 状态` 四列，自动分配的端口在这里才看得见，标「（自动）」；撞口时隧道面板顶部的按钮会先变成 `⚠ 8080 被多台主机共用`。`m`/`Esc`/`q` 关闭 |
| 多标签 | `F2` 新建标签 · `F5` 下一个 · `F6` 上一个 · 鼠标点顶部标签条切换、点末尾 `+` 新建 · `Ctrl-]` 关闭当前标签（只剩一个时退回主机列表；有传输在跑时要按两次） · `Ctrl-G` 保持连接回到主机列表，再按一次回到原来那一页 |
| 会话 | 任意按键直达远端 · `Ctrl-Q` 内嵌/直通切换 · `Ctrl-S` 打开 SFTP 浏览器 · `Ctrl-L` 重绘 · `Ctrl-]` 关闭标签 · `Ctrl-G` 回主机列表（连接不断） · 滚轮=回看历史 · 拖选=松手即复制（mac 写系统剪贴板，其余 OSC 52），选中后 `Cmd+C`/`Ctrl+Shift+C` 可再复制 · `F3` 搜索历史输出（回看时按 `/` 同样可用，`n`/`N` 跳上下条） · `F1` 帮助；底部固定一行远端主机的 CPU/内存/磁盘百分比（采不到的机器自动收起，开关在设置） |
| 文件浏览器 | `Enter` 进入目录/下载 · `u` 上传文件 · `U` 上传整个目录 · `d` 下载 · `e` 本地编辑（保存自动回传） · `m` 新建目录 · `n` 重命名 · `c` 改权限（八进制 `600`/`0644`，只动权限位） · `D` 删除（递归，先确认） · `Ctrl-C` 取消全部在途传输 · `r` 刷新 · `Backspace` 上级 · `Esc` 返回终端 · 顶部标签条同样可点 |
| 主机表单 | `Tab/↑↓` 切换输入项 · `←→` 切换认证方式 · `Ctrl-F` 选私钥 · `Ctrl-J` 选跳板机 · `Ctrl-R` 让「密码/私钥口令」显形（再按遮回去） · `Enter` 在"私钥路径/跳板机"上直接打开选择器 · 保存点【保 存】按钮或回车；带 `＊` 的别名/主机/用户是必填项，提交失败只点缺的那几项的名；密码认证的「密码」可留空，真正连接时再弹框问一次（只用于那次连接，不写进保险库）；光标停在「分组」时行下列出已有分组与各自台数，敲同名即归入、敲新名即新建；「标签」逗号分隔可被 `/` 过滤、「转发」写 ssh 风格的 `-L`/`-D` 规则（一条一空格分隔，本地端口可留成 `-L db:5432` 交给系统分配），不想数空格就取消表单、在列表页按 `p` 用表格逐格填 |
| 确认弹窗 | `←→/Tab` 切换选项 · `Enter` 确认 · `Esc` 取消 |

`?`（列表/浏览器）与 `F1`（会话）随时打开完整键位帮助页。

表里的标签与会话组合键（`F2`/`F5`/`F6`/`Ctrl-]`/`Ctrl-G`/`Ctrl-S`/`Ctrl-Q`/`Ctrl-L`/`F3`）都只是默认值，可在「主机列表 `s` → 设置 → 快捷键设置」里改成自己的：选中一项按 Enter 录制，只接受 F2–F9 或带 Ctrl/Alt 的组合键，撞上已占用的键时两个动作自动互换，改完即时生效并写入 `~/.ells/settings.ini`。

这些组合键在三个平台都按同一个字节归一：mac/Linux 终端会把 `Ctrl-]` 发成与 `Ctrl-5` 相同的控制字符，ells 现在认出它们是同一条快捷键，所以默认键在 Windows、macOS、Linux 上都能触发。面板底部会按当前平台提示该终端自己的占用情况（Windows Terminal 的 `Ctrl+1–8` 与 `F11`；macOS 默认把功能键当媒体键，需按 `fn` 或在系统设置里改；把 Option 设为 Meta 才能用 `Alt` 组合；GNOME/KDE 终端占用 `F10`/`F11`）。因此可绑范围收窄为 F2–F9，`Ctrl+数字`/`Ctrl+空格`/`Ctrl-/` 与同码键一律拒绝并给出中文原因。

## 主题与设置

界面配色也是可以选的：「主机列表 `s` → 设置 → 界面主题」按 Enter 或 `←→` 循环四套——**跟随终端**（ells 一处底色都不画，底与正文色都用终端自己的主题，macOS 终端 / iTerm2 / WezTerm / Windows Terminal 都合适，**三个平台的默认就是它**）、**深色**（画死黑底灰条，拿不准终端配色时的保底）、**高对比**（去掉灰色小字，层级靠粗体与反显）、**浅色底**（给白底终端的深字配色）。改完立刻预览，点【保 存】才写入 `settings.ini` 的 `theme=`，【取消】还原。觉得"灰底/黑块和终端底色不搭"就换「跟随终端」。

设置页另外三行管的是"事后能不能查"、"要不要占掉底下那一行"和"断了要不要自己接"：

- **会话记录（终端输出落盘）**：Enter 开关，写 `settings.ini` 的 `session_log=`（默认开）。关掉只影响之后的新连接，已落盘的文件照旧能在 `v` 面板里看、照旧 30 天后被清掉。
- **主机指标（CPU/内存/磁盘）**：Enter 开关，写 `metrics=`（默认开）。关掉或这台机器采不到，会话页底部那一行就整个还给终端——视口高度、PTY 的 `SIGWINCH` 和鼠标命中用的是同一个行数，不会出现"画面被裁掉一行"。开着则给已经连上的标签当场补上，不必重连。
- **自动重连（会话断开后）**：Enter 在 `关 → 1 → 2 → 3 → 5 → 无限` 之间循环，`←→` 微调，写 `reconnect_attempts=`（`0` = 关掉自动重连、回到断开后弹窗问人；`9999` 显示为"无限"）。退避曲线的细项直接在 `settings.ini` 里写：`reconnect_initial_ms`（首次等待，默认 1000）、`reconnect_max_ms`（封顶，默认 60000）、`reconnect_stable_secs`（连着撑过这么久才算"稳了"，下次掉线从第 1 次重头计，默认 30）、`reconnect_jitter`（抖动比例 0–0.5，默认 0.2，只会把等待往后推、不会提前，避免一群连接同一秒一起重试）。排队期间状态行写着"N 秒后自动重连（第 n/m 次）· 按 Ctrl-] 停止"，随时可以按掉。两种情况绝不自动重试：你自己退出/关闭的会话，以及主机密钥被拒——后者是安全事件，必须停下来问人。

## 实现原理

```
crates/
  ells-core        SSH（russh）客户端、保险库加密、主机模型、keepalive、主机密钥
                   TOFU、端口转发与隧道管理、ssh_config 双向读写、审计日志、
                   会话落盘、原子写、自动重连退避、模糊过滤
  ells-term        vt100 终端模拟器封装（屏幕、回看缓冲、DSR/DA 应答）
  ells-transfer    SFTP 上传/下载引擎（节流进度回调、chmod 八进制解析）
  ells-lang        中英文案目录：源码里的中文原句就是键，显示前一刻才查表
  ells             TUI 应用本体 + 无头 CLI（ratatui + crossterm）：界面、ZMODEM
                   拦截、设置、键位处理
install.sh / install.ps1      一行安装：查最新版、SHA256 校验、配 PATH、注册 s
uninstall.sh / uninstall.ps1  卸载：默认保留 ~/.ells，--purge / ELLS_PURGE=1 才删
diagnose.sh        安装环境一键诊断（shell / curl / 架构 / 代理）
scripts/smoke.*    本地一键冒烟：构建 debug 产物、写入示例 hosts.dev.toml 并启动界面
tools/             仓库自检脚本（如 bash 3.2 展开相邻多字节字符 lint）
tests/fake_sshd.py 无头 SSH+SFTP+ZMODEM 测试服务器
.github/workflows/  ci.yml（三平台 build + test + 安装冒烟）、release.yml（tag 触发，
                   四目标产物 + SHA256SUMS.txt，Release 说明从 CHANGELOG 截取）
```

一份保险库，两个入口：TUI 负责交互，无头 CLI 负责脚本——它们读写的都是 `~/.ells/` 下的同一套文件（`vault.bin`、`settings.ini`、`known_hosts`、`audit.log`）。安装脚本复用同一套更新源约定，所以装、更、查版本走的是同一条链路。

## 当前状态

ells 目前是 **0.3.2**。日常使用足够稳定，但 0.x 阶段内部实现仍可能调整——保险库的 `ELLSVAULT` v1 文件格式保持兼容。

- 主机管理、保险库、SFTP、ZMODEM 拦截、端口转发、多标签、自动重连、审计与落盘、无头 CLI 已就绪。
- 界面中英双语：默认跟随系统，也可以在设置里固定为中文或英文。
- Windows / macOS / Linux 预编译包由 CI 在推送 tag 时构建，应用内可自更新（流式 SHA256 校验，失败绝不替换）。
- `-R` 远端端口转发尚未支持，见下方路线图。

## 路线图

- `-R` 远端端口转发（现在存得进来、表格改得了、`ssh_config` 导出也带上，但 ells 起不来它，隧道会明确报「这类远程转发暂不支持」而不是静默失效）。
- SFTP 浏览器多选与批量传输队列。

已落地的能力（无头 CLI、本地端口转发与隧道管理、规则表格与端口映射、端口自动分配、分组标签收藏与模糊过滤、审计日志与会话落盘、已知主机密钥面板、远端 `chmod`、断线自动重连退避、主机密钥 TOFU、ssh-agent / Pageant、三平台预编译包、多会话标签页）逐版细项见 [CHANGELOG.md](CHANGELOG.md)。

## 发版流程

推送版本 tag 即可发版：[`.github/workflows/release.yml`](.github/workflows/release.yml) 会在三个平台上交叉构建（Linux x86_64、Windows x86_64、macOS 通用二进制），生成 `SHA256SUMS.txt`，并从 `CHANGELOG.md` 截取对应小节作为 Release 说明。

1. 修改 `Cargo.toml` 里 workspace 的 `version`，把 `CHANGELOG.md` 的「未发布」小节改名为 `[x.y.z] - 日期`，提交；
2. 打 tag 并推送：`git tag v0.3.3 && git push origin v0.3.3`。

## 参与贡献与安全

- 提交前请跑 `cargo test`；CI 会在三个平台各跑一遍构建、单元测试与安装冒烟。
- Bug / 功能建议请用仓库自带的 [issue 模板](.github/ISSUE_TEMPLATE)，并先升级到最新版，抹掉日志里的主机地址、路径与用户名。
- **发现安全漏洞请走私密渠道**，不要开公开 issue：见 [SECURITY.md](SECURITY.md)。

## 许可证

ells 以 [MIT 许可证](LICENSE) 开源。

---

如果这个项目对你有用，一颗 Star 能让更多人看到它。⭐