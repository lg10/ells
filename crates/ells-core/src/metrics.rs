//! 远端主机指标：会话页底部那排 CPU / 内存 / 磁盘进度条的数据来源。
//!
//! 这里只有**数据形状**和**纯计算**，不碰网络连接——采集走
//! `crate::ssh::ProbeTarget::gather`：优先在同一条已认证的连接上用 SFTP 读
//! `/proc`、用 `statvfs@openssh.com` 问磁盘，服务器不配合才回落一条一次性 exec。
//! 把过滤伪文件系统、复算 `df` 的 Capacity 这些判断留在 Rust 侧是有意的：它们容易
//! 出错，而塞进远端 shell 的一小段 awk 就没法被单测覆盖。

/// 兜底路径的探针命令（主路径是 SFTP，见 `crate::ssh::ProbeTarget::gather`）。
///
/// 只用 POSIX sh + `sed` + `grep` + `cat` + `df`：不假设 bash，也不假设 coreutils 的
/// `timeout`（很多机器没有）。`2>/dev/null` 保证没有 /proc 的机器照样把后面的
/// `df` 跑完。第一行的 `ellsm1` 是心跳标记：它在，说明命令真的执行了、只是这台
/// 机器没给这些数据；它不在，说明连 exec 通道都不通（比如服务器只允许 forced-command）。
use ells_lang::t;

pub const PROBE_COMMAND: &str = "echo ellsm1; sed -n '1p' /proc/stat 2>/dev/null; \
grep -E '^Mem(Total|Available|Free|Buffers|Cached|SReclaimable):' /proc/meminfo 2>/dev/null; \
cat /proc/loadavg 2>/dev/null; df -Pk 2>/dev/null";

/// 进程排行要 `ps`：只靠一次 exec，但不同机器的 `ps` 能给的列和写法差得很远。
///
/// 这里按"信息量从多到少"给出候选命令，调用方逐条在远端试，**解析出非空列表才算成功**。
/// 不能像以前那样用 shell 的 `||` 串成一条：BusyBox 的 `ps` 遇到 `-eo pid=,args=…`
/// 会以退出码 0 吐出只有 PID 的残行（表头还变成 `,args=…`），`||` 因此永远不会回退；
/// 小数逗号（`12,5`）又会让整行百分比解析失败，于是明明 `ps` 能用却报"没有返回进程列表"。
///
/// - GNU：`pid,%cpu,%mem,args` 把 `args` 放最后，procps 才不会按 80 列把它截断
/// - BSD/macOS：`-axww` 同样是为了不截断完整命令行
/// - BusyBox：不认 `%cpu/%mem`，退回 `pid,args` 再由 `sed` 补两列 0（列表仍能显示，百分比只能是 0）
/// - 最后才是 `ps auxww`，兼容只认这种写法的老系统
pub const PROCESS_COMMANDS: &[&str] = &[
    "env LC_ALL=C ps -eo pid=,%cpu=,%mem=,args= 2>/dev/null",
    "env LC_ALL=C ps -axww -o pid=,%cpu=,%mem=,args= 2>/dev/null",
    "env LC_ALL=C ps -o pid,args 2>/dev/null | sed '1d;s/$/ 0.0 0.0/'",
    "env LC_ALL=C ps auxww 2>/dev/null",
];

/// 进程排行弹窗最多显示几行：一屏放得下的量，再多也只是把下面的看不见。
pub const MAX_PROCESS_ROWS: usize = 15;

/// `ps` 里的一行，百分比保留远端给的两位小数。
///
/// CPU% 可能大于 100（多核上 `ps` 按单核口径累加），这里不夹：夹了用户会以为
/// 自己那台 4 核机器永远只跑满一个核。
#[derive(Debug, Clone, PartialEq)]
pub struct ProcSample {
    pub pid: u32,
    pub name: String,
    pub cpu: f32,
    pub mem: f32,
}

/// 弹窗按哪一列排序。两个弹窗各自独立，互相不覆盖。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcSort {
    Cpu,
    Mem,
}

/// 一次探针回包解析出来的原始指标。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Probe {
    /// 是否看到心跳标记。
    pub alive: bool,
    /// CPU jiffies 快照（全机汇总）；没有 /proc/stat 时是 `None`。
    pub cpu: Option<CpuSample>,
    /// 内存（KB）；没有 /proc/meminfo 时是 `None`。
    pub mem: Option<MemSample>,
    /// 平均负载；没有 /proc/loadavg 时是 `None`。
    pub load: Option<LoadSample>,
    /// 已经筛掉伪文件系统、按使用率降序排好的磁盘。
    pub disks: Vec<DiskSample>,
}

/// `/proc/stat` 第一行的累计 jiffies。
///
/// CPU 利用率必须**两次快照做差**：单看一次只有开机以来的平均值，
/// 那根条会几乎不动，看着像坏了。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuSample {
    pub total: u64,
    pub idle: u64,
}

/// `/proc/meminfo` 里能凑出可用内存的那几行（单位 KB）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemSample {
    pub total_kb: u64,
    pub avail_kb: u64,
}

/// `/proc/loadavg` 的三个滑动平均： runnable 任务的平均数（1/5/15 分钟）。
///
/// 它和 CPU% 不是重复信息：CPU% 说"这一瞬时核被占了多久"，负载说"有多少活儿在排队"。
/// 8 核机器上 50% 的 CPU% 很闲，负载 24 就是已经在挤了 —— 只看一根条会看漏。
/// 界面上写成 `0.42/0.31/0.19`，用户 `uptime` 一对照就是同一串数。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoadSample {
    pub one: f64,
    pub five: f64,
    pub fifteen: f64,
}

/// `df -Pk` 的一行。
///
/// `used_percent` 直接取 Capacity 列，不自己算：`used/(used+avail)` 会因为 ext4
/// 预留块与 `df` 差几个点，而用户转头 `df` 一对照看到不一致，只会认为 ells 在编数字。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskSample {
    pub device: String,
    pub mount: String,
    /// 同一设备还挂在这些位置（bind mount、btrfs 子卷等）：只展示一行，
    /// 但用户点开面板时要知道 `/` 和 `/srv/data` 其实是同一块盘。
    pub aliases: Vec<String>,
    pub used_percent: u8,
    pub used_kb: u64,
    pub total_kb: u64,
}

impl Probe {
    /// 解析 exec 兜底路径的回包。逐行按形状认领，认不出的丢掉：远端的 shell rc
    /// 有时会往 stdout 多吐一行欢迎语，那不该让整排进度条变成空。
    pub fn parse(text: &str) -> Probe {
        Probe {
            alive: text.lines().any(|line| line.trim() == "ellsm1"),
            cpu: cpu_from_stat(text),
            mem: mem_from_meminfo(text),
            load: load_from_loadavg(text),
            disks: disks_from_df(text),
        }
    }

    /// 用另一次采集**只补缺的那几格**，已有数值一律不覆盖。
    ///
    /// 这条规则是为了混合路径：SFTP 读到了 `/proc`、却问不到磁盘（服务器没实现
    /// `statvfs@openssh.com`），补一轮 exec 就只把磁盘填进去。反过来要是让 exec
    /// 整份盖掉，CPU 就可能出现"SFTP 这一轮减 exec 上一轮"——两个时刻、两种来源
    /// 做差，画出来的是一条没有意义的斜线。
    pub fn fill_gaps(&mut self, other: &Probe) {
        self.alive |= other.alive;
        if self.cpu.is_none() {
            self.cpu = other.cpu;
        }
        if self.mem.is_none() {
            self.mem = other.mem;
        }
        if self.load.is_none() {
            self.load = other.load;
        }
        if self.disks.is_empty() {
            self.disks = other.disks.clone();
        }
    }

    /// 这几项里有没有任何一项是真数。
    pub fn has_data(&self) -> bool {
        self.cpu.is_some() || self.mem.is_some() || self.load.is_some() || !self.disks.is_empty()
    }

    /// 要显示的那块盘：真实文件系统里使用率最高的一个。
    pub fn worst_disk(&self) -> Option<&DiskSample> {
        self.disks.first()
    }
}

/// `/proc/stat`（整份文件或只有汇总行都行）→ 快照。
///
/// 只有 `cpu ` 开头那一行认领得到汇总数据：紧跟其后的 `cpu0`、`cpu1` 是每核数据，
/// 前缀不同、正好认不到，所以不必要求调用方先把文件剪到第一行。
pub fn cpu_from_stat(text: &str) -> Option<CpuSample> {
    text.lines()
        .find_map(|line| line.trim().strip_prefix("cpu ").and_then(parse_cpu_line))
}

/// `/proc/meminfo` → 可用内存。
pub fn mem_from_meminfo(text: &str) -> Option<MemSample> {
    let mut total = None;
    let mut avail = None;
    let mut free = None;
    let mut buffers = None;
    let mut cached = None;
    let mut reclaimable = None;
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let digits = value.trim().trim_end_matches(" kB").trim();
        let Ok(v) = digits.parse::<u64>() else { continue };
        match key.trim() {
            "MemTotal" => total = Some(v),
            "MemAvailable" => avail = Some(v),
            "MemFree" => free = Some(v),
            "Buffers" => buffers = Some(v),
            "Cached" => cached = Some(v),
            "SReclaimable" => reclaimable = Some(v),
            _ => {}
        }
    }
    match (total, avail) {
        (Some(total), Some(avail)) => Some(MemSample { total_kb: total, avail_kb: avail.min(total) }),
        // 内核 3.14 以前没有 MemAvailable，按老办法凑 free + buffers + cached
        // （+ SReclaimable：现在的可回收 slab 确实顶得上可用内存）
        (Some(total), None) => {
            let avail = free.unwrap_or(0) + buffers.unwrap_or(0) + cached.unwrap_or(0)
                + reclaimable.unwrap_or(0);
            Some(MemSample { total_kb: total, avail_kb: avail.min(total) })
        }
        _ => None,
    }
}

/// `df -Pk` 的输出 → 已筛掉伪文件系统、按使用率降序的磁盘。
pub fn disks_from_df(text: &str) -> Vec<DiskSample> {
    rank_disks(text.lines().filter_map(parse_df_line).collect())
}

/// `/proc/loadavg` → 1/5/15 分钟平均负载。
///
/// 认领条件很挑：前三个字段都得是**非负有限**小数，第四个必须是 `运行中/总数`。
/// 这一行不像 `cpu ` 或 `MemTotal:` 有专属前缀可认，所以宁可少认一行 ——
/// 远端 shell rc 多吐的欢迎语、或者某个奇怪的 df 折行，都不该被当成负载画出来。
pub fn load_from_loadavg(text: &str) -> Option<LoadSample> {
    text.lines().find_map(|line| {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 4 {
            return None;
        }
        let nums: Vec<f64> = cols[..3].iter().filter_map(|v| v.parse::<f64>().ok()).collect();
        if nums.len() != 3 || !nums.iter().all(|n| n.is_finite() && *n >= 0.0 && *n < 1000.0) {
            return None;
        }
        // 第四列 `1/234`：running/total。它在这儿才让这一行和"三个随便的小数"分得开。
        let (running, total) = cols[3].split_once('/')?;
        if running.parse::<u32>().is_err() || total.parse::<u32>().is_err() {
            return None;
        }
        Some(LoadSample { one: nums[0], five: nums[1], fifteen: nums[2] })
    })
}

impl LoadSample {
    /// 界面细节里那一串数：`0.42/0.31/0.19`，和 `uptime` 给的顺序一致。
    pub fn display(&self) -> String {
        format!("{:.2}/{:.2}/{:.2}", self.one, self.five, self.fifteen)
    }
}

/// `ps` 输出 → 按占用降序的进程表。
///
/// 认三种形状：我们点名的 `PID [%CPU] [%MEM] COMMAND`（`ps args` 把命令放最后，
/// 百分比靠前）、别的候选或旧版本给的 `PID COMMAND [%CPU] [%MEM]`（命令里允许
/// 有空格，所以百分比从右边认），以及人人都会的 `ps aux`。表头、欢迎语、以及
/// 任何数字对不上的行都丢掉 —— 排行错一位比空着更误导。
pub fn parse_processes(text: &str, sort: ProcSort, limit: usize) -> Vec<ProcSample> {
    let mut out: Vec<ProcSample> = Vec::new();
    for line in text.lines() {
        let Some(proc) = parse_process_line(line) else { continue };
        if out.iter().any(|p| p.pid == proc.pid) {
            continue;
        }
        out.push(proc);
    }
    out.sort_by(|a, b| {
        let key = |p: &ProcSample| match sort {
            ProcSort::Cpu => p.cpu,
            ProcSort::Mem => p.mem,
        };
        key(b)
            .partial_cmp(&key(a))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.pid.cmp(&b.pid))
    });
    out.truncate(limit);
    out
}

/// 一行 `ps`：先按 `ps aux` 认（列数更多、有 USER），再按 `PID CPU MEM COMMAND`
///（`args` 放最后才不被截断），最后按无表头的四列 `PID COMMAND CPU MEM` 认。
fn parse_process_line(line: &str) -> Option<ProcSample> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    let cols: Vec<&str> = line.split_whitespace().collect();
    // ps aux: USER PID %CPU %MEM VSZ RSS TTY STAT START TIME COMMAND...
    // 表头首列是 USER，真正的进程名在最后一列之后，可以带空格。
    if cols.len() >= 11
        && cols[0] != "USER"
        && let Ok(pid) = cols[1].parse::<u32>()
        && let (Some(cpu), Some(mem)) = (parse_percent(cols[2]), parse_percent(cols[3]))
        && pid > 0
    {
        return Some(ProcSample {
            pid,
            name: readable_process_name(&cols[10..].join(" ")),
            cpu,
            mem,
        });
    }
    // ps -eo pid=,%cpu=,%mem=,args=：PID CPU MEM COMMAND（顺序与旧格式相反）。
    if cols.len() >= 4
        && let Ok(pid) = cols[0].parse::<u32>()
        && pid > 0
        && let (Some(cpu), Some(mem)) = (parse_percent(cols[1]), parse_percent(cols[2]))
    {
        return Some(ProcSample {
            pid,
            name: readable_process_name(&cols[3..].join(" ")),
            cpu,
            mem,
        });
    }
    // 无表头四列：PID COMMAND %CPU %MEM。命令名可能有空格，从右边切。
    if cols.len() < 4 {
        return None;
    }
    let pid = cols[0].parse::<u32>().ok()?;
    if pid == 0 {
        return None;
    }
    let cpu = parse_percent(cols[cols.len() - 2])?;
    let mem = parse_percent(cols[cols.len() - 1])?;
    Some(ProcSample {
        pid,
        name: readable_process_name(&cols[1..cols.len() - 2].join(" ")),
        cpu,
        mem,
    })
}

fn parse_percent(s: &str) -> Option<f32> {
    let v = s
        .parse::<f32>()
        .ok()
        .or_else(|| s.replace(',', ".").parse::<f32>().ok())?;
    valid_percent(v).then_some(v)
}

fn valid_percent(v: f32) -> bool {
    v.is_finite() && v >= 0.0
}

/// 把 `ps` 的命令列收成一眼能认出"是哪个服务"的名字。
///
/// 只改写认得的运行时/解释器（`java`、`node`、`python` 等）：从完整命令行里挑出
/// jar / 脚本 / 主类 / `-m` 模块，不然排行里满屏只有 `java`、`node`。其它进程
///（`sshd`、`postgres: writer`、`/sbin/init`）保持原样，既不丢信息也不改名。
fn readable_process_name(raw: &str) -> String {
    let raw = raw.trim();
    // BusyBox 的 args 列在 comm 被截断时会写成 `{comm} argv...`，花括号那段是噪声。
    let trimmed = if raw.starts_with('{')
        && let Some((_, tail)) = raw.split_once("} ")
    {
        tail.trim()
    } else {
        raw
    };
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    if tokens.len() < 2 || tokens[0].ends_with(':') {
        return trimmed.to_string();
    }
    let base = tokens[0].rsplit('/').next().unwrap_or(tokens[0]);
    if base.is_empty() {
        return trimmed.to_string();
    }
    let args = &tokens[1..];
    let display = match base {
        "java" => Some(java_display(base, args)),
        "node" | "nodejs" => Some(node_display(base, args)),
        "ruby" => Some(script_display(
            base,
            args,
            &["-r", "-I", "-E", "--require", "--encoding"],
            &["-e"],
        )),
        "perl" => Some(script_display(base, args, &["-I", "-M", "-m", "-x"], &["-e", "-E"])),
        "php" => Some(script_display(base, args, &["-d", "-c", "-z"], &["-r"])),
        "dotnet" => Some(script_display(base, args, &["--project"], &[])),
        "sh" | "bash" | "dash" | "ash" | "zsh" | "ksh" => {
            Some(script_display(base, args, &[], &["-c"]))
        }
        _ if base.starts_with("python") || base.starts_with("pypy") => {
            Some(python_display(base, args))
        }
        _ => None,
    };
    display.unwrap_or_else(|| base.to_string())
}

/// 路径只留能认人的那一两段：`/opt/order-service/app.jar` → `order-service/app.jar`，
/// `/usr/local/bin/gunicorn` → `gunicorn`。
fn compact_path(path: &str) -> String {
    let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    match parts.len() {
        0 => path.to_string(),
        1 => parts[0].to_string(),
        n if matches!(
            parts[n - 2],
            "bin" | "sbin" | "usr" | "opt" | "var" | "home" | "srv" | "tmp" | "root" | "etc"
        ) =>
        {
            parts[n - 1].to_string()
        }
        n => format!("{}/{}", parts[n - 2], parts[n - 1]),
    }
}

fn java_display(base: &str, args: &[&str]) -> String {
    let mut i = 0;
    while i < args.len() {
        let a = args[i];
        if a == "-jar" {
            if let Some(jar) = args.get(i + 1) {
                return format!("{base} {}", compact_path(jar));
            }
        }
        if a == "-m" || a == "--module" {
            if let Some(module) = args.get(i + 1) {
                return format!("{base} {module}");
            }
        }
        if matches!(
            a,
            "-cp" | "-classpath"
                | "--class-path"
                | "--module-path"
                | "-p"
                | "--upgrade-module-path"
                | "--add-modules"
                | "--add-opens"
                | "--add-exports"
                | "--add-reads"
                | "--patch-module"
                | "--enable-native-access"
        ) {
            i += 2;
            continue;
        }
        if a.starts_with('-') {
            i += 1;
            continue;
        }
        return format!("{base} {a}");
    }
    base.to_string()
}

fn node_display(base: &str, args: &[&str]) -> String {
    let mut i = 0;
    while i < args.len() {
        let a = args[i];
        if matches!(a, "-e" | "--eval" | "-p" | "--print") {
            return format!("{base} {a}");
        }
        if matches!(
            a,
            "-r" | "--require"
                | "--loader"
                | "--import"
                | "--env-file"
                | "--env-file-if-exists"
                | "-C"
                | "--conditions"
                | "--inspect-port"
                | "--title"
                | "--input-type"
                | "--experimental-loader"
        ) {
            i += 2;
            continue;
        }
        if a.starts_with('-') {
            i += 1;
            continue;
        }
        return format!("{base} {}", node_target(a));
    }
    base.to_string()
}

/// node 脚本藏在 `node_modules/<包>/...` 里时先报包名（`pm2/Node.js`），
/// 普通路径留最后两段。
fn node_target(script: &str) -> String {
    if let Some(idx) = script.rfind("node_modules/") {
        let rest = &script[idx + "node_modules/".len()..];
        let pkg = rest.split('/').find(|s| !s.is_empty()).unwrap_or("");
        let leaf = script.rsplit('/').find(|s| !s.is_empty()).unwrap_or(script);
        if !pkg.is_empty() && pkg != leaf && !pkg.starts_with('.') {
            return format!("{pkg}/{leaf}");
        }
        return leaf.to_string();
    }
    compact_path(script)
}

fn python_display(base: &str, args: &[&str]) -> String {
    let mut i = 0;
    while i < args.len() {
        let a = args[i];
        if a == "-m" {
            if let Some(module) = args.get(i + 1) {
                return format!("{base} -m {module}");
            }
        }
        if a == "-c" {
            return format!("{base} -c");
        }
        if matches!(a, "-W" | "-X" | "-Q" | "--check-hash-based-pycs") {
            i += 2;
            continue;
        }
        if a.starts_with('-') {
            i += 1;
            continue;
        }
        return format!("{base} {}", compact_path(a));
    }
    base.to_string()
}

fn script_display(base: &str, args: &[&str], value_opts: &[&str], inline: &[&str]) -> String {
    let mut i = 0;
    while i < args.len() {
        let a = args[i];
        if inline.contains(&a) {
            return format!("{base} {a}");
        }
        if value_opts.contains(&a) {
            i += 2;
            continue;
        }
        if a.starts_with('-') {
            i += 1;
            continue;
        }
        return format!("{base} {}", compact_path(a));
    }
    base.to_string()
}

/// 两条采集路径共用的整理：丢掉常年 100% 的只读盘和伪文件系统，把同一设备的
/// 多个挂载点合并成一行（其余挂载点进 `aliases`），再把最高的排前面。
///
/// docker 的 `overlay` 挂载是容器合并层，容量就是底下那块本地盘的容量：路径又落
/// 在那个挂载点下面时并进那一行（否则用户会看到同一块盘出现两遍）。容器里只看得见
/// `overlay`（没有本地盘可并）时它照样单独留着，磁盘那一格不能因此空掉。
pub fn rank_disks(disks: Vec<DiskSample>) -> Vec<DiskSample> {
    let mut real: Vec<DiskSample> = Vec::new();
    for disk in disks.into_iter().filter(|d| !is_pseudo(d)) {
        // 空设备名只出现在跟单轮（那一轮只有一块盘），不能拿它当合并键，
        // 否则多块盘的设备名恰好都没读到时会互相吞掉。
        if !disk.device.is_empty()
            && let Some(kept) = real.iter_mut().find(|d| d.device == disk.device)
        {
            if kept.mount != disk.mount && !kept.aliases.contains(&disk.mount) {
                kept.aliases.push(disk.mount.clone());
            }
            for alias in disk.aliases {
                if alias != kept.mount && !kept.aliases.contains(&alias) {
                    kept.aliases.push(alias);
                }
            }
            continue;
        }
        real.push(disk);
    }
    let mut local: Vec<DiskSample> = Vec::new();
    let mut overlays: Vec<DiskSample> = Vec::new();
    for disk in real {
        if is_overlay_device(&disk.device) {
            overlays.push(disk);
        } else {
            local.push(disk);
        }
    }
    for overlay in overlays {
        // 最长前缀优先：`/var/lib/docker` 自己是一块盘时，别并到 `/` 上去。
        let host = local
            .iter()
            .enumerate()
            .filter(|(_, d)| overlay_belongs_to(&overlay, d))
            .max_by_key(|(_, d)| d.mount.len())
            .map(|(idx, _)| idx);
        if let Some(idx) = host {
            let kept = &mut local[idx];
            if kept.mount != overlay.mount && !kept.aliases.contains(&overlay.mount) {
                kept.aliases.push(overlay.mount.clone());
            }
            for alias in overlay.aliases {
                if alias != kept.mount && !kept.aliases.contains(&alias) {
                    kept.aliases.push(alias);
                }
            }
        } else {
            local.push(overlay);
        }
    }
    // 使用率最高的排前面：那一格要回答的是"哪块盘快满了"。
    local.sort_by_key(|d| std::cmp::Reverse(d.used_percent));
    local
}

/// docker 的合并层设备名：statvfs 路径读的是 `/proc/mounts`，df 兜底是 `df -Pk`，
/// 两处的写法都得认。
fn is_overlay_device(device: &str) -> bool {
    device == "overlay" || device == "overlayfs"
}

/// 这条 overlay 记录是不是底下那块本地盘的另一行：容量相同（同一块盘）且挂载
/// 路径在它的目录下面。容量对不上说明底下是另一块盘（或网络盘），不能吞掉。
fn overlay_belongs_to(overlay: &DiskSample, host: &DiskSample) -> bool {
    !is_overlay_device(&host.device)
        && overlay.total_kb == host.total_kb
        && mount_within(&overlay.mount, &host.mount)
}

/// `child` 是否等于 `parent` 或位于它下面（按路径分段，`/data` 不算 `/da` 下面）。
fn mount_within(child: &str, parent: &str) -> bool {
    parent == "/"
        || child == parent
        || child
            .strip_prefix(parent)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// `user nice system idle iowait irq softirq steal guest guest_nice` → 快照。
///
/// 空闲按内核的口径算 `idle + iowait`：等 IO 的时间 CPU 确实在闲。把它算进忙碌
/// 只会让磁盘慢的机器显得 CPU 更忙，那不是用户想看到的归因。
///
/// 只要 `cpu ` 开头那一行（全机汇总）：紧跟其后的 `cpu0`、`cpu1` 是每核数据，
/// 前缀不同，正好认领不到——摘要行才是这一格要的东西。
fn parse_cpu_line(rest: &str) -> Option<CpuSample> {
    let nums: Vec<u64> = rest
        .split_whitespace()
        .filter_map(|v| v.parse::<u64>().ok())
        .collect();
    if nums.len() < 4 {
        return None;
    }
    let total = nums.iter().take(8).sum();
    let idle = nums[3] + nums.get(4).copied().unwrap_or(0);
    if total == 0 {
        return None;
    }
    Some(CpuSample { total, idle: idle.min(total) })
}

/// `df -Pk` 的一行：`Filesystem 1024-blocks Used Available Capacity Mounted-on`。
///
/// 只认这一种列序，别的（长设备名折行、非 POSIX 的实现）一律丢掉，不猜列。
/// 挂载点里带空格的用后面的列拼回去，`/cygdrive/...` 之类照收。
fn parse_df_line(line: &str) -> Option<DiskSample> {
    let cols: Vec<&str> = line.split_whitespace().collect();
    if cols.len() < 6 || cols[0] == "Filesystem" {
        return None;
    }
    let percent = cols[4].strip_suffix('%')?.parse::<u8>().ok()?;
    let total_kb = cols[1].parse::<u64>().ok()?;
    let used_kb = cols[2].parse::<u64>().ok()?;
    if total_kb == 0 {
        return None;
    }
    Some(DiskSample {
        device: cols[0].to_string(),
        mount: cols[5..].join(" "),
        aliases: Vec::new(),
        used_percent: percent,
        used_kb,
        total_kb,
    })
}

/// `statvfs@openssh.com` 回包里算使用率要用的那几个数。
///
/// 字段名跟着扩展的线格式走，但类型是我们自己的：这样"从块数算百分比"这件事
/// 能被单测覆盖，不必连一个 SFTP 服务器。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FsStats {
    /// `f_bsize`：建议的 IO 块大小。
    pub block_size: u64,
    /// `f_frsize`：`blocks`/`blocks_free`/`blocks_avail` 的单位。
    pub fragment_size: u64,
    pub blocks: u64,
    pub blocks_free: u64,
    /// 非特权用户真能用到的空闲块数（ext4 的预留块不在这里）。
    pub blocks_avail: u64,
}

/// 把一次 `fs_info` 换算成和 `df -P` 同源的一行磁盘数据。
///
/// 百分比刻意复算 `df` 的式子（`used/(used+avail)` **向上取整**，分母不是总块数）：
/// ext4 预留块那 5% 用户根本写不进去，算成可用会让 ells 比 `df` 显得乐观，而用户
/// 转头敲一个 `df` 就对不上号。对得上号比"更精确"重要。
pub fn disk_from_fs_stats(device: String, mount: String, stats: &FsStats) -> Option<DiskSample> {
    // 块数一律按 f_frsize 解释；某些实现把 f_frsize 留 0，那时才退回 f_bsize。
    let unit = match (stats.fragment_size, stats.block_size) {
        (frsize, _) if frsize > 0 => frsize,
        (_, bsize) if bsize > 0 => bsize,
        _ => return None,
    };
    if stats.blocks == 0 {
        return None;
    }
    let used = stats.blocks.saturating_sub(stats.blocks_free);
    let denom = used.saturating_add(stats.blocks_avail);
    if denom == 0 {
        return None;
    }
    let percent = (used.saturating_mul(100).saturating_add(denom - 1) / denom).min(100) as u8;
    Some(DiskSample {
        device,
        mount,
        aliases: Vec::new(),
        used_percent: percent,
        used_kb: to_kib(used, unit),
        total_kb: to_kib(stats.blocks, unit),
    })
}

/// 块数 → 1024-block（和 `df -Pk` 同单位），用 128 位中间量免得大盘溢出。
fn to_kib(blocks: u64, unit_bytes: u64) -> u64 {
    let bytes = blocks as u128 * unit_bytes as u128;
    (bytes / 1024).min(u64::MAX as u128) as u64
}

/// 一个值得为它发一次 `statvfs` 的挂载点。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MountCandidate {
    pub device: String,
    pub mount: String,
    /// 同一设备的其余挂载点（bind mount / btrfs 子卷）：只问一次 statvfs，
    /// 但这些名字要跟着结果走，界面才说得清它们是同一块盘。
    pub aliases: Vec<String>,
}

/// 每轮最多问几块盘：每次 `fs_info` 是一个往返，第 20 块盘不会让那一格更有用，
/// 而"哪块最快满"在排好序的前几块里就答完了。
pub const MAX_MOUNT_CANDIDATES: usize = 8;

/// 从 `/proc/mounts` 挑出值得 statvfs 的挂载点。
///
/// 网络盘（nfs/cifs/fuse/…）在这里就被筛掉，不是嫌它们不准，而是**不敢问**：
/// 远端 sftp-server 是单线程的，一次卡在失效 NFS 挂载点上的 `statvfs` 会把整条
/// SFTP 会话一起拖住，连文件传输面板都跟着停。ells 的传输面板和采集用的就是同一条
/// SFTP 会话，这个代价不能为了让磁盘那一格多一块 nfs 而付。
pub fn mount_candidates(text: &str) -> Vec<MountCandidate> {
    let mut out: Vec<MountCandidate> = Vec::new();
    for line in text.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 3 {
            continue;
        }
        let (device, mount, fstype) = (cols[0], unescape_mount(cols[1]), cols[2]);
        // statvfs 要绝对路径；`/proc/self/mounts` 里也有挂载在相对位置上的怪东西。
        if !mount.starts_with('/') {
            continue;
        }
        if skip_fstype(fstype) {
            continue;
        }
        if PSEUDO_MOUNTS
            .iter()
            .any(|p| mount == *p || mount.starts_with(&format!("{p}/")))
        {
            continue;
        }
        if PSEUDO_DEVICES.iter().any(|p| device == *p || device.starts_with(p)) {
            continue;
        }
        // 同一设备 bind 到多处（或 overlay 套同一块宿主盘）只问一次，
        // 后来遇到的挂载点记成别名。
        if let Some(kept) = out.iter_mut().find(|c| c.device == device) {
            if kept.mount != mount && !kept.aliases.contains(&mount) {
                kept.aliases.push(mount);
            }
            continue;
        }
        out.push(MountCandidate { device: device.to_string(), mount, aliases: Vec::new() });
        if out.len() >= MAX_MOUNT_CANDIDATES {
            break;
        }
    }
    out
}

/// 伪文件系统和"问了可能把人卡住"的文件系统类型。
fn skip_fstype(fstype: &str) -> bool {
    // fuse.* / sshfs / rclone 之类都归到含 "fuse" 的那一条：用户态进程挂了以后
    // statvfs 是**真的**会一直不返回。
    if fstype.contains("fuse") || fstype.contains("nfs") {
        return true;
    }
    PSEUDO_FSTYPES
        .iter()
        .chain(NETWORK_FSTYPES.iter())
        .any(|p| fstype == *p || fstype.starts_with(p))
}

/// 内核自己造的那些盘：容量是内存或干脆是假的，算进"哪块盘快满了"只会误导。
const PSEUDO_FSTYPES: [&str; 12] = [
    "proc",
    "sysfs",
    "devtmpfs",
    "devpts",
    "tmpfs",
    "ramfs",
    "cgroup",
    "pstore",
    "debugfs",
    "autofs",
    "squashfs",
    "iso9660",
];

const NETWORK_FSTYPES: [&str; 10] = [
    "cifs",
    "smb",
    "smbfs",
    "davfs",
    "webdav",
    "9p",
    "glusterfs",
    "lustre",
    "ocfs2",
    "gfs2",
];

/// 一条会话上磁盘那一路的缓存：跟单哪个挂载点 + statvfs 能不能问。
///
/// 为什么要缓存：一次普查是 1 次读 `/proc/mounts` 外加**每块盘一次** `statvfs`（最多
/// `MAX_MOUNT_CANDIDATES` 个往返），而 60 秒里挂载点集合几乎一动不动。有了这份缓存，
/// 中间那些轮只对"当前最满那块"发一次 `statvfs` —— 那一格 5 秒一档，代价却和
/// CPU/内存同一量级。
///
/// 住在 `Arc<Mutex<…>>` 里、由 `ProbeTarget` 持有：采集任务每轮摘一份句柄，锁只护住
/// "这一轮该问谁"这个决定，任何锁守卫都不能跨过 `await`（否则一条慢 SFTP 会把别的
/// 轮次一起钉住）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiskState {
    /// 下一轮要跟单的挂载点；`None` 表示"下一轮得先普查"（还没建缓存，或上一块盘问不到了）。
    pub follow: Option<String>,
    /// 这台服务器对 `statvfs@openssh.com` 的态度：`None` 还没试过，`Some(false)` 就别再问。
    pub statvfs_supported: Option<bool>,
}

/// 这一轮磁盘该走哪条路。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiskPlan {
    /// 读 `/proc/mounts` 并逐块 `statvfs`：重建候选表、重新决定谁最满。
    Survey,
    /// 只对这一个挂载点问一次 `statvfs`。
    Follow(String),
    /// 一个磁盘请求都不发，那一格沿用上次的数。
    Skip,
}

/// 这一轮磁盘怎么走。纯函数，把"到没到普查点 / 有没有得跟 / 这台问不问得动"一次说清，
/// 好让这几条分支都能被单测钉住。
///
/// 顺序是有意为之的：
/// - **问不动就 Skip**：一台没有 `statvfs@openssh.com` 的服务器，跟单轮和普查轮都得安静，
///   否则磁盘那一格就变成每 5 秒 fork 一个 shell 跑 `df`（`gather` 那边的兜底只认调用方
///   点名的那一次普查）；
/// - 到普查点、或者缓存里没得跟（第一轮之前 / 上一块盘已经不在了）→ 普查，让它自愈；
/// - 其余轮次跟单那一块。
#[must_use]
pub fn plan_disks(
    want_survey: bool,
    follow: Option<&str>,
    statvfs_supported: Option<bool>,
) -> DiskPlan {
    if statvfs_supported == Some(false) {
        return DiskPlan::Skip;
    }
    if want_survey || follow.is_none() {
        return DiskPlan::Survey;
    }
    DiskPlan::Follow(follow.expect(t("上面已经挡掉 None")).to_string())
}

/// `/proc/mounts` 把挂载点名里的空格、制表、换行和反斜杠写成三位八进制转义。
fn unescape_mount(mount: &str) -> String {
    if !mount.contains('\\') {
        return mount.to_string();
    }
    // 按 char 走：挂载点名字里可以有中文，按字节解 would 把它拆成一堆 Latin-1 乱码。
    let cs: Vec<char> = mount.chars().collect();
    let mut out = String::with_capacity(mount.len());
    let mut i = 0;
    while i < cs.len() {
        if cs[i] == '\\'
            && i + 3 < cs.len()
            && cs[i + 1..i + 4].iter().all(|d| matches!(d, '0'..='7'))
        {
            let oct: String = cs[i + 1..i + 4].iter().collect();
            // 内核只写这三个转义，别把 \255 之类解成半截 UTF-8 序列的头。
            if let Ok(byte) = u8::from_str_radix(&oct, 8) {
                if matches!(byte, b' ' | b'\t' | b'\n' | b'\\') {
                    out.push(byte as char);
                    i += 4;
                    continue;
                }
            }
        }
        // 未知转义或尾部残字节：按原样留着，宁可挂载点丑一点，也不丢整块盘。
        out.push(cs[i]);
        i += 1;
    }
    out
}

/// 常年 100% 的只读快照盘、伪文件系统和 EFI 分区：算进去只会让那一格永远红着，

/// 而用户根本动不了它们。
fn is_pseudo(d: &DiskSample) -> bool {
    let mount = d.mount.as_str();
    if PSEUDO_MOUNTS
        .iter()
        .any(|p| mount == *p || mount.starts_with(&format!("{p}/")))
    {
        return true;
    }
    let dev = d.device.as_str();
    PSEUDO_DEVICES
        .iter()
        .any(|p| dev == *p || dev.starts_with(p))
}

const PSEUDO_MOUNTS: [&str; 7] = [
    "/proc",
    "/sys",
    "/dev",
    "/run",
    "/snap",
    "/boot/efi",
    "/var/lib/nfs",
];

const PSEUDO_DEVICES: [&str; 11] = [
    "tmpfs",
    "devtmpfs",
    "udev",
    "shm",
    "none",
    "squashfs",
    "iso9660",
    "overlayfs",
    "proc",
    "sysfs",
    "/dev/loop",
];

/// 两次 CPU 快照之间的利用率百分比。
///
/// 回绕、时钟被调、或两次快照其实同一份（`total` 没变）都返回 `None`，让界面
/// 显示 `—`，而不是编出一个看起来很有把握的数。
pub fn cpu_percent(prev: &CpuSample, now: &CpuSample) -> Option<f64> {
    if now.total <= prev.total || now.idle < prev.idle {
        return None;
    }
    let total_delta = now.total - prev.total;
    let idle_delta = now.idle - prev.idle;
    if total_delta == 0 || idle_delta > total_delta {
        return None;
    }
    let busy = total_delta - idle_delta;
    Some((busy as f64 / total_delta as f64 * 100.0).clamp(0.0, 100.0))
}

/// 内存使用率：`(总 - 可用) / 总`。
pub fn mem_percent(mem: &MemSample) -> Option<f64> {
    if mem.total_kb == 0 {
        return None;
    }
    let used = mem.total_kb.saturating_sub(mem.avail_kb);
    Some((used as f64 / mem.total_kb as f64 * 100.0).clamp(0.0, 100.0))
}

/// 界面用的整数百分比。没有值就保持 `None`：让界面画 `—`。
///
/// 绝不把"没数"折成 0 —— 那一格看着像"这台机器很闲"，而实际是采集没成功，
/// 这类假安静比空白危险得多。
pub fn round_percent(value: Option<f64>) -> Option<u8> {
    value.map(|v| v.round().clamp(0.0, 100.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 一台 Ubuntu 22.04 的真实形状：/proc/stat 先来汇总行再逐核，meminfo 是
    /// `Key:  数字 kB`，df 用 -Pk 的固定列序。
    const REAL: &str = concat!(
        "ellsm1\n",
        "cpu  100 0 50 800 20 0 0 3 0 0\n",
        "cpu0 60 0 30 410 10 0 0 2 0 0\n",
        "MemTotal:       16258304 kB\n",
        "MemFree:          120400 kB\n",
        "MemAvailable:    9452112 kB\n",
        "Buffers:          218320 kB\n",
        "Cached:          9044116 kB\n",
        "SReclaimable:      92000 kB\n",
        "0.42 0.31 0.19 1/234 5678\n",
        "Filesystem       1024-blocks      Used  Available Capacity Mounted on\n",
        "/dev/nvme0n1p2    491798416  334388960  117409456      75% /\n",
        "/dev/nvme1n1p1   1014094560  887429888  126664672      88% /data\n",
        "tmpfs                1609008       1232     1607776       1% /dev/shm\n",
        "/dev/nvme0n1p1         974764     350252      624512      36% /boot/efi\n",
        "/dev/loop0               5376       5376           0     100% /snap/core20/1403\n",
        "overlay            491798416  334388960  117409456      75% /var/lib/docker/overlay2/x/merged\n",
    );

    #[test]
    fn parses_a_real_probe_payload() {
        let probe = Probe::parse(REAL);
        assert!(probe.alive);
        // 只认全机汇总那一行，后面的 cpu0 不许把每核数据顶掉
        assert_eq!(probe.cpu, Some(CpuSample { total: 973, idle: 820 }));
        let mem = probe.mem.expect("有 MemTotal 就该有内存");
        assert_eq!((mem.total_kb, mem.avail_kb), (16258304, 9452112));
        let pct = mem_percent(&mem).expect("总不为 0");
        assert!((41.8..42.0).contains(&pct), "实际 {pct}");
        assert_eq!(probe.load.map(|l| (l.one, l.five, l.fifteen)), Some((0.42, 0.31, 0.19)));
        assert_eq!(probe.load.map(|l| l.display()).as_deref(), Some("0.42/0.31/0.19"));
    }

    /// 负载那一串和 `uptime` 得是同一串数，顺序也是 1/5/15 分钟。
    #[test]
    fn loadavg_is_claimed_by_its_shape() {
        let load = load_from_loadavg("0.00 0.01 0.05 1/158 12345\n").expect("该认出来");
        assert_eq!((load.one, load.five, load.fifteen), (0.0, 0.01, 0.05));
        assert_eq!(load.display(), "0.00/0.01/0.05");
        // 大机器上负载上百也是正常数字
        let hot = load_from_loadavg("128.50 96.25 71.00 130/4021 99112\n").expect("也该认");
        assert_eq!(hot.display(), "128.50/96.25/71.00");
        // 尾部被读断（只剩 4 列）也照样能用：那一行前四个字段已经够 distinctive
        assert!(load_from_loadavg("1.2 3.4 5.6 1/234\n").is_some());
    }

    /// 这一行没有专属前缀可认，所以认领条件要挑：欢迎语、df 的折行、负数
    /// 都不该被当成负载画出来 —— 画错了比不画更糟。
    #[test]
    fn loadavg_shape_is_picky() {
        for text in [
            "Welcome to production-server!\n",
            "Filesystem 1024-blocks Used Available\n",
            "1.2 3.4 5.6 not-a-fraction 789\n",
            "-0.5 0.31 0.19 1/234 5678\n",
            "cpu  100 0 50 800 20 0 0 3 0 0\n",
        ] {
            assert_eq!(load_from_loadavg(text), None, "不该认领：{text:?}");
        }
        // 前面有几行垃圾也能找到真正那一行
        let probe = Probe::parse("Motd line one\nMotd line two\n0.10 0.20 0.30 1/2 3\nMemTotal: 8 kB\n");
        assert_eq!(probe.load.map(|l| l.one), Some(0.10));
        assert_eq!(probe.mem.map(|m| m.total_kb), Some(8));
    }

    /// 那一格要回答"哪块盘快满了"：挑使用率最高的**真实**挂载点。
    /// tmpfs、snap 的只读盘、EFI 分区都不算；docker 的 overlay 是宿主 `/` 的
    /// 另一行，并进 `/` 的别名，不能再单独占一行。
    #[test]
    fn disk_is_the_worst_real_filesystem() {
        let probe = Probe::parse(REAL);
        let mounts: Vec<&str> = probe.disks.iter().map(|d| d.mount.as_str()).collect();
        assert_eq!(mounts, vec!["/data", "/"]);
        let root = probe.disks.iter().find(|d| d.mount == "/").expect("有 /");
        assert_eq!(root.aliases, vec!["/var/lib/docker/overlay2/x/merged".to_string()]);
        let worst = probe.worst_disk().expect("至少有一块盘");
        assert_eq!((worst.mount.as_str(), worst.used_percent), ("/data", 88));
        assert_eq!((worst.used_kb, worst.total_kb), (887429888, 1014094560));
        assert_eq!(worst.device, "/dev/nvme1n1p1");
    }

    /// 排序必须稳定地"最高的在前"，且并列时别把顺序换来换去让人看不出规律。
    #[test]
    fn disks_are_ordered_by_usage_descending() {
        let text = concat!(
            "ellsm1\n",
            "/dev/sda1 1000 100 900 10% /a\n",
            "/dev/sdb1 1000 900 100 90% /b\n",
            "/dev/sdc1 1000 500 500 50% /c\n",
        );
        let probe = Probe::parse(text);
        assert_eq!(
            probe.disks.iter().map(|d| d.mount.as_str()).collect::<Vec<_>>(),
            vec!["/b", "/c", "/a"]
        );
    }

    #[test]
    fn cpu_percent_is_the_diff_between_two_snapshots() {
        let a = CpuSample { total: 1000, idle: 800 };
        // 这 100 个 jiffies 里只闲了 20 个 → 80% 忙
        let b = CpuSample { total: 1100, idle: 820 };
        assert_eq!(cpu_percent(&a, &b), Some(80.0));
        // 全程空闲 → 0%
        let c = CpuSample { total: 1200, idle: 920 };
        assert_eq!(cpu_percent(&b, &c), Some(0.0));
        // 连发的两次同一快照不许当成 0%（那会让条看起来"刚降下来"）
        assert_eq!(cpu_percent(&c, &c), None);
        // jiffies 回绕 / 时钟被调小
        assert_eq!(cpu_percent(&c, &a), None);
        // 空闲增量比总增量还大＝两份快照不同源（比如中间重启过）
        assert_eq!(
            cpu_percent(&CpuSample { total: 10, idle: 9 }, &CpuSample { total: 20, idle: 8 }),
            None
        );
    }

    /// 内核 < 3.14 没有 MemAvailable，只能 free + buffers + cached 凑；
    /// 这一格要是因此空着，老机器上就永远看不到内存。
    #[test]
    fn memory_falls_back_when_memavailable_is_missing() {
        let text = concat!(
            "ellsm1\n",
            "MemTotal: 1000 kB\n",
            "MemFree: 100 kB\n",
            "Buffers: 50 kB\n",
            "Cached: 300 kB\n",
            "SReclaimable: 50 kB\n",
        );
        let probe = Probe::parse(text);
        let mem = probe.mem.expect("凑得出来");
        assert_eq!((mem.total_kb, mem.avail_kb), (1000, 500));
        assert_eq!(mem_percent(&mem), Some(50.0));
    }

    /// 可用数报得比总数还大（K8s 节点上真见过）要夹回总数，
    /// 否则内存使用率会算成负数。
    #[test]
    fn available_is_never_more_than_total() {
        let probe = Probe::parse("ellsm1\nMemTotal: 1000 kB\nMemAvailable: 4000 kB\n");
        let mem = probe.mem.expect("有数");
        assert_eq!(mem.avail_kb, 1000);
        assert_eq!(mem_percent(&mem), Some(0.0));
    }

    /// 没有 /proc 的机器（FreeBSD、奇怪的容器）不该把整排打成空：
    /// 有 df 就至少磁盘那一格是真的。
    #[test]
    fn keeps_disk_when_proc_is_missing() {
        let probe = Probe::parse("ellsm1\nFilesystem 1024-blocks Used Available Capacity Mounted on\n/dev/sda1 1000 900 100 90% /\n");
        assert!(probe.alive);
        assert!(probe.cpu.is_none());
        assert!(probe.mem.is_none());
        assert_eq!(probe.worst_disk().map(|d| d.used_percent), Some(90));
    }

    /// ZFS 与 Cygwin 的设备名不以 `/` 开头，那是真的盘，不能因为前缀就丢掉。
    #[test]
    fn keeps_real_filesystems_whose_device_is_not_a_path() {
        let probe = Probe::parse(concat!(
            "ellsm1\n",
            "zroot/ROOT/default 1000 700 300 70% /\n",
            "C: 1000 800 200 80% /cygdrive/c\n",
        ));
        assert_eq!(probe.disks.len(), 2, "实际 {:?}", probe.disks);
        assert_eq!(probe.worst_disk().map(|d| d.mount.as_str()), Some("/cygdrive/c"));
    }

    /// exec 通道被服务器上的 forced-command 顶掉时，输出里连心跳都没有。
    /// 界面靠这个把"这台采不到"和"这轮还没到"分开。
    #[test]
    fn missing_heartbeat_means_the_probe_never_ran() {
        let probe = Probe::parse("sh: df: command not found\n");
        assert!(!probe.alive);
        assert!(probe.disks.is_empty());
        assert!(probe.cpu.is_none());
    }

    /// 远端 shell rc 会往 stdout 多吐欢迎语；认不出形状的行必须被丢掉，
    /// 而不是让解析器 panic 或者去猜列。
    #[test]
    fn ignores_banner_noise_and_the_header_line() {
        let noisy = format!("Welcome to production-server!\n{REAL}");
        let probe = Probe::parse(&noisy);
        assert_eq!(probe.disks.len(), 2, "噪声不该改变结果");
        assert!(probe.alive);
        // 只有表头、一行数据都没有的 df 不该被当成一块盘
        let only_header = Probe::parse("ellsm1\nFilesystem 1024-blocks Used Available Capacity Mounted on\n");
        assert!(only_header.disks.is_empty());
    }

    /// `df` 也会报总块数为 0 的怪东西（某些 fuse、卸载没刷掉的挂载点），拿它算
    /// 使用率是 0/0。
    #[test]
    fn zero_block_filesystems_are_not_offered() {
        let probe = Probe::parse("ellsm1\nfoo 0 0 0 100% /weird\nbar 100 50 50 50% /ok\n");
        assert_eq!(probe.disks.len(), 1);
        assert_eq!(probe.disks[0].mount, "/ok");
    }

    /// 列数不够的半截行（通道被超时掐断时真会出现）必须整行丢掉，
    /// 不能拿最后一列当挂载点。
    #[test]
    fn truncated_rows_are_dropped() {
        let probe = Probe::parse("ellsm1\n/dev/sda1 1000 500 500 50%\n/dev/sdb1 1000 500 500 50% /ok\n");
        assert_eq!(probe.disks.len(), 1);
        assert_eq!(probe.disks[0].mount, "/ok");
    }

    #[test]
    fn percent_rounding_saturates_and_keeps_none_absent() {
        assert_eq!(round_percent(Some(41.7)), Some(42));
        assert_eq!(round_percent(Some(-3.0)), Some(0));
        assert_eq!(round_percent(Some(140.0)), Some(100));
        // 没有数就是没有数：折成 0 会变成"这台很空闲"的假象
        assert_eq!(round_percent(None), None);
    }

    /// 主路径的磁盘：`statvfs` 的块数和 `df -Pk` 的 1024-block 描述的是同一块盘，
    /// 两条路径必须给出**一模一样**的数字。差一个点都会被用户抓住 —— 他敲 `df`
    /// 看到的和 ells 画的不该是两套算术。
    #[test]
    fn statvfs_and_df_agree_on_the_same_filesystem() {
        let from_df = Probe::parse("ellsm1\n/dev/sda1 1000 880 120 88% /data\n")
            .disks
            .into_iter()
            .next()
            .expect("df 那一行该认领到");
        let stats = FsStats {
            block_size: 1024,
            fragment_size: 1024,
            blocks: 1000,
            blocks_free: 120,
            blocks_avail: 120,
        };
        let from_statvfs =
            disk_from_fs_stats("/dev/sda1".to_string(), "/data".to_string(), &stats).expect("有数");
        assert_eq!(from_df, from_statvfs, "两条路径算出的是同一件事");
    }

    /// 真实盘大多是 4K 块，而 `df -P` 报的是 1024-block：换算要落在 used_kb/total_kb
    /// 上（界面那格显示 "896 MiB/1.0 GiB" 靠它），百分比则跟 df 一样只看块数比例。
    #[test]
    fn statvfs_percent_is_df_ceiling_and_kb_are_rescaled() {
        // 1 GiB 的盘，用掉 896 MiB、非特权可用 64 MiB → df: 917504/1048576 KiB, 94%
        let stats = FsStats {
            block_size: 4096,
            fragment_size: 4096,
            blocks: 262144,
            blocks_free: 32768,
            blocks_avail: 16384,
        };
        let d = disk_from_fs_stats("/dev/sdb1".to_string(), "/data".to_string(), &stats).unwrap();
        assert_eq!(d.used_percent, 94, "向上取整，和 df 同式");
        assert_eq!((d.used_kb, d.total_kb), (917504, 1048576));
    }

    /// 有些实现（以及某些 FUSE 之外的怪东西）把 f_frsize 留 0，只有 f_bsize 有值。
    #[test]
    fn statvfs_falls_back_to_block_size() {
        let stats = FsStats {
            block_size: 1024,
            fragment_size: 0,
            blocks: 1000,
            blocks_free: 100,
            blocks_avail: 100,
        };
        let d = disk_from_fs_stats("x".to_string(), "/y".to_string(), &stats).unwrap();
        assert_eq!((d.used_percent, d.used_kb, d.total_kb), (90, 900, 1000));
        // 两个尺寸都是 0 就没法换算，宁可不画这一格
        let zero = FsStats { block_size: 0, fragment_size: 0, blocks: 1000, blocks_free: 0, blocks_avail: 0 };
        assert_eq!(disk_from_fs_stats("x".to_string(), "/y".to_string(), &zero), None);
    }

    /// 总块数为 0（某些 fuse、没刷掉的卸载点）算使用率是 0/0，和 df 路径同一态度。
    #[test]
    fn statvfs_skips_empty_and_full_weirdness() {
        let empty = FsStats { block_size: 512, fragment_size: 512, blocks: 0, blocks_free: 0, blocks_avail: 0 };
        assert_eq!(disk_from_fs_stats("x".to_string(), "/y".to_string(), &empty), None);
        // 报出 used > 总块数的怪内核：百分比夹在 100，不画 130%
        let odd = FsStats { block_size: 1024, fragment_size: 1024, blocks: 100, blocks_free: 0, blocks_avail: 0 };
        assert_eq!(disk_from_fs_stats("x".to_string(), "/y".to_string(), &odd).map(|d| d.used_percent), Some(100));
    }

    /// 一台 Ubuntu 的真实 `/proc/mounts`：伪文件系统、网络盘、snap 的只读盘、
    /// bind 重复挂载和 docker 的 overlay 全在里面。
    const MOUNTS: &str = concat!(
        "proc /proc proc rw,nosuid,nodev,noexec,relatime 0 0\n",
        "sysfs /sys sysfs rw,nosuid,nodev,noexec,relatime 0 0\n",
        "devtmpfs /dev devtmpfs rw,nosuid,relatime 0 0\n",
        "tmpfs /run tmpfs rw,nosuid,nodev,mode=755 0 0\n",
        "/dev/sda1 / ext4 rw,relatime,errors=remount-ro 0 1\n",
        "/dev/sdb1 /data xfs rw,nosuid 0 0\n",
        "/dev/sda1 /home ext4 rw,relatime,bind 0 0\n",
        "server:/export /mnt/nfs nfs4 rw,relatime 0 0\n",
        "//10.0.0.5/share /mnt/smb cifs rw 0 0\n",
        "sshfs#host:/ /mnt/remote fuse.sshfs rw 0 0\n",
        "overlay /var/lib/docker/overlay2/m/merged overlay rw 0 0\n",
        "/dev/loop0 /snap/core20/1403 squashfs ro 0 0\n",
        "/dev/sr0 /media/cdrom iso9660 ro 0 0\n",
        "ramfs /mnt/ram ramfs rw 0 0\n",
    );

    /// 挑哪些盘去 statvfs 的判断标准只有一个：**问了不会出事**。nfs/cifs/fuse 一律
    /// 不碰（一次卡死的 statvfs 会把整条 SFTP 会话拖住，连传输面板一起停），
    /// tmpfs、snap、光驱、ramfs 这些伪盘问了也只是让那一格永远 100%。
    #[test]
    fn mount_candidates_keep_only_local_real_disks() {
        let got: Vec<(String, String)> = mount_candidates(MOUNTS)
            .into_iter()
            .map(|c| (c.device, c.mount))
            .collect();
        assert_eq!(
            got,
            vec![
                ("/dev/sda1".to_string(), "/".to_string()),
                ("/dev/sdb1".to_string(), "/data".to_string()),
                ("overlay".to_string(), "/var/lib/docker/overlay2/m/merged".to_string()),
            ]
        );
    }

    /// 同一块盘 bind 到两处只问一次；挂载点必须是绝对路径，否则 statvfs 打不通
    /// （`/proc/mounts` 里偶尔能看到相对路径的怪行，某些 fuse 实现会那么写）。
    #[test]
    fn mount_candidates_dedupe_by_device_and_require_absolute_paths() {
        let text = concat!(
            "/dev/sda1 / ext4 rw 0 0\n",
            "/dev/sda1 /srv/data ext4 rw,bind 0 0\n",
            "/dev/sdd1 relative/mnt ext4 rw 0 0\n",
            "/dev/sdc1 /logs ext4 rw 0 0\n",
        );
        let candidates = mount_candidates(text);
        let mounts: Vec<String> = candidates.iter().map(|c| c.mount.clone()).collect();
        assert_eq!(mounts, vec!["/", "/logs"]);
        assert_eq!(candidates[0].aliases, vec!["/srv/data".to_string()]);
    }

    /// `df` 会把同一设备的每个挂载点各写一行：原来底栏会出现两个 `/`-同一块盘的
    /// 条目。现在只留一行，其余挂载点进别名。
    #[test]
    fn df_rows_on_the_same_device_collapse_into_one_with_aliases() {
        let text = concat!(
            "Filesystem 1024-blocks Used Available Capacity Mounted on\n",
            "/dev/sda1 1000 880 120 88% /\n",
            "/dev/sda1 1000 880 120 88% /srv/data\n",
            "/dev/sdb1 2000 100 1900 5% /logs\n",
        );
        let disks = disks_from_df(text);
        assert_eq!(disks.len(), 2);
        assert_eq!(disks[0].mount, "/");
        assert_eq!(disks[0].aliases, vec!["/srv/data".to_string()]);
        assert_eq!(disks[1].mount, "/logs");
        assert!(disks[1].aliases.is_empty());
    }

    /// docker 的 overlay 是宿主盘的另一行：容量一致、路径又在宿主挂载点下面时
    /// 并成一行，其余 overlay 挂载点跟着进别名 —— 面板里不该一块盘出现两次。
    #[test]
    fn overlay_rows_fold_into_the_local_disk_they_live_on() {
        let text = concat!(
            "Filesystem 1024-blocks Used Available Capacity Mounted on\n",
            "/dev/sda1 1000 880 120 88% /\n",
            "overlay 1000 880 120 88% /var/lib/docker/overlay2/a/merged\n",
            "overlay 1000 880 120 88% /var/lib/docker/overlay2/b/merged\n",
        );
        let disks = disks_from_df(text);
        assert_eq!(disks.len(), 1, "{disks:?}");
        assert_eq!(disks[0].mount, "/");
        assert_eq!(
            disks[0].aliases,
            vec![
                "/var/lib/docker/overlay2/a/merged".to_string(),
                "/var/lib/docker/overlay2/b/merged".to_string(),
            ]
        );
    }

    /// 容器里 `/proc/mounts` 只有 overlay、没有本地盘：这一行必须留着，
    /// 否则磁盘那一格会从有数变成空的。
    #[test]
    fn overlay_stays_when_it_is_the_only_disk() {
        let text = concat!(
            "Filesystem 1024-blocks Used Available Capacity Mounted on\n",
            "overlay 1000 880 120 88% /\n",
        );
        let disks = disks_from_df(text);
        assert_eq!(disks.len(), 1);
        assert_eq!((disks[0].mount.as_str(), disks[0].used_percent), ("/", 88));
    }

    /// overlay 底下若是单独一块盘（`/var/lib/docker` 自己挂了块盘），并到那块盘上，
    /// 不能按"最长前缀"以外的理由算到 `/` 头上。
    #[test]
    fn overlay_joins_the_innermost_mount_with_the_same_capacity() {
        let text = concat!(
            "Filesystem 1024-blocks Used Available Capacity Mounted on\n",
            "/dev/sda1 1000 100 900 10% /\n",
            "/dev/sdb1 2000 1800 200 90% /var/lib/docker\n",
            "overlay 2000 1800 200 90% /var/lib/docker/overlay2/x/merged\n",
        );
        let disks = disks_from_df(text);
        assert_eq!(
            disks.iter().map(|d| d.mount.as_str()).collect::<Vec<_>>(),
            vec!["/var/lib/docker", "/"]
        );
        assert_eq!(disks[0].aliases, vec!["/var/lib/docker/overlay2/x/merged".to_string()]);
        assert!(disks[1].aliases.is_empty());
    }

    /// 一次 statvfs 是一个往返，第 20 块盘不会让那一格更有用。
    #[test]
    fn mount_candidates_are_capped() {
        let text: String = (1..=40)
            .map(|i| format!("/dev/sd{i} /mnt/sd{i} ext4 rw 0 0\n"))
            .collect();
        assert_eq!(mount_candidates(&text).len(), MAX_MOUNT_CANDIDATES);
    }

    /// 内核把挂载点名里的空格写成 `\040`（三位八进制）。解错了就得到一个不存在的
    /// 路径，那块盘从那一格里彻底消失。
    #[test]
    fn mount_names_are_unescaped() {
        let text = concat!(
            "/dev/sda1 /data/my\\040disk ext4 rw 0 0\n",
            "/dev/sdb1 /中文/名字 ext4 rw 0 0\n",
            "/dev/sdc1 /weird\\134name ext4 rw 0 0\n",
        );
        let mounts: Vec<String> = mount_candidates(text)
            .into_iter()
            .map(|c| c.mount)
            .collect();
        assert_eq!(mounts, vec!["/data/my disk", "/中文/名字", "/weird\\name"]);
    }

    /// 混合路径的核心规则：exec 只补 SFTP 没给到的那一格。
    ///
    /// 尤其不能覆盖 CPU —— 那一格是两次快照做差，混进另一个来源、另一个时刻的
    /// 基线，画出来的就是一条没有意义的斜线。
    #[test]
    fn fill_gaps_only_fills_what_is_missing() {
        let mut sftp = Probe {
            alive: true,
            cpu: Some(CpuSample { total: 1000, idle: 800 }),
            mem: None,
            load: None,
            disks: vec![],
        };
        let exec = Probe::parse(concat!(
            "ellsm1\n",
            "cpu  9999 0 9999 9999 9999 0 0 0\n",
            "MemTotal: 1000 kB\n",
            "MemAvailable: 250 kB\n",
            "/dev/sda1 1000 880 120 88% /data\n",
        ));
        sftp.fill_gaps(&exec);
        assert_eq!(sftp.cpu, Some(CpuSample { total: 1000, idle: 800 }), "SFTP 的基线不许被盖掉");
        assert_eq!(sftp.mem.map(|m| (m.total_kb, m.avail_kb)), Some((1000, 250)));
        assert_eq!(sftp.worst_disk().map(|d| d.mount.as_str()), Some("/data"));
        assert!(sftp.has_data());
        // 全都有数的一轮不该被另一次采集改动
        let mut full = sftp.clone();
        full.fill_gaps(&Probe::parse("ellsm1\nMemTotal: 7 kB\n"));
        assert_eq!(full, sftp);
    }

    /// 拆成独立解析器之后，`/proc` 那份文本不能再被 `df` 的列序误认领
    /// （`mem` 那行有三个空格分隔的列，恰好是最容易被当成 df 的形状）。
    #[test]
    fn proc_text_does_not_become_disks() {
        let probe = Probe::parse(concat!(
            "ellsm1\n",
            "MemTotal: 16258304 kB\n",
            "MemAvailable: 9452112 kB\n",
            "HugePages_Total: 0\n",
            "cpu  100 0 50 800 20 0 0 3 0 0\n",
        ));
        assert!(probe.disks.is_empty(), "实际 {:?}", probe.disks);
        assert!(probe.cpu.is_some() && probe.mem.is_some());
    }

    /// 到普查点了：哪怕缓存里已经有跟单的盘，也要重排一次"谁最满"。
    ///
    /// 缓存那个数已经是最多 60 秒前的实测，而用户问的是"现在哪块盘最吃紧" ——
    /// 省下的那 8 次往返不能拿这个问题的答案来换。
    #[test]
    fn the_survey_point_always_re_ranks_the_mounts() {
        assert_eq!(
            plan_disks(true, Some("/data"), Some(true)),
            DiskPlan::Survey,
            "到点就该重排，不能抱着旧的那块盘不放"
        );
    }

    /// 中间那些轮只对缓存里那块问一次 —— 这就是方案 B 省下来的东西。
    #[test]
    fn a_middle_round_follows_the_cached_mount_only() {
        assert_eq!(
            plan_disks(false, Some("/data"), Some(true)),
            DiskPlan::Follow("/data".to_string()),
            "跟单轮只问最满那一块"
        );
        // 第一次普查刚建好缓存、还没试过扩展态度时也照跟（Some(true) 不是必要条件）。
        assert_eq!(
            plan_disks(false, Some("/data"), None),
            DiskPlan::Follow("/data".to_string())
        );
    }

    /// 这台没有 `statvfs@openssh.com`：跟单轮一个请求都不发。
    ///
    /// 不拦住的话，`gather` 那边会看到"要磁盘却没问到"，于是每 5 秒补一条一次性 `df` ——
    /// 每 5 秒 fork 一个 shell 正是这套 SFTP 主路径要避免的东西。
    /// 普查轮同样 `Skip`：既然知道问不动，那 8 次必败的 `fs_info` 也省了，
    /// 磁盘那一格由 60 秒一次的 `df` 兜底填。
    #[test]
    fn a_machine_without_the_extension_asks_nothing() {
        assert_eq!(
            plan_disks(false, Some("/data"), Some(false)),
            DiskPlan::Skip,
            "跟单轮绝不能退化成每 5 秒一条 df"
        );
        assert_eq!(
            plan_disks(true, None, Some(false)),
            DiskPlan::Skip,
            "明知问不动就别再撞那 8 次往返"
        );
    }

    /// 上一块盘问不到了（已经卸载 / 权限变了）：缓存交回普查，下一轮自愈。
    ///
    /// 这条是"缓存不能变成死循环"的关键 —— 如果这里返回 Skip，那一格会永远停在
    /// 一块已经不存在的挂载点上，而 60 秒的普查点又被 `disk_rounds` 数着，看着像坏了。
    #[test]
    fn a_lost_mount_falls_back_to_a_survey() {
        assert_eq!(
            plan_disks(false, None, Some(true)),
            DiskPlan::Survey,
            "没得跟就重查，下一轮重新决定跟谁"
        );
    }

    /// 连上的第一轮：既没到点（其实到了，倒计时默认 0）、也没缓存、也没试过扩展 ——
    /// 无论如何都得先普查一次，否则磁盘那一格永远空着。
    #[test]
    fn the_very_first_round_surveys() {
        assert_eq!(plan_disks(true, None, None), DiskPlan::Survey);
        assert_eq!(plan_disks(false, None, None), DiskPlan::Survey);
    }

    /// GNU/BSD 的无表头格式：PID 在左，百分比从右边认，命令名允许带空格。
    #[test]
    fn processes_are_ranked_from_the_headerless_format() {
        let text = concat!(
            "  1 systemd 0.0 0.1\n",
            " 42 postgres: writer 12.5 3.4\n",
            " 77 ffmpeg 88.0 9.5\n",
            " 99 some-daemon 0.2 1.0\n",
        );
        let by_cpu = parse_processes(text, ProcSort::Cpu, 10);
        assert_eq!(
            by_cpu.iter().map(|p| p.pid).collect::<Vec<_>>(),
            vec![77, 42, 99, 1]
        );
        assert_eq!(by_cpu[1].name, "postgres: writer");
        assert!((by_cpu[0].cpu - 88.0).abs() < f32::EPSILON);
        let by_mem = parse_processes(text, ProcSort::Mem, 10);
        assert_eq!(by_mem[0].pid, 77);
        assert_eq!(by_mem[1].pid, 42);
    }

    /// `ps aux` 多一列 USER，进程名在 COMMAND 那一段（可以带空格）；表头必须跳过。
    #[test]
    fn processes_are_claimed_from_ps_aux() {
        let text = concat!(
            "USER       PID %CPU %MEM    VSZ   RSS TTY      STAT START   TIME COMMAND\n",
            "root         1  0.0  0.1 167332 11208 ?        Ss   Oct01   0:03 /sbin/init\n",
            "www-data  1201 34.5  2.8 500000 90000 ?        S    10:00   1:20 nginx: worker process\n",
        );
        let procs = parse_processes(text, ProcSort::Cpu, 10);
        assert_eq!(procs.len(), 2, "表头不该被当成进程：{:?}", procs);
        assert_eq!(procs[0].pid, 1201);
        assert_eq!(procs[0].name, "nginx: worker process");
        assert_eq!(procs[1].name, "/sbin/init");
    }

    /// 欢迎语、配置里的注释、数字对不上的行都不能进排行。
    #[test]
    fn process_noise_is_dropped() {
        let text = concat!(
            "Welcome to production-server!\n",
            "# this is a comment in someone's rc file\n",
            "abc def 1.0 2.0\n",
            "-5 bad 1.0 2.0\n",
            "12 broken nope 2.0\n",
            "13 broken 1.0 nope\n",
            "14 good 3.0 4.0\n",
        );
        let procs = parse_processes(text, ProcSort::Cpu, 10);
        assert_eq!(procs.len(), 1, "实际 {:?}", procs);
        assert_eq!((procs[0].pid, procs[0].name.as_str()), (14, "good"));
    }

    /// 同一个 PID 出现两次只留一行；上限要生效。
    #[test]
    fn processes_dedupe_and_truncate() {
        let text = concat!(
            "1 a 1.0 1.0\n",
            "1 a 1.0 1.0\n",
            "2 b 2.0 2.0\n",
            "3 c 3.0 3.0\n",
        );
        let procs = parse_processes(text, ProcSort::Cpu, 2);
        assert_eq!(procs.len(), 2);
        assert_eq!(procs.iter().map(|p| p.pid).collect::<Vec<_>>(), vec![3, 2]);
    }

    /// 多核上 `ps` 的 CPU% 可以超过 100，这是真实占用，不该被夹成 100。
    #[test]
    fn cpu_above_one_hundred_is_kept() {
        let procs = parse_processes("9 hog 350.0 5.0\n", ProcSort::Cpu, 5);
        assert_eq!(procs[0].cpu, 350.0);
    }

    /// `ps -eo pid=,%cpu=,%mem=,args=` 把完整命令行放最后（procps 才不会截断），
    /// java/node/python 这类进程要从命令行里认出具体跑的是哪个包。
    #[test]
    fn command_lines_are_ranked_and_runtime_names_say_what_is_running() {
        let text = concat!(
            "  101  8.0 1.5 /usr/bin/java -Xmx2g -cp /opt/lib/* com.acme.BillingServer --port 8080\n",
            "  102 42.0 6.0 /usr/lib/jvm/java-17/bin/java -jar /opt/order-service/app.jar --spring.profiles.active=prod\n",
            "  103 30.0 4.0 node --max-old-space-size=4096 /usr/lib/node_modules/pm2/lib/binaries/Node.js start\n",
            "  104 20.0 2.0 /usr/bin/python3 -u -m uvicorn app.main:app --host 0.0.0.0\n",
            "  105 10.0 1.0 /usr/bin/python3 /home/app/venv/bin/gunicorn -w 4\n",
            "  106  1.0 0.5 /lib/systemd/systemd --switched-root --system\n",
            "  107  0.5 0.2 sshd: root@pts/0\n",
            "  108  3.0 0.4 node /var/www/shop/server.js\n",
        );
        let procs = parse_processes(text, ProcSort::Cpu, 20);
        let name = |pid: u32| {
            procs
                .iter()
                .find(|p| p.pid == pid)
                .unwrap_or_else(|| panic!("缺少 PID {pid}：{procs:?}"))
                .name
                .as_str()
        };
        assert_eq!(name(101), "java com.acme.BillingServer");
        assert_eq!(name(102), "java order-service/app.jar");
        assert_eq!(name(103), "node pm2/Node.js");
        assert_eq!(name(104), "python3 -m uvicorn");
        assert_eq!(name(105), "python3 gunicorn");
        assert_eq!(name(106), "systemd");
        assert_eq!(name(107), "sshd: root@pts/0", "ssh 会话标题原样保留");
        assert_eq!(name(108), "node shop/server.js");
        assert_eq!(
            procs.iter().map(|p| p.pid).take(3).collect::<Vec<_>>(),
            vec![102, 103, 104],
            "仍然按 CPU 降序"
        );
    }

    /// 非 C locale 下 `ps` 会吐小数逗号（`12,5`）：以前整行被当成坏行丢掉，
    /// 整台机器看起来就像"没有返回进程列表"。现在逗号小数照常认。
    #[test]
    fn comma_decimal_percentages_are_accepted() {
        let text = concat!(
            " 42 postgres 12,5 3,4\n",
            " 7 55,0 2,5 /usr/bin/java -jar /srv/billing/service.jar\n",
            " 9 node /srv/front/server.js 7,5 1,25\n",
        );
        let procs = parse_processes(text, ProcSort::Cpu, 10);
        assert_eq!(procs.iter().map(|p| p.pid).collect::<Vec<_>>(), vec![7, 42, 9]);
        assert!((procs[0].cpu - 55.0).abs() < f32::EPSILON);
        assert!((procs[0].mem - 2.5).abs() < f32::EPSILON);
        assert!((procs[1].cpu - 12.5).abs() < f32::EPSILON);
        assert!((procs[1].mem - 3.4).abs() < f32::EPSILON);
        assert_eq!(procs[0].name, "java billing/service.jar");
        assert_eq!(procs[2].name, "node front/server.js");
        assert!((procs[2].cpu - 7.5).abs() < f32::EPSILON);
    }

    /// BusyBox 没有 `%cpu/%mem`：退回 `pid,args` 后补两列 0 的输出也要能列出来，
    /// 不能因为百分比列缺失就报"没有返回进程列表"。
    #[test]
    fn busybox_rows_without_percentages_still_list_processes() {
        let text = concat!(
            "    1 {init(Ubuntu-20.} /init 0.0 0.0\n",
            "    5 {init} plan9 --control-socket 6 --log-truncate 0.0 0.0\n",
            " 9768 ./buildserver --path /root/app 0.0 0.0\n",
        );
        let procs = parse_processes(text, ProcSort::Cpu, 10);
        let names: Vec<&str> = procs.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["/init", "plan9", "buildserver"]);
        assert!(procs.iter().all(|p| p.cpu == 0.0 && p.mem == 0.0));
    }

    /// 其它解释器/壳脚本也只改写认得的，不把 `/sbin/init` 这样的原样名改短。
    #[test]
    fn only_known_runtimes_get_their_command_line_shortened() {
        assert_eq!(readable_process_name("java -jar /opt/app.jar"), "java app.jar");
        assert_eq!(readable_process_name("python /opt/worker.py"), "python worker.py");
        assert_eq!(readable_process_name("python3 -c print(1)"), "python3 -c");
        assert_eq!(readable_process_name("bash /opt/app/run.sh"), "bash app/run.sh");
        assert_eq!(readable_process_name("bash -c sleep 30"), "bash -c");
        assert_eq!(readable_process_name("node -e console.log(1)"), "node -e");
        assert_eq!(readable_process_name("perl /usr/local/bin/backup.pl"), "perl backup.pl");
        assert_eq!(readable_process_name("/sbin/init"), "/sbin/init");
        assert_eq!(readable_process_name("postgres: writer"), "postgres: writer");
        assert_eq!(readable_process_name("nginx: worker process"), "nginx: worker process");
    }
}
