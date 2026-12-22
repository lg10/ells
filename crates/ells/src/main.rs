mod app;
mod cli;
mod containers;
mod dialog;
mod editor;
mod events;
mod highlight;
mod keybinds;
mod session;
mod settings;
mod term;
mod theme;
mod ui;
mod update;
mod vi_edit;
mod zmodem;

use ells_lang::{t, tf, tr};
use anyhow::Result;
use clap::{CommandFactory, FromArgMatches, Parser};

use crate::term::restore_terminal;

#[derive(Parser, Debug)]
#[command(
    name = "ells",
    version,
    about = "ells — 跨平台终端 SSH 客户端（内嵌终端 / rz-sz 自动转 SFTP / 主密码保险库）",
    before_help = "用法示例：\n  ells            打开主机列表\n  ells <别名>      直连指定主机（安装后的短命令 `s <别名>` 同义）\n  ells temp --host 10.0.0.5 --user root --auth auto   临时直连（界面，不落盘；--auth 默认 agent）\n  ells list        无界面列出主机（--format json 给脚本用）\n  ells exec web -- uname -a   跑一条命令就退出\n  ells sftp get web /var/log/app.log ./\n  ells tunnel web  只起这台配好的端口转发\n  ells export      导出 ~/.ssh/config 片段（永不含密码）\n  ells --help      查看完整帮助",
    after_help = "快捷键（列表页）：↑↓ 选择 · Enter 连接 · a 新增 · e 编辑 · d 删除 · i 导入 ~/.ssh/config · x 导出 ssh_config · p 转发规则表格 · m 端口映射 · / 过滤 · f 收藏 · Space 折叠当前分组 · z 全折叠 · o 循环排序 · t 隧道 · h 密钥 · l 操作记录 · v 会话记录 · s 设置 · ? 帮助 · q 退出\n  隧道面板（t）里：空格/s 启停 · Enter 用表格改这台机器的规则 · m 端口映射总表 · x 全部停止\n\n端口转发：本地端口留空（或写 0）＝交给系统分配，两台主机想要同一个口就不会互挤；\n  表单里可以只写目标（`-L db:5432`），实际绑上的端口在「端口映射」里看，启动失败会点名是谁占着。\n\n主机指标：会话页底部固定一行 CPU / 内存 / 磁盘百分比（磁盘取用得最满的那个挂载点，比例照抄 df 的 Capacity 列；三格里只有标签、条和百分比，1/5/15 分钟负载与挂载点已用/总量都排在整行末尾，摆得下才写）。优先在那条已认证连接已有的 SFTP 会话上读 /proc、用 statvfs 问本地盘，服务器不配合才回落一条一次性 exec 只读探针（只填空着的那几格）。连上立刻跑第一轮，内存 / 磁盘 / 负载当场就有数；CPU 是两次快照做差，那一格约两秒后填上。节奏是分开的：/proc 那三样 5 秒一轮，磁盘那一格 5 秒也跟着换数、但每轮只对「当前最满那块」问一次 statvfs（挂载点表缓存在这条连接上），每 60 秒才重做一次普查 —— 重读挂载点、逐块问一遍、重新决定哪块最满；服务器没有 statvfs 扩展时跟单轮什么都不问，只在 60 秒的普查点补一条 df，绝不让 df 退化成每 5 秒一次；没在看的标签降到 60 秒一轮，切回去当场重采。不另开连接、不碰你正在敲的 PTY；采不到画 —，连续三轮什么都拿不到就停止轮询、把这一行还给终端；通道级失败（超时、开不了通道）只把节奏退到 5 → 10 → 30 → 60 秒，拿到数就回到 5 秒。开关：设置 → 主机指标（settings.ini 的 metrics=）。\n\n子命令：list · exec · sftp · tunnel · export · completions（无界面，脚本 / CI 用）· temp（界面；临时直连）\n  注意：子命令名优先于别名位置参数，所以名为 list/exec/sftp/tunnel/export/completions/temp 的主机别名不能被 `ells <别名>` 直连，请改名或进列表连接。\n\n能力探测：ells --version --json 输出机读 JSON（version 与 features 列表，适合调用方判断是否支持 temp-auth-none 等能力）。\n\n临时连接（ells temp）：只在内存里放这一台主机，不进保险库、不写操作记录与会话记录；认证方式 --auth agent|none|key|password|auto（默认 agent）：none 只发一次 none 认证，key 需 --identity <私钥> 且口令从 ELLS_IDENTITY_PASSPHRASE 读，password 口令从 ELLS_PASSWORD 读（命令行不收明文口令），auto 依次试 none → agent →（给了 --identity 才试）key 并把每步失败原因写进错误信息；缺参数或缺环境变量直接报错退出，不交互补问、不解锁保险库。主机密钥照常校验并记录到 ~/.ells/known_hosts，-y / ELLS_YES=1 自动接受首次见到的新密钥；--host-key record|accept-new|reject（默认 record，即只放行首次、变更仍拒绝），--insecure-host-key 等同 accept-new，只应用于 127.0.0.1 这类调用方自托管的回环端点（接受并覆盖已变更的主机密钥），不要用于真实远端主机。\n\n配置文件：\n  ~/.ells/vault.bin     加密后的主机与凭据（argon2id + XChaCha20-Poly1305）\n  ~/.ells/settings.ini  全局设置（含列表排序 list_sort=、主机指标 metrics=）\n  ~/.ells/known_hosts   主机密钥记录（首次连接时确认，之后校验）\n  ~/.ells/audit.log     操作记录（连接、传输、密钥变更；绝不含密码）\n  ~/.ells/logs/         会话记录（终端原始输出，单份 8 MiB、留 30 天）\n  ~/.ells/update.cache  上次更新检查（只有版本号和时刻）\n\n环境变量：\n  ELLS_LOG=1            把内部日志写到 stderr（排障用）\n  ELLS_YES=1            首次见到的主机密钥自动接受并记录（密钥变更仍会拒绝）\n  ELLS_MASTER=…         无头子命令用的主密码（管道里跑时也可用 stdin 第一行）\n  ELLS_IDENTITY_PASSPHRASE=…  --auth key / auto 的私钥口令（不放进 argv）\n  ELLS_PASSWORD=…       --auth password 的密码（不放进 argv）\n  ELLS_ZMODEM_LOG=1     额外把 sz/rz 拦截诊断写入 ~/.ells/zmodem.log\n  ELLS_UPDATE_SOURCES=… 自更新源列表（逗号/分号分隔）：github 或镜像前缀（如 https://gh-proxy.com）。\n                        空则用内置的官方 + 多个加速镜像；每次并行测速、失败自动换源。\n                        旧的 ELLS_API_URL / ELLS_DOWNLOAD_URL / ELLS_RELEASE_URL 已废弃且不再生效。"
)]
struct Cli {
    /// 要直连的主机别名（省略则打开主机列表）
    #[arg(value_name = "别名")]
    alias: Option<String>,

    /// 无头子命令：不进界面也能用 ells（详见 `ells list --help`）
    #[command(subcommand)]
    cmd: Option<cli::Command>,

    /// 跳过主密码解锁，改从明文文件 ~/.ells/hosts.dev.toml 读取主机（仅开发调试用）
    #[arg(long)]
    dev: bool,

    /// 首次连接新主机时自动接受并记录主机密钥；密钥变更时仍然拒绝
    ///
    /// 不用 clap 的 `env`：它只认 true/false，而我们对外文档写的是 `ELLS_YES=1`，
    /// 脚本里 `export ELLS_YES=1` 会直接被 clap 判成用法错误。
    #[arg(short = 'y', long)]
    yes: bool,

    /// 只检查有没有新版本：打印结果就退出，不下载、不启动界面（脚本 / 排障用）
    #[arg(long)]
    check_update: bool,
}

/// 帮助文本是派生宏里写死的中文字面量，这里在运行期整棵树过一遍 tr()。
/// 只翻译"已经有的文本"：目录里没有的句子原样留着（中文），不会出现空帮助。
fn parse_cli() -> Cli {
    let command = localize_command(Cli::command());
    let matches = command.get_matches();
    Cli::from_arg_matches(&matches).unwrap_or_else(|err| err.exit())
}

fn localize_command(mut cmd: clap::Command) -> clap::Command {
    if let Some(text) = cmd.get_about() {
        let text = text.to_string();
        cmd = cmd.about(tr(&text).into_owned());
    }
    if let Some(text) = cmd.get_long_about() {
        let text = text.to_string();
        cmd = cmd.long_about(tr(&text).into_owned());
    }
    if let Some(text) = cmd.get_before_help() {
        let text = text.to_string();
        cmd = cmd.before_help(tr(&text).into_owned());
    }
    if let Some(text) = cmd.get_after_help() {
        let text = text.to_string();
        cmd = cmd.after_help(tr(&text).into_owned());
    }
    cmd.mut_args(localize_arg).mut_subcommands(localize_command)
}

fn localize_arg(mut arg: clap::Arg) -> clap::Arg {
    if let Some(text) = arg.get_help() {
        let text = text.to_string();
        arg = arg.help(tr(&text).into_owned());
    }
    if let Some(text) = arg.get_long_help() {
        let text = text.to_string();
        arg = arg.long_help(tr(&text).into_owned());
    }
    if let Some(names) = arg.get_value_names() {
        if let [name] = names {
            let text = name.to_string();
            // clap 的 value_name 只收 &'static str；启动时漏这一小块可以接受
            let text: &'static str = Box::leak(tr(&text).into_owned().into_boxed_str());
            arg = arg.value_name(text);
        }
    }
    arg
}

fn main() -> Result<()> {
    if version_json_requested(std::env::args_os().skip(1)) {
        println!("{}", version_probe_json(update::current_version()));
        return Ok(());
    }
    // 语言要先定下来：clap 的帮助文本、panic 钩子和所有 t() 都看它
    ells_lang::init();
    // 设置里钉死的语言优先于系统探测（默认 auto 时什么都不改）
    settings::apply_saved_language();
    install_panic_hook();
    if std::env::var("ELLS_LOG").is_ok() {
        tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
            .with_writer(std::io::stderr)
            .try_init()
            .ok();
    }
    let Cli {
        alias,
        cmd,
        dev,
        yes,
        check_update,
    } = parse_cli();
    // 帮助里承诺的是 `ELLS_YES=1`，所以 1/true/yes/on 都算数（clap 的 env 只认真写字面量）
    let yes = yes || env_yes();
    if check_update {
        return check_update_only();
    }

    // `ells temp` 不是无头命令：它打开界面直连，只把主机放在内存里
    let (cmd, temp_host, yes, temp_host_key) = match take_temp_launch(cmd, yes) {
        Ok(launch) => launch,
        Err(msg) => {
            use std::io::Write;
            eprintln!("{}", tf!("ells：{}", msg));
            std::io::stderr().flush().ok();
            std::process::exit(cli::EX_USAGE);
        }
    };
    if temp_host.is_some() {
        ells_core::audit::set_quiet(true);
    }

    // 无头子命令：不进界面、不装对话框服务，退出码就是对外契约
    if let Some(cmd) = cmd {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?;
        let code = rt.block_on(cli::dispatch(cmd, dev, yes))?;
        // exit 之前必须冲刷：输出被重定向到文件时 stdout 是全缓冲的
        use std::io::Write;
        std::io::stdout().flush().ok();
        std::process::exit(code);
    }

    // 下面两步只在界面启动路径上做：无头子命令跑得动不代表界面版没坏，
    // 反过来也不该让 `ells list` 去动盘上的二进制。
    match update::recover_at_startup() {
        update::Startup::Ready => {}
        update::Startup::RolledBack { tag } => {
            // 上次换上这一版之后一帧都没画出来、这次已经退回上一版：
            // 直接拉起退回后的那份，用户不用重敲命令（unix 走 exec，永不返回）
            eprintln!(
                "{}", tf!("\x1b[31mells {tag} 起不来，已自动退回上一版，正在用退回后的版本打开。\x1b[0m"
            ));
            update::restart().map_err(anyhow::Error::msg)?;
            return Ok(());
        }
    }
    // 同目录里另一个启动名（`s`）可能停在旧版本、或者在替换中变成了断链。
    // 自愈要整份哈希两个几十 MB 的镜像（真不一致时还要再拷一遍），挪到后台跑：
    // 它修的是"下次敲另一个名字"，不是这次启动能不能用。
    if let Err(err) = std::thread::Builder::new()
        .name("ells-heal".into())
        .spawn(update::heal_launchers)
    {
        tracing::warn!(%err, "启动名自愈线程起不来，本次跳过");
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let (tx, rx) = std::sync::mpsc::channel();
    dialog::install(tx);

    let app_thread = std::thread::Builder::new()
        .name("ells-app".into())
        .spawn(move || {
            let _service = dialog::ShutdownGuard;
            let result = rt.block_on(app::run(
                alias,
                dev,
                yes,
                temp_host,
                temp_host_key,
            ));
            // 故意不回收 runtime：未完成的对话框任务会让 drop 永久等待，进程退出时内核自会回收
            std::mem::forget(rt);
            result
        })?;

    // 主线程只服务系统文件对话框：macOS 的 AppKit 面板不允许在其他线程上创建
    dialog::run_service(rx);

    let restart = match app_thread.join() {
        Ok(result) => result,
        Err(_) => Err(anyhow::anyhow!(
            "{}", tf!("ells 主循环异常退出，屏幕已恢复；详情见上方错误信息"
        ))),
    };
    let restart = match restart {
        Ok(restart) => restart,
        Err(err) => {
            // 刚换上、还没画出过一帧的版本把程序打死了：当场退回上一版再拉起来，
            // 不能让用户此后每次启动都只看到一行 Error
            if let Some(tag) = update::roll_back_after_failed_start() {
                eprintln!("{}", tf!("\x1b[31mells {tag} 启动失败，已自动退回上一版。\x1b[0m"));
                update::restart().map_err(anyhow::Error::msg)?;
            }
            return Err(err);
        }
    };
    if restart {
        // 必须在主线程执行：unix 的 exec 原地替换进程映像，pid/进程组/控制终端
        // 全部保留，新版本才能直接接管屏幕；Windows 用 CREATE_NEW_CONSOLE 拉起新版本
        // （它必须自己带一块控制台，否则和外层 shell 抢同一块屏幕）后正常退出
        update::restart().map_err(anyhow::Error::msg)?;
    }
    Ok(())
}

/// `ELLS_YES`：文档和 CI 里习惯写 `=1`，所以 1/true/yes/on 都算放行首次密钥。
fn env_yes() -> bool {
    matches!(
        std::env::var("ELLS_YES")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "1" | "true" | "yes" | "y" | "on"
    )
}

/// `ells temp` 由界面接管：换成要直连的临时主机，并合并它自己的 `-y`。
fn take_temp_launch(
    cmd: Option<cli::Command>,
    yes: bool,
) -> std::result::Result<
    (
        Option<cli::Command>,
        Option<ells_core::Host>,
        bool,
        ells_core::HostKeyMode,
    ),
    String,
> {
    match cmd {
        Some(cli::Command::Temp(args)) => {
            let yes = yes || args.yes;
            let launch = args.prepare()?;
            Ok((None, Some(launch.host), yes, launch.host_key))
        }
        other => Ok((other, None, yes, ells_core::HostKeyMode::Record)),
    }
}

/// 机读能力探测：`ells --version --json` 只认这一对参数，避免与 clap 的普通 `--version` 混淆。
fn version_json_requested<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    let args: Vec<String> = args
        .into_iter()
        .filter_map(|arg| arg.as_ref().to_str().map(str::to_string))
        .collect();
    args.len() == 2
        && args.iter().any(|arg| arg == "--version" || arg == "-V")
        && args.iter().any(|arg| arg == "--json")
}

fn version_probe_json(version: &str) -> String {
    format!(
        r#"{{"version":"{version}","features":["temp","temp-auth-none","temp-auth-key","temp-auth-auto"]}}"#
    )
}

/// `ells --check-update`：只查版本就退出。界面里能不能提示更新，取决于这条网络路径
/// 走不走得通，而在无头环境里唯一可验证的入口就是它。
fn check_update_only() -> Result<()> {
    if let Some(note) = update::deprecated_env_notice() {
        eprintln!("[ells] {note}");
    }
    match update::check() {
        Ok(Some(tag)) => println!("{}", tf!("发现新版本 {tag}（当前 v{}），运行 ells 后点顶部徽标即可更新", update::current_version())),
        Ok(None) => println!("{}", tf!("已是最新版本 v{}", update::current_version())),
        Err(msg) => anyhow::bail!("{}", tf!("检查更新失败：{msg}")),
    }
    Ok(())
}

/// panic 默认不做任何终端收尾：raw mode / 备用屏 / 鼠标捕获会留在 shell 里
/// （表现为看不见输入、残留 TUI 画面），且错误信息被打成乱码。
/// 这里先把终端还原，再给一句可读的中文结论。
fn install_panic_hook() {
    let verbose = std::env::var("ELLS_LOG").is_ok();
    std::panic::set_hook(Box::new(move |info| {
        restore_terminal();
        let detail = panic_detail(info);
        eprintln!("{}", tf!("\x1b[31mells 遇到未预期的错误：{detail}\x1b[0m"));
        eprintln!("{}", tf!("终端已恢复。若认为这是 ells 的问题，请到 https://github.com/lg10/ells/issues 附上以上信息。"));
        if verbose {
            tracing::error!(%detail, "panic");
        }
    }));
}

fn panic_detail(info: &std::panic::PanicHookInfo<'_>) -> String {
    let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = info.payload().downcast_ref::<String>() {
        s.clone()
    } else {
        t("未知错误").to_string()
    };
    match info.location() {
        Some(loc) => tf!("{payload}（{}:{}）", loc.file(), loc.line()),
        None => payload,
    }
}

#[cfg(test)]
mod cli_help {
    use super::*;
    use ells_lang::{Lang, tr, with_lang};

    fn collect(cmd: &clap::Command, out: &mut Vec<String>) {
        if let Some(text) = cmd.get_about() {
            out.push(text.to_string());
        }
        if let Some(text) = cmd.get_long_about() {
            out.push(text.to_string());
        }
        if let Some(text) = cmd.get_before_help() {
            out.push(text.to_string());
        }
        if let Some(text) = cmd.get_after_help() {
            out.push(text.to_string());
        }
        for arg in cmd.get_arguments() {
            if let Some(text) = arg.get_help() {
                out.push(text.to_string());
            }
            if let Some(text) = arg.get_long_help() {
                out.push(text.to_string());
            }
            if let Some(names) = arg.get_value_names() {
                out.extend(names.iter().map(|n| n.to_string()));
            }
        }
        for sc in cmd.get_subcommands() {
            collect(sc, out);
        }
    }

    /// 英文模式下帮助里不该再留中文；失败时把漏掉的原句打出来补目录。
    #[test]
    fn help_is_fully_translated() {
        let mut texts = Vec::new();
        collect(&Cli::command(), &mut texts);
        let untranslated: Vec<&String> = with_lang(Lang::En, || {
            texts
                .iter()
                .filter(|text| text.chars().any(|c| !c.is_ascii()))
                .filter(|text| tr(text) == text.as_str())
                .collect()
        });
        for text in &untranslated {
            println!("未翻译：{text:?}");
        }
        assert!(untranslated.is_empty(), "{} 条帮助文本缺英文", untranslated.len());
    }
}

#[cfg(test)]
mod temp_cli_tests {
    use super::*;
    use clap::Parser;
    use ells_core::{Auth, HostKeyMode};

    #[test]
    fn temp_flags_parse_and_feed_the_gui_launch() {
        let cli = Cli::try_parse_from([
            "ells",
            "temp",
            "--host",
            "10.0.0.5",
            "--user",
            "root",
            "--port",
            "2222",
            "--label",
            "prod",
            "-y",
        ])
        .unwrap();
        let (cmd, host, yes, host_key) = take_temp_launch(cli.cmd, false).unwrap();
        assert!(cmd.is_none());
        assert!(yes);
        let host = host.unwrap();
        assert_eq!(host.alias, "prod");
        assert_eq!(host.hostname, "10.0.0.5");
        assert_eq!(host.user, "root");
        assert_eq!(host.port, 2222);
        assert!(matches!(host.auth, Auth::Agent));
        assert_eq!(host_key, HostKeyMode::Record);
    }

    #[test]
    fn temp_defaults_are_port_22_and_user_at_host_label() {
        let cli = Cli::try_parse_from(["ells", "temp", "--host", "10.0.0.9"]).unwrap();
        let Some(cli::Command::Temp(args)) = cli.cmd else {
            panic!("应当解析为 temp 子命令");
        };
        assert_eq!(args.port, 22);
        assert!(!args.yes);
        assert!(args.label.is_none());
        assert!(args.user.is_none());
        assert_eq!(args.auth, cli::TempAuthMode::Agent);
        assert!(args.identity.is_none());
        assert_eq!(args.host_key, cli::TempHostKeyMode::Record);
        assert!(!args.insecure_host_key);
    }

    #[test]
    fn temp_host_is_required_and_port_must_be_valid() {
        assert!(Cli::try_parse_from(["ells", "temp", "--user", "root"]).is_err());
        assert!(Cli::try_parse_from(["ells", "temp", "--host", "h", "--port", "0"]).is_err());
        assert!(Cli::try_parse_from(["ells", "temp", "--host", "h", "--port", "70000"]).is_err());
    }

    #[test]
    fn temp_auth_none_needs_no_agent_or_secrets() {
        let cli = Cli::try_parse_from([
            "ells",
            "temp",
            "--host",
            "127.0.0.1",
            "--port",
            "4000",
            "--user",
            "anyone",
            "--auth",
            "none",
            "-y",
        ])
        .unwrap();
        let (_, host, yes, host_key) = take_temp_launch(cli.cmd, false).unwrap();
        assert!(yes);
        assert!(matches!(host.unwrap().auth, Auth::None));
        assert_eq!(host_key, HostKeyMode::Record);
    }

    #[test]
    fn temp_key_without_identity_is_a_usage_error() {
        let cli = Cli::try_parse_from([
            "ells", "temp", "--host", "10.0.0.5", "--auth", "key", "-y",
        ])
        .unwrap();
        let err = take_temp_launch(cli.cmd, false).unwrap_err();
        assert!(err.contains("--identity"), "{err}");
    }

    #[test]
    fn temp_host_key_modes_parse_and_insecure_is_accept_new() {
        let cli = Cli::try_parse_from([
            "ells",
            "temp",
            "--host",
            "127.0.0.1",
            "--auth",
            "none",
            "--host-key",
            "accept-new",
        ])
        .unwrap();
        let (_, _, _, mode) = take_temp_launch(cli.cmd, false).unwrap();
        assert_eq!(mode, HostKeyMode::AcceptNew);

        let cli = Cli::try_parse_from([
            "ells",
            "temp",
            "--host",
            "127.0.0.1",
            "--auth",
            "none",
            "--host-key",
            "reject",
        ])
        .unwrap();
        let (_, _, _, mode) = take_temp_launch(cli.cmd, false).unwrap();
        assert_eq!(mode, HostKeyMode::Reject);

        let cli = Cli::try_parse_from([
            "ells",
            "temp",
            "--host",
            "127.0.0.1",
            "--auth",
            "none",
            "--insecure-host-key",
        ])
        .unwrap();
        let (_, _, _, mode) = take_temp_launch(cli.cmd, false).unwrap();
        assert_eq!(mode, HostKeyMode::AcceptNew);

        assert!(
            Cli::try_parse_from([
                "ells",
                "temp",
                "--host",
                "127.0.0.1",
                "--host-key",
                "reject",
                "--insecure-host-key",
            ])
            .is_err()
        );
    }

    #[test]
    fn version_json_probe_only_fires_for_the_exact_pair() {
        assert!(version_json_requested(["--version", "--json"]));
        assert!(version_json_requested(["--json", "--version"]));
        assert!(version_json_requested(["-V", "--json"]));
        assert!(!version_json_requested(["--version"]));
        assert!(!version_json_requested(["--version", "--json", "extra"]));
        assert_eq!(
            version_probe_json("0.3.4"),
            r#"{"version":"0.3.4","features":["temp","temp-auth-none","temp-auth-key","temp-auth-auto"]}"#
        );
    }

    #[test]
    fn temp_help_stably_contains_the_auth_token() {
        let cmd = localize_command(Cli::command());
        let temp = cmd.find_subcommand("temp").expect("temp 子命令");
        let help = temp.clone().render_long_help().to_string();
        assert!(help.contains("--auth"), "{help}");
        assert!(help.contains("--host-key"), "{help}");
    }

    #[test]
    fn non_temp_commands_keep_the_headless_path_and_top_level_yes() {
        let cli = Cli::try_parse_from(["ells", "-y", "list"]).unwrap();
        let (cmd, host, yes, host_key) = take_temp_launch(cli.cmd, true).unwrap();
        assert!(matches!(cmd, Some(cli::Command::List { .. })));
        assert!(host.is_none());
        assert!(yes);
        assert_eq!(host_key, HostKeyMode::Record);
    }
}
