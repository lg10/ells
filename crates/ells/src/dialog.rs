//! 系统文件对话框的主线程代理服务。
//!
//! macOS 的 AppKit（NSOpenPanel/NSSavePanel）只允许在进程主线程上创建对话框，
//! 而 ells 的事件循环跑在 tokio worker 线程上，直接调用 rfd 会 panic
//! "Fallback Sync Dialog Must Be Spawned On Main Thread"。
//! 因此 `main` 把主线程留作本模块的服务循环，工作线程通过 channel 投递请求。

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::OnceLock;

/// 一次对话框请求；`respond` 用于回传选中的路径（None = 用户取消）。
pub enum Job {
    Pick {
        title: String,
        directory: PathBuf,
        filters: Vec<(String, Vec<String>)>,
        respond: Sender<Option<String>>,
    },
    Save {
        title: String,
        directory: PathBuf,
        file_name: String,
        respond: Sender<Option<String>>,
    },
    PickDir {
        title: String,
        directory: PathBuf,
        respond: Sender<Option<String>>,
    },
    Shutdown,
}

static JOBS: OnceLock<Sender<Job>> = OnceLock::new();

/// 由 `main` 在启动服务循环前调用，登记投递端。
pub fn install(tx: Sender<Job>) {
    let _ = JOBS.set(tx);
}

fn ask(job: Job, respond: Receiver<Option<String>>) -> Option<String> {
    JOBS.get()?.send(job).ok()?;
    respond.recv().ok().flatten()
}

fn to_string(p: PathBuf) -> Option<String> {
    p.to_str().map(|s| s.to_string())
}

/// 选择单个文件。`filters` 为空时不加类型过滤；None = 用户取消。
pub fn pick_file(title: &str, directory: PathBuf, filters: Vec<(String, Vec<String>)>) -> Option<String> {
    let (respond, rx) = channel();
    ask(
        Job::Pick { title: title.to_string(), directory, filters, respond },
        rx,
    )
}

/// 选择保存路径（可预填文件名）；None = 用户取消。
pub fn save_file(title: &str, directory: PathBuf, file_name: &str) -> Option<String> {
    let (respond, rx) = channel();
    ask(
        Job::Save { title: title.to_string(), directory, file_name: file_name.to_string(), respond },
        rx,
    )
}

/// 选择目录（递归上传的源、目录下载的落点）；None = 用户取消。
pub fn pick_directory(title: &str, directory: PathBuf) -> Option<String> {
    let (respond, rx) = channel();
    ask(
        Job::PickDir { title: title.to_string(), directory, respond },
        rx,
    )
}

/// 通知服务循环退出（`main` 的关闭守卫会调用）。
pub fn shutdown() {
    if let Some(tx) = JOBS.get() {
        let _ = tx.send(Job::Shutdown);
    }
}

/// 主线程前台守卫 + 事件泵（仅 macOS 有意义）。
#[cfg(target_os = "macos")]
mod foreground {
    use objc2::MainThreadMarker;
    use objc2::rc::Retained;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSEventMask};
    use objc2_foundation::{NSDate, NSDefaultRunLoopMode};
    use std::sync::OnceLock;
    use std::sync::mpsc::{Receiver, TryRecvError};
    use std::time::{Duration, Instant};

    use super::Job;

    /// macOS 上从终端启动的纯命令行进程：NSApp 处于 Prohibited 且从未 finishLaunching。
    /// rfd 在这个状态直接 runModal，会把系统共享的 openAndSavePanelService 一起锁死
    /// ——不只 ells，连访达都卡住，直到 ells 退出才恢复。
    /// 首次弹框时以 Accessory 正式拉起：不进 Dock、不占菜单栏，但能正常激活并弹面板。
    /// 之后一直留在 Accessory，不再每次弹框都切回 Prohibited：策略切换是异步的，
    /// 下一次面板可能在旧策略还没生效时开出来，又走回锁死面板服务的老路。
    pub struct Foreground {
        app: Option<Retained<NSApplication>>,
    }

    /// AppKit 是否已经正式拉起（第一次弹框之后）。
    static LAUNCHED: OnceLock<()> = OnceLock::new();

    /// 从 NSApplication 的事件队列里取事件交给 `sendEvent:` 派发，最多跑 `budget`。
    ///
    /// 只转 `NSRunLoop` 不够：AppKit 的事件必须经 `nextEventMatchingMask:…` +
    /// `sendEvent:` 才算真正处理。否则弹过一次面板、进程以 Accessory 在系统里
    /// 注册成 GUI 应用后，事件队列没人清、系统等不到应答，就会把 ells 标成"未响应"。
    fn pump(app: &NSApplication, budget: Duration) {
        let deadline = Instant::now() + budget;
        loop {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let step = (deadline - now).min(Duration::from_millis(10));
            let until = NSDate::dateWithTimeIntervalSinceNow(step.as_secs_f64());
            let event = app.nextEventMatchingMask_untilDate_inMode_dequeue(
                NSEventMask::Any,
                Some(&*until),
                unsafe { NSDefaultRunLoopMode },
                true,
            );
            if let Some(event) = event {
                app.sendEvent(&event);
            }
        }
    }

    impl Foreground {
        pub fn acquire() -> Self {
            let Some(mtm) = MainThreadMarker::new() else {
                return Self { app: None };
            };
            let app = NSApplication::sharedApplication(mtm);
            if LAUNCHED.set(()).is_ok() {
                app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
                app.finishLaunching();
                // 先把 finishLaunching 期间积下的事件派发掉，再请求激活
                pump(&app, Duration::from_millis(30));
            }
            // 激活是异步的，而且首次启动时那一下请求可能落在正式拉起之前被丢掉：
            // 不等它生效就直接 runModal，第一次的面板会是一张灰的、点不动的窗口
            // （关掉重开才正常）。这里边泵事件边重试激活，直到 isActive 或超时。
            let deadline = Instant::now() + Duration::from_millis(1200);
            loop {
                #[allow(deprecated)]
                app.activateIgnoringOtherApps(true);
                pump(&app, Duration::from_millis(40));
                if app.isActive() || Instant::now() >= deadline {
                    break;
                }
            }
            Self { app: Some(app) }
        }
    }

    impl Drop for Foreground {
        fn drop(&mut self) {
            if let Some(app) = &self.app {
                app.deactivate();
            }
        }
    }

    fn launched_app() -> Option<Retained<NSApplication>> {
        if LAUNCHED.get().is_none() {
            return None;
        }
        let mtm = MainThreadMarker::new()?;
        Some(NSApplication::sharedApplication(mtm))
    }

    /// 取下一个对话框任务。面板弹过一次后 AppKit 已经正式拉起：空闲时不能停在
    /// `recv()` 上，也不能只转 NSRunLoop —— 要像 NSApplication 那样持续泵事件并
    /// 派发。既处理面板关闭后的 XPC 收尾（否则共享的 openAndSavePanelService 被
    /// 拖住、访达跟着转圈），也回应系统发来的激活/AppleEvent，避免被误报"未响应"。
    pub fn next_job(rx: &Receiver<Job>) -> Option<Job> {
        // 还没弹过面板：AppKit 尚未启动，没有事件要泵，直接阻塞等。
        let Some(app) = launched_app() else {
            return rx.recv().ok();
        };
        loop {
            match rx.try_recv() {
                Ok(job) => return Some(job),
                Err(TryRecvError::Disconnected) => return None,
                Err(TryRecvError::Empty) => pump(&app, Duration::from_millis(20)),
            }
        }
    }
}

/// 非 macOS 平台 rfd 自行处理线程与事件循环，守卫是空的。
#[cfg(not(target_os = "macos"))]
mod foreground {
    use std::sync::mpsc::Receiver;

    use super::Job;

    pub struct Foreground;

    impl Foreground {
        pub fn acquire() -> Self {
            Foreground
        }
    }

    pub fn next_job(rx: &Receiver<Job>) -> Option<Job> {
        rx.recv().ok()
    }
}

/// 在主线程上运行；收到 `Shutdown` 后返回。
pub fn run_service(rx: Receiver<Job>) {
    while let Some(job) = foreground::next_job(&rx) {
        if let Job::Shutdown = job {
            break;
        }
        let _fg = foreground::Foreground::acquire();
        handle(job);
    }
}

fn handle(job: Job) {
    match job {
        Job::Shutdown => {}
        Job::Pick { title, directory, filters, respond } => {
            let mut dialog = rfd::FileDialog::new().set_title(&title);
            if directory.is_dir() {
                dialog = dialog.set_directory(&directory);
            }
            for (name, exts) in &filters {
                let refs: Vec<&str> = exts.iter().map(|e| e.as_str()).collect();
                dialog = dialog.add_filter(name, &refs);
            }
            let picked = dialog.pick_file().and_then(to_string);
            let _ = respond.send(picked);
        }
        Job::PickDir { title, directory, respond } => {
            let mut dialog = rfd::FileDialog::new().set_title(&title);
            if directory.is_dir() {
                dialog = dialog.set_directory(&directory);
            }
            let picked = dialog.pick_folder().and_then(to_string);
            let _ = respond.send(picked);
        }
        Job::Save { title, directory, file_name, respond } => {
            let mut dialog = rfd::FileDialog::new().set_title(&title).set_file_name(&file_name);
            if directory.is_dir() {
                dialog = dialog.set_directory(&directory);
            }
            let picked = dialog.save_file().and_then(to_string);
            let _ = respond.send(picked);
        }
    }
}

/// 保证无论正常返回还是 panic 退栈，主线程的对话框服务都能收尾退出。
pub struct ShutdownGuard;

impl Drop for ShutdownGuard {
    fn drop(&mut self) {
        shutdown();
    }
}
