//! 设备与数据模型：adb 输出解析、设备信息采集、目录列表解析。

use std::collections::BTreeMap;
use std::time::Duration;

use anyhow::Result;

use crate::adb::Adb;

/// `adb devices -l` 的一行。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub serial: String,
    pub state: String,
    pub product: Option<String>,
    pub model: Option<String>,
    pub device: Option<String>,
    pub transport_id: Option<String>,
}

impl Device {
    pub fn label(&self) -> String {
        let model = self.model.clone().unwrap_or_else(|| "未知型号".into());
        format!("{}（{}）", model, self.serial)
    }

    pub fn is_online(&self) -> bool {
        self.state == "device"
    }
}

/// 解析 `adb devices -l`。
pub fn parse_devices(text: &str) -> Vec<Device> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("List of devices") || line.starts_with('*') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(serial) = parts.next() else { continue };
        let Some(state) = parts.next() else { continue };
        let mut dev = Device {
            serial: serial.to_string(),
            state: state.to_string(),
            product: None,
            model: None,
            device: None,
            transport_id: None,
        };
        for extra in parts {
            if let Some((k, v)) = extra.split_once(':') {
                match k {
                    "product" => dev.product = Some(v.to_string()),
                    "model" => dev.model = Some(v.to_string()),
                    "device" => dev.device = Some(v.to_string()),
                    "transport_id" => dev.transport_id = Some(v.to_string()),
                    _ => {}
                }
            }
        }
        out.push(dev);
    }
    out
}

/// 设备概览信息。
#[derive(Debug, Clone, Default)]
pub struct DeviceInfo {
    pub hostname: String,
    pub uname: String,
    pub os_release: String,
    pub board: String,
    pub mem_total: String,
    pub mem_available: String,
    pub battery_capacity: String,
    pub battery_status: String,
    pub backlight: String,
    pub backlight_max: String,
    pub uptime: String,
    pub local_date: String,
    pub ipv4: String,
    pub wifi_ssid: String,
    pub storage: Vec<StorageRow>,
    pub raw_df: String,
    pub shell_unlocked: bool,
}

#[derive(Debug, Clone, Default)]
pub struct StorageRow {
    pub filesystem: String,
    pub size: String,
    pub used: String,
    pub available: String,
    pub use_percent: String,
    pub mount: String,
}

impl DeviceInfo {
    /// 采集设备信息（多次简单 shell 调用，避免触发认证拦截）。
    pub fn collect(adb: &Adb, serial: &str) -> DeviceInfo {
        let mut info = DeviceInfo::default();
        let sh = |args: &[&str]| -> String {
            adb.shell(serial, args, Duration::from_secs(15))
                .map(|o| o.stdout.trim().to_string())
                .unwrap_or_default()
        };

        info.hostname = sh(&["hostname"]);
        info.uname = sh(&["uname", "-a"]);
        info.os_release = adb
            .shell(serial, &["cat", "/etc/os-release"], Duration::from_secs(15))
            .map(|o| o.stdout)
            .unwrap_or_default()
            .trim()
            .to_string();
        info.board = sh(&["cat", "/proc/device-tree/model"]);
        info.uptime = sh(&["uptime"]);
        info.local_date = sh(&["date"]);
        info.battery_capacity = sh(&["cat", "/sys/class/power_supply/battery/capacity"]);
        info.battery_status = sh(&["cat", "/sys/class/power_supply/battery/status"]);
        info.backlight = sh(&["cat", "/sys/class/backlight/backlight/brightness"]);
        info.backlight_max = sh(&["cat", "/sys/class/backlight/backlight/max_brightness"]);

        let meminfo = adb
            .shell(serial, &["cat", "/proc/meminfo"], Duration::from_secs(15))
            .map(|o| o.stdout)
            .unwrap_or_default();
        if let Some(total) = meminfo.lines().find(|l| l.starts_with("MemTotal:")) {
            info.mem_total = total.split_whitespace().nth(1).unwrap_or("").to_string();
        }
        if let Some(avail) = meminfo.lines().find(|l| l.starts_with("MemAvailable:")) {
            info.mem_available = avail.split_whitespace().nth(1).unwrap_or("").to_string();
        }

        let df = adb
            .shell(serial, &["df", "-h"], Duration::from_secs(15))
            .map(|o| o.stdout)
            .unwrap_or_default();
        info.raw_df = df.clone();
        info.storage = parse_df(&df);

        let ip = adb
            .shell(serial, &["ip", "-4", "addr", "show"], Duration::from_secs(15))
            .map(|o| o.stdout)
            .unwrap_or_default();
        info.ipv4 = parse_ipv4(&ip);

        // wpa_cli 可能因接口名不同失败，静默处理。
        for iface in ["wlan0", "wlan1"] {
            if let Ok(o) = adb.shell(
                serial,
                &["wpa_cli", "-i", iface, "status"],
                Duration::from_secs(10),
            ) {
                for line in o.stdout.lines() {
                    if let Some(ssid) = line.strip_prefix("ssid=") {
                        if !ssid.is_empty() {
                            info.wifi_ssid = ssid.to_string();
                        }
                    }
                }
                if !info.wifi_ssid.is_empty() {
                    break;
                }
            }
        }

        info.shell_unlocked = adb.is_shell_unlocked(serial).unwrap_or(false);
        info
    }

    pub fn mem_line(&self) -> String {
        let total = self.mem_total.parse::<u64>().unwrap_or(0);
        let avail = self.mem_available.parse::<u64>().unwrap_or(0);
        if total == 0 {
            return "—".into();
        }
        format!(
            "可用 {:.0} MB / 共 {:.0} MB",
            avail as f64 / 1024.0,
            total as f64 / 1024.0
        )
    }
}

/// 解析 `df -h` 输出。
pub fn parse_df(text: &str) -> Vec<StorageRow> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let t: Vec<&str> = line.split_whitespace().collect();
        if t.len() < 6 || t[0] == "Filesystem" {
            continue;
        }
        rows.push(StorageRow {
            filesystem: t[0].to_string(),
            size: t[1].to_string(),
            used: t[2].to_string(),
            available: t[3].to_string(),
            use_percent: t[4].to_string(),
            mount: t[5..].join(" "),
        });
    }
    rows
}

/// 解析 `ip -4 addr show` 中的第一个非回环 IPv4。
pub fn parse_ipv4(text: &str) -> String {
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("inet ") {
            if let Some(addr) = rest.split_whitespace().next() {
                if !addr.starts_with("127.") {
                    return addr.to_string();
                }
            }
        }
    }
    String::new()
}

/// 设备目录中的一项（来自 `ls -la`）。
#[derive(Debug, Clone, Default)]
pub struct FileEntry {
    pub name: String,
    pub perms: String,
    pub is_dir: bool,
    pub is_link: bool,
    pub size_text: String,
    pub size: u64,
    pub date_text: String,
}

impl FileEntry {
    pub fn size_human(&self) -> String {
        if self.is_dir {
            return "目录".into();
        }
        let mut s = self.size as f64;
        let units = ["B", "KB", "MB", "GB", "TB"];
        let mut idx = 0;
        while s >= 1024.0 && idx < units.len() - 1 {
            s /= 1024.0;
            idx += 1;
        }
        if idx == 0 {
            format!("{} B", self.size)
        } else {
            format!("{:.1} {}", s, units[idx])
        }
    }
}

/// 解析 `ls -la` 输出。`dir` 用于过滤 `.`/`..` 并生成完整路径（由调用方拼接）。
pub fn parse_ls_la(text: &str) -> Vec<FileEntry> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with("total ") {
            continue;
        }
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.len() < 9 {
            continue;
        }
        let perms = toks[0];
        if perms.len() < 10 {
            continue;
        }
        let name = toks[8..].join(" ");
        if name == "." || name == ".." {
            continue;
        }
        let size: u64 = toks[4].replace(',', "").parse().unwrap_or(0);
        out.push(FileEntry {
            name,
            perms: perms.to_string(),
            is_dir: perms.starts_with('d'),
            is_link: perms.starts_with('l'),
            size_text: toks[4].to_string(),
            size,
            date_text: format!("{} {} {}", toks[5], toks[6], toks[7]),
        });
    }
    out
}

/// 已安装小程序的标识（从数据目录推断）。
#[derive(Debug, Clone, Default)]
pub struct MiniApp {
    pub appid: String,
    /// 本地记录的可读名称（安装时从文件名推断）。
    pub name: Option<String>,
    pub data_dir: String,
    pub modified: String,
}

/// 固定路径常量。
pub mod paths {
    pub const PKG_DIR: &str = "/userdisk/miniapp/data/mini_app/pkg";
    pub const FAVORITE: &str = "/userdisk/Favorite";
    pub const LOG_DIR: &str = "/userdata/applog";
    pub const SYSLOG_DIR: &str = "/userdata/syslog";
    pub const USERDATA: &str = "/userdata";
    pub const USERDISK: &str = "/userdisk";
    pub const ETC: &str = "/etc";
    pub const OEM: &str = "/oem";
    pub const CAPTURE_TMP: &str = "/tmp/dictpen_capture.png";
}

/// 判断 applog 目录下的文件是否属于“应用日志”（词典笔应用 / 小程序相关），
/// 其余视为系统日志（如 ota、wpa、input_subsytem 等）。
pub fn is_app_log(name: &str) -> bool {
    const APP_LOG_PREFIXES: &[&str] = &[
        "YD_PEN_APP",
        "DictPen",
        "UserAction",
        "SoundRecord",
        "SoundPlayer",
        "ResourceManager",
        "Capframe",
        "MiniApp",
        "miniapp",
        "app",
    ];
    let lower = name.to_lowercase();
    APP_LOG_PREFIXES
        .iter()
        .any(|p| lower.starts_with(&p.to_lowercase()))
}

/// 解析 `ls -la <pkg_dir>` 得到已安装 appid 列表。
pub fn parse_installed_apps(ls_output: &str) -> Vec<MiniApp> {    let mut apps = Vec::new();
    for line in ls_output.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("total ") {
            continue;
        }
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.len() < 9 {
            continue;
        }
        let name = toks[8..].join(" ");
        if name == "." || name == ".." || !toks[0].starts_with('d') {
            continue;
        }
        apps.push(MiniApp {
            appid: name.clone(),
            name: None,
            data_dir: format!("{}/{}", paths::PKG_DIR, name),
            modified: format!("{} {} {}", toks[5], toks[6], toks[7]),
        });
    }
    apps
}

/// 从应用级日志里提取 “最后一次操作” 之类的简要信息（尽力而为，失败返回空）。
pub fn tail_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(n);
    lines[start..].join("\n")
}

/// 解析 key=value 并放入 map（用于 wpa_cli status 等）。
pub fn parse_kv(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('=') {
            map.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    map
}

/// 便捷：执行 ls -la 并解析。
pub fn list_dir(adb: &Adb, serial: &str, dir: &str) -> Result<(Vec<FileEntry>, String)> {
    let out = adb.shell(serial, &["ls", "-la", dir], Duration::from_secs(20))?;
    if !out.success && out.stdout.trim().is_empty() {
        return Err(anyhow::anyhow!("无法列出 {}: {}", dir, out.text()));
    }
    Ok((parse_ls_la(&out.stdout), out.stdout))
}
