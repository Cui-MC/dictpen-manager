//! adb 进程封装：探测 adb 路径、执行命令、推送/拉取文件。
//!
//! 设备侧是 Buildroot Linux（RK3562），不是 Android：没有 getprop/logcat/screencap，
//! 但 adb 协议本身完全可用，且默认就是 root。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// 一条命令的执行结果。
#[derive(Debug, Clone, Default)]
pub struct CmdOut {
    pub stdout: String,
    pub stderr: String,
    pub success: bool,
    /// 原始 stdout 字节（截图、二进制拉取时使用）。
    pub raw: Vec<u8>,
}

impl CmdOut {
    pub fn text(&self) -> String {
        let mut s = self.stdout.trim_end().to_string();
        let err = self.stderr.trim_end();
        if !err.is_empty() {
            if !s.is_empty() {
                s.push('\n');
            }
            s.push_str(err);
        }
        s
    }
}

/// adb 可执行文件定位结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adb {
    pub exe: PathBuf,
}

impl Adb {
    /// 按优先级探测 adb：显式路径 > 环境变量 ADB > Windows 常见安装位置 > PATH。
    pub fn detect() -> Option<Adb> {
        if let Some(p) = explicit_candidate() {
            return Some(Adb { exe: p });
        }
        for p in known_windows_locations() {
            if p.is_file() {
                return Some(Adb { exe: p });
            }
        }
        if let Some(p) = find_in_path(if cfg!(windows) { "adb.exe" } else { "adb" }) {
            return Some(Adb { exe: p });
        }
        None
    }

    pub fn exists(&self) -> bool {
        self.exe.is_file()
    }

    fn base_command(&self) -> Command {
        let mut cmd = Command::new(&self.exe);
        #[cfg(windows)]
        {
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd.stdin(Stdio::null());
        cmd
    }

    fn run_args(&self, args: &[&str], timeout: Duration) -> Result<CmdOut> {
        let mut cmd = self.base_command();
        cmd.args(args);
        run_with_timeout(cmd, timeout)
    }

    /// 所有设备（`adb devices -l`）。
    pub fn devices(&self) -> Result<Vec<crate::model::Device>> {
        let out = self.run_args(&["devices", "-l"], Duration::from_secs(30))?;
        if !out.success {
            return Err(anyhow!("adb devices 失败: {}", out.text()));
        }
        Ok(crate::model::parse_devices(&out.stdout))
    }

    pub fn server_kill(&self) -> Result<CmdOut> {
        self.run_args(&["kill-server"], Duration::from_secs(15))
    }

    pub fn server_start(&self) -> Result<CmdOut> {
        self.run_args(&["start-server"], Duration::from_secs(30))
    }

    pub fn connect(&self, endpoint: &str) -> Result<CmdOut> {
        self.run_args(&["connect", endpoint], Duration::from_secs(30))
    }

    pub fn disconnect(&self, endpoint: &str) -> Result<CmdOut> {
        self.run_args(&["disconnect", endpoint], Duration::from_secs(20))
    }

    pub fn reboot(&self, serial: &str) -> Result<CmdOut> {
        self.run_args(&["-s", serial, "reboot"], Duration::from_secs(30))
    }

    /// 在设备上执行 shell 命令（参数逐个传递，由 adb 拼接）。
    /// 注意：含 `;`、`|`、`&`、重定向等元字符的复合命令会被设备的 shell 包装器
    /// 要求 `adb shell auth` 认证；纯简单命令不受影响。
    pub fn shell(&self, serial: &str, args: &[&str], timeout: Duration) -> Result<CmdOut> {
        let mut full: Vec<&str> = vec!["-s", serial, "shell"];
        full.extend_from_slice(args);
        self.run_args(&full, timeout)
    }

    /// 单条命令字符串（可能含元字符，必要时先解锁）。
    pub fn shell_line(&self, serial: &str, line: &str, timeout: Duration) -> Result<CmdOut> {
        self.run_args(&["-s", serial, "shell", line], timeout)
    }

    /// `adb exec-out`：用于取回二进制数据。
    pub fn exec_out(&self, serial: &str, args: &[&str], timeout: Duration) -> Result<Vec<u8>> {
        let mut cmd = self.base_command();
        cmd.args(["-s", serial, "exec-out"]);
        cmd.args(args);
        let out = run_with_timeout(cmd, timeout)?;
        if !out.success && out.raw.is_empty() {
            return Err(anyhow!("exec-out 失败: {}", out.text()));
        }
        Ok(out.raw)
    }

    pub fn push(&self, serial: &str, local: &Path, remote: &str) -> Result<CmdOut> {
        let read_timeout = Duration::from_secs(600);
        let mut cmd = self.base_command();
        cmd.args(["-s", serial, "push"]);
        cmd.arg(local);
        cmd.arg(remote);
        run_with_timeout(cmd, read_timeout)
    }

    pub fn pull(&self, serial: &str, remote: &str, local: &Path) -> Result<CmdOut> {
        let mut cmd = self.base_command();
        cmd.args(["-s", serial, "pull", remote]);
        cmd.arg(local);
        run_with_timeout(cmd, Duration::from_secs(600))
    }

    /// 解锁设备的 shell 包装器：`/tmp/.adb_auth_verified` 存在后，复合命令不再被拦截。
    /// 需要设备已具备 root（本机默认就是 root）。
    pub fn unlock_shell(&self, serial: &str) -> Result<CmdOut> {
        self.shell(serial, &["touch", "/tmp/.adb_auth_verified"], Duration::from_secs(15))
    }

    /// 通过 `adb shell auth` 提交密码解锁设备 shell。
    ///
    /// 设备重启后 `/tmp` 被清空，所有 shell 命令都会被拦截并提示
    /// `login with "adb shell auth" to continue.`；此时需要用设备密码走一遍认证
    /// （设备端 `/usr/bin/adbd_auth.sh` 校验密码并创建 `/tmp/.adb_auth_verified`）。
    pub fn shell_auth(&self, serial: &str, password: &str, timeout: Duration) -> Result<CmdOut> {
        use std::io::Write;
        use std::process::Stdio;

        let mut cmd = self.base_command();
        cmd.args(["-s", serial, "shell", "auth"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd
            .spawn()
            .with_context(|| format!("无法运行 {}", self.exe.display()))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(password.as_bytes());
            let _ = stdin.write_all(b"\n");
        }
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(child.wait_with_output());
        });
        match rx.recv_timeout(timeout) {
            Ok(Ok(out)) => {
                let raw = out.stdout;
                Ok(CmdOut {
                    stdout: String::from_utf8_lossy(&raw).into_owned(),
                    stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
                    success: out.status.success(),
                    raw,
                })
            }
            Ok(Err(e)) => Err(e.into()),
            Err(_) => bail!("等待 adb shell auth 超时"),
        }
    }

    pub fn is_shell_unlocked(&self, serial: &str) -> Result<bool> {
        let out = self.shell(
            serial,
            &["test", "-f", "/tmp/.adb_auth_verified"],
            Duration::from_secs(10),
        )?;
        Ok(out.success)
    }
}

fn explicit_candidate() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("ADB_PATH") {
        let path = PathBuf::from(p);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Ok(p) = std::env::var("ADB") {
        let path = PathBuf::from(p);
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

fn known_windows_locations() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let local = PathBuf::from(local);
        // winget 安装的 platform-tools（带版本化包目录，需要枚举）
        let winget = local.join("Microsoft/WinGet/Packages");
        if let Ok(rd) = std::fs::read_dir(&winget) {
            for entry in rd.flatten() {
                let p = entry.path();
                let name = entry.file_name().to_string_lossy().to_lowercase();
                if name.starts_with("google.platformtools") {
                    out.push(p.join("platform-tools/adb.exe"));
                }
            }
        }
        out.push(local.join("Android/Sdk/platform-tools/adb.exe"));
    }
    out.push(PathBuf::from(r"C:\platform-tools\adb.exe"));
    out.push(PathBuf::from(r"C:\adb\adb.exe"));
    out
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let cand = dir.join(name);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

/// 在独立线程里跑命令，并施加超时（超时后放弃等待；adb 一般会自行退出）。
fn run_with_timeout(mut cmd: Command, timeout: Duration) -> Result<CmdOut> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let (tx, rx) = mpsc::channel::<std::io::Result<Output>>();
    std::thread::spawn(move || {
        let r = cmd.output();
        let _ = tx.send(r);
    });
    match rx.recv_timeout(timeout) {
        Ok(Ok(output)) => Ok(CmdOut {
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            success: output.status.success(),
            raw: output.stdout,
        }),
        Ok(Err(e)) => Err(anyhow!("启动 adb 失败: {e}")),
        Err(_) => Err(anyhow!("adb 命令超时（{:?}）", timeout)),
    }
}

/// 把二进制内容写入本地文件。
pub fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).ok();
    }
    let mut f = std::fs::File::create(path).with_context(|| format!("创建文件失败: {}", path.display()))?;
    f.write_all(bytes)?;
    Ok(())
}

/// 设备端文件名安全化（避免把本地路径中的反斜杠/空格原样带进设备路径）。
pub fn sanitize_remote_name(name: &str) -> String {
    let mut s = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-' | '~') {
            s.push(ch);
        } else {
            s.push('_');
        }
    }
    if s.is_empty() {
        s.push_str("upload.bin");
    }
    s
}
