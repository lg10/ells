//! 主机密钥信任：TOFU（第一次见到才记录）+ known_hosts 校验 + 变更告警。
//!
//! 记录写在 `~/.ells/known_hosts`（OpenSSH 兼容格式，可直接被 `ssh` 读取），
//! 并只读地参考 `~/.ssh/known_hosts`：用户已经用 OpenSSH 信任过的机器
//! 不会在 ells 里再问一次。`~/.ssh/known_hosts` 永不被 ells 修改。

use ells_lang::{t, tf};
use std::path::{Path, PathBuf};

use russh::keys::{HashAlg, PublicKey};
use tokio::sync::{mpsc, oneshot};

/// 一次主机密钥决策请求，由 UI 回答（true=接受并记录）。
pub struct HostKeyPrompt {
    pub host: String,
    pub port: u16,
    /// 如 `ssh-ed25519`
    pub algorithm: String,
    /// 如 `SHA256:AbC…`（OpenSSH 同款）
    pub fingerprint: String,
    pub trust: KeyTrust,
    pub responder: oneshot::Sender<bool>,
}

// responder 不可 Debug：手工实现，保证 AppEvent 仍能 derive(Debug)
impl std::fmt::Debug for HostKeyPrompt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostKeyPrompt")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("algorithm", &self.algorithm)
            .field("fingerprint", &self.fingerprint)
            .field("trust", &self.trust)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyTrust {
    /// 没有任何记录：首次连接（TOFU 询问）
    Unknown,
    /// 与记录一致：直接放行
    Matched,
    /// 记录里是另一把密钥：可能是服务器重装，也可能是中间人
    Changed,
}

/// 主机密钥策略：默认沿用 TOFU + `-y` 只放行首次；显式开关给调用方自托管的回环端点用。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HostKeyMode {
    /// 默认（与 0.3.3 相同）：`-y` 只自动接受首次记录，密钥变更仍走询问/拒绝。
    #[default]
    Record,
    /// 首次和密钥变更都自动接受并覆盖写回 known_hosts（只应用于可信回环端点）。
    AcceptNew,
    /// 只接受与记录一致的密钥；首次与变更都直接拒绝，不询问也不写入。
    Reject,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModeAction {
    Allow,
    AcceptAndRecord,
    Reject,
    Normal,
}

fn action_for(mode: HostKeyMode, trust: KeyTrust) -> ModeAction {
    if trust == KeyTrust::Matched {
        return ModeAction::Allow;
    }
    match mode {
        HostKeyMode::Record => ModeAction::Normal,
        HostKeyMode::AcceptNew => ModeAction::AcceptAndRecord,
        HostKeyMode::Reject => ModeAction::Reject,
    }
}

/// 连接期共享的主机密钥策略。
#[derive(Clone)]
pub struct HostKeyPolicy {
    prompts: mpsc::UnboundedSender<HostKeyPrompt>,
    /// 待确认时问谁：界面弹窗、终端一问，还是根本没法问。
    ask: Ask,
    accept_new: bool,
    trust_all: bool,
    mode: HostKeyMode,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ask {
    /// TUI：把问题发到事件环上的弹窗通道。
    Channel,
    /// 无头 CLI：直接在终端上问一句 y/N（stdin 是 tty 时才可能）。
    Terminal,
    /// 管道里跑、没人能回答：只能拒绝，并在日志里说清原因。
    Never,
}

impl HostKeyPolicy {
    pub fn new(prompts: mpsc::UnboundedSender<HostKeyPrompt>, accept_new: bool) -> Self {
        Self {
            prompts,
            ask: Ask::Channel,
            accept_new,
            trust_all: false,
            mode: HostKeyMode::Record,
        }
    }

    /// 无头 CLI 用：`accept_new`（`-y`）时首次见到直接记录，否则在终端问一句。
    /// stdin 不是 tty（脚本里跑、输出被重定向）就绝不开口——那会读走用户的管道数据。
    pub fn headless(accept_new: bool) -> Self {
        Self {
            prompts: mpsc::unbounded_channel().0,
            ask: if std::io::IsTerminal::is_terminal(&std::io::stdin()) {
                Ask::Terminal
            } else {
                Ask::Never
            },
            accept_new,
            trust_all: false,
            mode: HostKeyMode::Record,
        }
    }

    /// 全部放行：既不询问也不落盘。仅供冒烟测试连接本地 fake_sshd 使用。
    pub fn trust_all() -> Self {
        Self {
            prompts: mpsc::unbounded_channel().0,
            ask: Ask::Never,
            accept_new: false,
            trust_all: true,
            mode: HostKeyMode::Record,
        }
    }

    pub fn with_mode(mut self, mode: HostKeyMode) -> Self {
        self.mode = mode;
        self
    }

    /// 校验一把服务器密钥；必要时向 UI 发问并等待回答。
    pub async fn verify(&self, host: &str, port: u16, key: &PublicKey) -> bool {
        if self.trust_all {
            return true;
        }
        let trust = evaluate(host, port, key);
        match action_for(self.mode, trust) {
            ModeAction::Allow => return true,
            ModeAction::Reject => {
                tracing::warn!(
                    host,
                    port,
                    trust = ?trust,
                    "主机密钥策略为 reject，拒绝未记录或已变更的密钥"
                );
                return false;
            }
            ModeAction::AcceptAndRecord => {
                let result = if trust == KeyTrust::Changed {
                    replace(host, port, key)
                } else {
                    record(host, port, key)
                };
                if let Err(err) = result {
                    tracing::warn!(%err, "写入 known_hosts 失败");
                }
                return true;
            }
            ModeAction::Normal => {}
        }
        if trust == KeyTrust::Unknown && self.accept_new {
            if let Err(err) = record(host, port, key) {
                tracing::warn!(%err, "写入 known_hosts 失败");
            }
            return true;
        }
        let fingerprint = key.fingerprint(HashAlg::Sha256).to_string();
        let algorithm = key.algorithm().as_str().to_string();
        let accepted = match self.ask {
            Ask::Terminal => {
                ask_terminal(host, port, &algorithm, &fingerprint, trust).await
            }
            Ask::Never => {
                // 管道里跑、没人能回答：把原因和指纹打到 stderr，用户至少能拿它去核对
                eprintln!(
                    "{}", tf!("拒绝连接 {host}:{port}：{}（{algorithm} {fingerprint}）。\
                     标准输入不是终端，问不了你；确认这台机器可信可加 --yes（只放行首次，密钥变更仍然拒绝）。",
                    if trust == KeyTrust::Changed {
                        t("主机密钥与记录不一致")
                    } else {
                        t("首次见到这台主机")
                    }
                )
                );
                tracing::warn!("无法确认主机密钥（没有界面也没有终端），拒绝连接");
                return false;
            }
            Ask::Channel => {
                let (tx, rx) = oneshot::channel();
                let prompt = HostKeyPrompt {
                    host: host.to_string(),
                    port,
                    algorithm,
                    fingerprint,
                    trust,
                    responder: tx,
                };
                if self.prompts.send(prompt).is_err() {
                    // UI 已退出：宁可断开也不盲信
                    tracing::warn!("没有可用的主机密钥确认界面，拒绝连接");
                    return false;
                }
                rx.await.unwrap_or(false)
            }
        };
        if accepted {
            if let Err(err) = replace(host, port, key) {
                tracing::warn!(%err, "更新 known_hosts 失败");
            }
        }
        accepted
    }
}

/// 终端上的那句 y/N。读的是真实的 stdin，所以放到阻塞线程里，不卡住运行时。
async fn ask_terminal(
    host: &str,
    port: u16,
    algorithm: &str,
    fingerprint: &str,
    trust: KeyTrust,
) -> bool {
    use std::io::{BufRead, Write};
    let changed = trust == KeyTrust::Changed;
    let text = if changed {
        format!(
            "警告：{host}:{port} 的主机密钥与记录不一致（{algorithm} {fingerprint}）。\
             可能是服务器重装，也可能是中间人攻击。\n确认无误后才输入 yes 更新记录 [输入 yes 接受 / 其它拒绝]：",
        )
    } else {
        format!(
            "首次连接 {host}:{port}（{algorithm} {fingerprint}）。\
             请与云控制台或管理员核对指纹。接受并记录？[输入 yes 接受 / 其它拒绝]：",
        )
    };
    let answer = tokio::task::spawn_blocking(move || {
        print!("{text}");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        if std::io::stdin().lock().read_line(&mut line).is_err() {
            return false;
        }
        matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes")
    })
    .await
    .unwrap_or(false);
    if !answer {
        eprintln!("{}", tf!("已拒绝该主机密钥，连接中止。"));
    }
    answer
}

/// ells 自己的 known_hosts 路径。
pub fn our_known_hosts() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".ells").join("known_hosts"))
}

/// 管理界面里的一条记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownEntry {
    /// 主机字段原文（可能是 `a,b` 或 `[host]:2222`），删除时按它精确匹配
    pub hosts: String,
    pub algorithm: String,
    /// `SHA256:…`
    pub fingerprint: String,
    /// 能否被 ells 删除：`~/.ssh/known_hosts` 只读，不是 ells 的东西
    pub writable: bool,
}

/// 列出两个文件里的全部记录（ells 的在前）。解析不出密钥的行不显示——
/// 界面里删不掉的东西只会让人以为功能坏了。
pub fn list_entries() -> Vec<KnownEntry> {
    let ours = our_known_hosts();
    let mut out = Vec::new();
    for path in search_paths() {
        let writable = Some(path.clone()) == ours;
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        for line in text.lines() {
            let Some(record) = parse_line(line) else { continue };
            let Some(key) = record.key else { continue };
            out.push(KnownEntry {
                hosts: record.hosts.to_string(),
                algorithm: record.algorithm,
                fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
                writable,
            });
        }
    }
    out
}

/// 删除 ells 记录里主机字段完全等于 `hosts`、算法相同的那一行。
///
/// 要求 `hosts` 精确相等（而不是"包含该主机"）：`a,b` 这种共享一行有两个主机，
/// 按包含删除会连带删掉别人不想删的那条。
pub fn delete_entry(hosts: &str, algorithm: &str) -> anyhow::Result<()> {
    let path = our_known_hosts().ok_or_else(|| anyhow::anyhow!("{}", tf!("无法定位用户主目录")))?;
    delete_entry_at(&path, hosts, algorithm)
}

fn delete_entry_at(path: &Path, hosts: &str, algorithm: &str) -> anyhow::Result<()> {
    if !path.exists() {
        return Ok(());
    }
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let kept: String = text
        .lines()
        .filter(|l| match parse_line(l) {
            Some(record) => !(record.hosts == hosts && record.algorithm == algorithm),
            None => true,
        })
        .map(|l| format!("{l}\n"))
        .collect();
    write_secret_file(path, kept.as_bytes())
}

/// 查询顺序：ells 的记录优先，其次 OpenSSH 的（只读）。
fn search_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(p) = our_known_hosts() {
        paths.push(p);
    }
    if let Some(home) = dirs::home_dir() {
        paths.push(home.join(".ssh").join("known_hosts"));
    }
    paths
}

/// 在 known_hosts 里查这把密钥的状态。
pub fn evaluate(host: &str, port: u16, key: &PublicKey) -> KeyTrust {
    evaluate_in(&search_paths(), host, port, key)
}

/// 只比较**同算法**的记录：一台服务器通常同时记有 ed25519/rsa/ecdsa 多把密钥，
/// 若按"任意记录不同"判定，服务器只是换了 offered 算法就会误报成中间人告警。
fn evaluate_in(paths: &[PathBuf], host: &str, port: u16, key: &PublicKey) -> KeyTrust {
    let host_port = host_prefix(host, port);
    let algorithm = key.algorithm().as_str().to_string();
    let mut changed = false;
    for path in paths {
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        for line in text.lines() {
            let Some(record) = parse_line(line) else { continue };
            if !record.matches(&host_port) || record.algorithm != algorithm {
                continue;
            }
            match &record.key {
                Some(k) if same_material(k, key) => return KeyTrust::Matched,
                // 密钥本体解析不出来（未知算法/坏 base64）：保守当作不一致，
                // 结果是弹确认框而不是盲信。
                _ => changed = true,
            }
        }
    }
    if changed { KeyTrust::Changed } else { KeyTrust::Unknown }
}

/// 只比密钥本体：`PublicKey` 的相等还包含注释字段，而注释在"服务器送来的键"
/// （空注释）与"从 known_hosts 解析的键"（可能带注释）之间天然不同，直接 `==` 会漏判。
fn same_material(a: &PublicKey, b: &PublicKey) -> bool {
    match (a.to_openssh(), b.to_openssh()) {
        (Ok(x), Ok(y)) => blob(&x) == blob(&y),
        _ => false,
    }
}

/// OpenSSH 公钥行的第二段（base64 本体）。
fn blob(line: &str) -> &str {
    line.split_whitespace().nth(1).unwrap_or("")
}

/// 一条 known_hosts 记录：主机字段（逗号分隔的多个模式）+ 算法 + 公钥本体。
struct Record<'a> {
    hosts: &'a str,
    algorithm: String,
    key: Option<PublicKey>,
}

impl Record<'_> {
    fn matches(&self, host_port: &str) -> bool {
        // 哈希主机条目（`|1|…`）无法在此比对（需要 HMAC-SHA1），按"无记录"处理：
        // 最多多问一次指纹，不会盲信。
        self.hosts.split(',').any(|h| h == host_port)
    }
}

/// 拆一行 known_hosts。选项前缀（`@cert-authority`、`no-pty` 之类）通过
/// "定位算法名 token"来跳过；认不出算法名的行返回 None（当作无法解析，忽略该行而不是整个文件）。
fn parse_line(line: &str) -> Option<Record<'_>> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    let pos = tokens.iter().position(|t| is_algorithm_token(t))?;
    if pos == 0 || tokens.len() <= pos + 1 {
        return None;
    }
    let algorithm = tokens[pos].to_string();
    let key = russh::keys::parse_public_key_base64(tokens[pos + 1]).ok();
    Some(Record { hosts: tokens[pos - 1], algorithm, key })
}

fn is_algorithm_token(token: &str) -> bool {
    token.starts_with("ssh-") || token.starts_with("ecdsa-") || token.starts_with("sk-")
}

/// 追加一条记录（`~/.ells/known_hosts`，权限 0600）。
pub fn record(host: &str, port: u16, key: &PublicKey) -> anyhow::Result<()> {
    let path = our_known_hosts().ok_or_else(|| anyhow::anyhow!("{}", tf!("无法定位用户主目录")))?;
    record_at(&path, host, port, key)
}

fn record_at(path: &Path, host: &str, port: u16, key: &PublicKey) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let line = format!("{} {}\n", host_prefix(host, port), key.to_openssh()?);
    append_line(path, line.as_bytes())
}

/// 记录新密钥，并删除同一 host:port 的旧密钥行（用户确认"确实换了"）。
pub fn replace(host: &str, port: u16, key: &PublicKey) -> anyhow::Result<()> {
    let path = our_known_hosts().ok_or_else(|| anyhow::anyhow!("{}", tf!("无法定位用户主目录")))?;
    replace_at(&path, host, port, key)
}

fn replace_at(path: &Path, host: &str, port: u16, key: &PublicKey) -> anyhow::Result<()> {
    drop_host_lines_at(path, &host_prefix(host, port), key.algorithm().as_str())?;
    record_at(path, host, port, key)
}

/// 删除该主机前缀下**同算法**的记录行；其他算法的记录（ed25519/rsa 并存）保留。
fn drop_host_lines_at(path: &Path, prefix: &str, algorithm: &str) -> anyhow::Result<()> {
    if !path.exists() {
        return Ok(());
    }
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let kept: String = text
        .lines()
        .filter(|l| match parse_line(l) {
            Some(record) => !(record.matches(prefix) && record.algorithm == algorithm),
            // 解析不出来的行原样保留：不因为一次替换弄丢用户手写的内容
            None => true,
        })
        .map(|l| format!("{l}\n"))
        .collect();
    write_secret_file(path, kept.as_bytes())
}

/// OpenSSH 的写法：默认端口不带端口号，其余用 `[host]:port`。
fn host_prefix(host: &str, port: u16) -> String {
    if port == 22 {
        host.to_string()
    } else {
        format!("[{host}]:{port}")
    }
}

fn append_line(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let mut out = std::fs::read(path).unwrap_or_default();
    if !out.is_empty() && out.last() != Some(&b'\n') {
        out.push(b'\n');
    }
    out.extend_from_slice(bytes);
    write_secret_file(path, &out)
}

fn write_secret_file(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    crate::secure_fs::write_atomic(path, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use russh::keys::PrivateKey;

    fn sample_key(seed: u8) -> PublicKey {
        use russh::keys::ssh_key::private::{Ed25519Keypair, KeypairData};
        let mut seed_bytes = [7u8; 32];
        seed_bytes[0] = seed;
        let keypair = Ed25519Keypair::from_seed(&seed_bytes);
        PrivateKey::new(KeypairData::Ed25519(keypair), "test")
            .expect("ed25519 key")
            .public_key()
            .clone()
    }

    #[test]
    fn host_prefix_matches_openssh() {
        assert_eq!(host_prefix("example.com", 22), "example.com");
        assert_eq!(host_prefix("example.com", 2222), "[example.com]:2222");
    }

    #[test]
    fn evaluate_reports_unknown_matched_and_changed() {
        let dir = std::env::temp_dir().join(format!("ells-known-hosts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("known_hosts");
        let key = sample_key(1);
        let other = sample_key(2);

        record_at(&path, "h1", 2200, &key).unwrap();
        let paths = vec![path.clone()];
        assert_eq!(evaluate_in(&paths, "h1", 2200, &key), KeyTrust::Matched);
        assert_eq!(evaluate_in(&paths, "h1", 2200, &other), KeyTrust::Changed);
        assert_eq!(evaluate_in(&paths, "h2", 2200, &key), KeyTrust::Unknown);
        // 端口不同的同名主机是另一条记录
        assert_eq!(evaluate_in(&paths, "h1", 22, &key), KeyTrust::Unknown);

        // 确认换密钥后：旧行被替换，新密钥变为 Matched
        replace_at(&path, "h1", 2200, &other).unwrap();
        assert_eq!(evaluate_in(&paths, "h1", 2200, &other), KeyTrust::Matched);
        // 旧密钥再来就是"密钥变更"告警，而不是"首次连接"
        assert_eq!(evaluate_in(&paths, "h1", 2200, &key), KeyTrust::Changed);
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), 1, "旧密钥应被删除: {text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn appends_newline_when_file_lacks_one() {
        let dir = std::env::temp_dir().join(format!("ells-kh-nl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("known_hosts");
        std::fs::write(&path, b"old-entry ssh-ed25519 AAAA").unwrap();
        append_line(&path, b"appended\n").unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 一台机器同时记有别的算法（rsa）不应该变成中间人告警。
    #[test]
    fn other_algorithm_records_do_not_fake_a_change() {
        let dir = std::env::temp_dir().join(format!("ells-kh-algo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("known_hosts");
        std::fs::write(
            &path,
            b"h1 ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABgQDfakefakefake==\n",
        )
        .unwrap();
        let key = sample_key(1);
        let line = format!("h1 {} {}\n", key.algorithm().as_str(), blob(&key.to_openssh().unwrap()));
        std::fs::write(&path, format!("{}{}", std::fs::read_to_string(&path).unwrap(), line))
            .unwrap();
        let paths = vec![path.clone()];
        assert_eq!(evaluate_in(&paths, "h1", 22, &key), KeyTrust::Matched);
        assert_eq!(evaluate_in(&paths, "h9", 22, &key), KeyTrust::Unknown);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 带选项前缀的行（`no-pty`/`cert-authority` 等）也要能认出主机字段。
    #[test]
    fn parse_line_skips_option_markers() {
        let record = parse_line("@cert-authority *.example.com ssh-ed25519 AAAA").unwrap();
        assert_eq!(record.hosts, "*.example.com");
        assert_eq!(record.algorithm, "ssh-ed25519");
        assert!(record.key.is_none());
        assert!(parse_line("# 注释").is_none());
        assert!(parse_line("只有两个字段").is_none());
    }

    /// 管理界面删一行：只删同一主机字段 + 同一算法的那条，共享一行里的别的算法留着。
    #[test]
    fn delete_entry_removes_exactly_one_rule() {
        let dir = std::env::temp_dir().join(format!("ells-kh-del-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("known_hosts");
        record_at(&path, "h1", 22, &sample_key(1)).unwrap();
        record_at(&path, "h2", 22, &sample_key(2)).unwrap();
        let line = format!(
            "h1 {} {}\n",
            "ssh-rsa", "AAAAB3NzaC1yc2EAAAADAQABAAABgQDfake=="
        );
        std::fs::write(&path, format!("{}{}", std::fs::read_to_string(&path).unwrap(), line))
            .unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 3);

        delete_entry_at(&path, "h1", "ssh-ed25519").unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), 2, "只该少一行: {text}");
        assert!(!text.lines().any(|l| l.starts_with("h1 ssh-ed25519")), "h1 的 ed25519 应被删除: {text}");
        // 同主机的 rsa 记录与另一台主机都还在
        assert!(text.contains("h1 ssh-rsa"));
        assert!(text.contains("h2 ssh-ed25519"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn host_key_modes_decide_unknown_and_changed_consistently() {
        use HostKeyMode::*;
        use KeyTrust::*;
        assert_eq!(action_for(Record, Matched), ModeAction::Allow);
        assert_eq!(action_for(Record, Unknown), ModeAction::Normal);
        assert_eq!(action_for(Record, Changed), ModeAction::Normal);
        assert_eq!(action_for(AcceptNew, Matched), ModeAction::Allow);
        assert_eq!(action_for(AcceptNew, Unknown), ModeAction::AcceptAndRecord);
        assert_eq!(action_for(AcceptNew, Changed), ModeAction::AcceptAndRecord);
        assert_eq!(action_for(Reject, Matched), ModeAction::Allow);
        assert_eq!(action_for(Reject, Unknown), ModeAction::Reject);
        assert_eq!(action_for(Reject, Changed), ModeAction::Reject);
    }

    #[test]
    fn default_host_key_mode_is_record() {
        assert_eq!(HostKeyMode::default(), HostKeyMode::Record);
        let (tx, _rx) = mpsc::unbounded_channel();
        let policy = HostKeyPolicy::new(tx, true);
        assert_eq!(policy.mode, HostKeyMode::Record);
        assert_eq!(policy.clone().with_mode(HostKeyMode::Reject).mode, HostKeyMode::Reject);
    }

    #[test]
    fn known_entry_fingerprint_matches_the_key() {
        let key = sample_key(3);
        let dir = std::env::temp_dir().join(format!("ells-kh-fp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("known_hosts");
        record_at(&path, "h1", 2222, &key).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let record = parse_line(text.lines().next().unwrap()).unwrap();
        let fingerprint = record.key.unwrap().fingerprint(HashAlg::Sha256).to_string();
        assert_eq!(fingerprint, key.fingerprint(HashAlg::Sha256).to_string());
        assert_eq!(record.hosts, "[h1]:2222");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
