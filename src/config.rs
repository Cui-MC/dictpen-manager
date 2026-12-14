//! 本地配置与安装记录（均保存在程序目录旁，绿色便携）。

use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::Result;
use serde::{Deserialize, Serialize};

/// 程序数据目录：exe 所在目录。
pub fn data_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.to_path_buf();
        }
    }
    PathBuf::from(".")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// adb 可执行文件路径；留空则自动探测。
    pub adb_path: String,
    /// 上次使用的设备序列号。
    pub serial: Option<String>,
    /// 截图 / 下载的默认目录。
    pub download_dir: String,
    /// 自动刷新间隔（秒），0 表示关闭。
    pub refresh_secs: u64,
    /// 是否允许管理器自动解锁设备 shell（touch /tmp/.adb_auth_verified）。
    pub allow_unlock: bool,
}

impl Default for Config {
    fn default() -> Self {
        let download_dir = std::env::var("USERPROFILE")
            .map(|p| format!("{p}\\Downloads\\dictpen"))
            .unwrap_or_else(|_| "downloads".into());
        Config {
            adb_path: String::new(),
            serial: None,
            download_dir,
            refresh_secs: 0,
            allow_unlock: true,
        }
    }
}

impl Config {
    fn path() -> PathBuf {
        data_dir().join("dictpen.json")
    }

    pub fn load() -> Config {
        let path = Self::path();
        match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
            Err(_) => Config::default(),
        }
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path();
        std::fs::write(&path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }
}

/// 已安装小程序的可读名称记录（设备端没有元数据，名称来自安装时的 .amr 文件名）。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AppRecord {
    pub name: String,
    pub file: String,
    pub installed_at: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AppDb {
    pub entries: BTreeMap<String, AppRecord>,
}

impl AppDb {
    fn path() -> PathBuf {
        data_dir().join("apps.json")
    }

    pub fn load() -> AppDb {
        match std::fs::read_to_string(Self::path()) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
            Err(_) => AppDb::default(),
        }
    }

    pub fn save(&self) -> Result<()> {
        std::fs::write(Self::path(), serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn name_of(&self, appid: &str) -> Option<String> {
        self.entries.get(appid).map(|r| r.name.clone())
    }

    pub fn record(&mut self, appid: &str, name: &str, file: &str, size: u64) {
        let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        self.entries.insert(
            appid.to_string(),
            AppRecord {
                name: name.to_string(),
                file: file.to_string(),
                installed_at: now,
                size,
            },
        );
    }

    pub fn forget(&mut self, appid: &str) {
        self.entries.remove(appid);
    }
}
