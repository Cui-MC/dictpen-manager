//! 应用状态与主框架（页面渲染在 `ui` 模块中扩展实现）。

use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use eframe::egui;
use egui::{Color32, RichText, Ui};

use crate::adb::Adb;
use crate::config::{AppDb, Config};
use crate::model::{self, Device, DeviceInfo, FileEntry, MiniApp};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Dashboard,
    Apps,
    Files,
    Logs,
    Terminal,
    Screen,
    System,
    Settings,
}

impl Page {
    pub const ALL: [Page; 8] = [
        Page::Dashboard,
        Page::Apps,
        Page::Files,
        Page::Logs,
        Page::Terminal,
        Page::Screen,
        Page::System,
        Page::Settings,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Page::Dashboard => "概览",
            Page::Apps => "小程序",
            Page::Files => "文件",
            Page::Logs => "日志",
            Page::Terminal => "终端",
            Page::Screen => "截图",
            Page::System => "系统",
            Page::Settings => "设置",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Page::Dashboard => "▦",
            Page::Apps => "▣",
            Page::Files => "🗀",
            Page::Logs => "≡",
            Page::Terminal => ">_",
            Page::Screen => "◫",
            Page::System => "⚙",
            Page::Settings => "⚒",
        }
    }
}

/// 后台任务回传的消息。
pub enum Msg {
    Devices(Vec<Device>),
    Info(Box<DeviceInfo>),
    Apps(Vec<MiniApp>),
    Files { dir: String, entries: Vec<FileEntry> },
    LogList(Vec<String>),
    LogText { name: String, text: String },
    Text { title: String, body: String },
    Image(Vec<u8>),
    Terminal { cmd: String, out: String },
    Status(String),
    Error(String),
}

#[derive(Debug, Clone)]
pub enum Confirm {
    Reboot,
    Shutdown,
    Uninstall(String),
    DeleteFile(String),
    ClearCache,
}

pub struct FilesPane {
    pub dir: String,
    pub entries: Vec<FileEntry>,
    pub selected: Option<usize>,
    pub loading: bool,
    pub preview: Option<(String, String)>,
    pub rename_to: String,
    pub new_dir: String,
    pub upload_target: String,
}

impl Default for FilesPane {
    fn default() -> Self {
        FilesPane {
            dir: model::paths::USERDISK.to_string(),
            entries: Vec::new(),
            selected: None,
            loading: false,
            preview: None,
            rename_to: String::new(),
            new_dir: String::new(),
            upload_target: String::new(),
        }
    }
}

pub struct LogsPane {
    pub files: Vec<String>,
    pub selected: Option<String>,
    pub content: String,
    pub auto: bool,
    pub filter: String,
    pub last: Option<Instant>,
    /// 是否显示系统日志（默认只显示应用日志）。
    pub show_all: bool,
}

impl Default for LogsPane {
    fn default() -> Self {
        LogsPane {
            files: Vec::new(),
            selected: None,
            content: String::new(),
            auto: false,
            filter: String::new(),
            last: None,
            show_all: false,
        }
    }
}

#[derive(Default)]
pub struct TerminalPane {
    pub lines: Vec<(bool, String)>,
    pub input: String,
    pub history: Vec<String>,
    pub history_pos: usize,
}

pub struct ScreenPane {
    pub png: Option<Vec<u8>>,
    pub tex: Option<egui::TextureHandle>,
    pub size: (u32, u32),
    pub save_name: String,
    pub auto: bool,
    pub last: Option<Instant>,
}

impl Default for ScreenPane {
    fn default() -> Self {
        ScreenPane {
            png: None,
            tex: None,
            size: (0, 0),
            save_name: String::new(),
            auto: false,
            last: None,
        }
    }
}

pub struct App {
    pub cfg: Config,
    pub appdb: AppDb,
    pub adb: Option<Adb>,
    pub adb_err: Option<String>,
    pub tx: Sender<Msg>,
    pub rx: Receiver<Msg>,
    pub pending: usize,
    pub page: Page,
    pub devices: Vec<Device>,
    pub serial: Option<String>,
    pub info: Option<DeviceInfo>,
    pub apps: Vec<MiniApp>,
    pub app_filter: String,
    pub app_launch_page: String,
    pub app_custom_cmd: String,
    pub app_install_path: String,
    pub files: FilesPane,
    pub logs: LogsPane,
    pub term: TerminalPane,
    pub screen: ScreenPane,
    pub status: String,
    pub error: Option<String>,
    pub toast: Option<(String, Instant)>,
    pub confirm: Option<Confirm>,
    pub busy_label: Option<String>,
    pub connect_endpoint: String,
    pub last_auto: Option<Instant>,
    pub brightness: f32,
    pub volume: f32,
    pub inject_keycode: String,
    pub initialized: bool,
    pub version: String,
    /// 解锁 shell 密码输入窗口。
    pub show_unlock: bool,
    pub unlock_pwd: String,
}

impl App {
    pub fn new(cfg: Config) -> App {
        let (tx, rx) = channel();
        let mut app = App {
            cfg,
            appdb: AppDb::load(),
            adb: None,
            adb_err: None,
            tx,
            rx,
            pending: 0,
            page: Page::Dashboard,
            devices: Vec::new(),
            serial: None,
            info: None,
            apps: Vec::new(),
            app_filter: String::new(),
            app_launch_page: String::new(),
            app_custom_cmd: String::new(),
            app_install_path: String::new(),
            files: FilesPane::default(),
            logs: LogsPane::default(),
            term: TerminalPane::default(),
            screen: ScreenPane::default(),
            status: "正在探测 adb…".into(),
            error: None,
            toast: None,
            confirm: None,
            busy_label: None,
            connect_endpoint: "127.0.0.1:5555".into(),
            last_auto: None,
            brightness: 255.0,
            volume: 50.0,
            inject_keycode: String::new(),
            initialized: false,
            version: env!("CARGO_PKG_VERSION").to_string(),
            show_unlock: false,
            unlock_pwd: String::new(),
        };
        app.detect_adb();
        app
    }

    pub fn detect_adb(&mut self) {
        let path = self.cfg.adb_path.trim();
        let adb = if path.is_empty() {
            Adb::detect()
        } else {
            let p = std::path::PathBuf::from(path);
            if p.is_file() {
                Some(Adb { exe: p })
            } else {
                Adb::detect()
            }
        };
        match adb {
            Some(a) => {
                self.status = format!("adb: {}", a.exe.display());
                self.adb = Some(a);
                self.adb_err = None;
                self.refresh_devices();
            }
            None => {
                self.adb = None;
                self.adb_err = Some("未找到 adb。请安装 platform-tools，或在「设置」里填写 adb.exe 路径（也可设置环境变量 ADB_PATH）。".into());
                self.status = "未找到 adb".into();
            }
        }
    }

    /// 启动一个后台任务；成功后按 Msg 类型更新界面。
    pub fn spawn<F>(&mut self, label: &str, f: F)
    where
        F: FnOnce(Adb, String) -> Msg + Send + 'static,
    {
        let Some(adb) = self.adb.clone() else {
            self.error = Some("没有可用的 adb".into());
            return;
        };
        let serial = self.serial.clone().or_else(|| {
            self.devices
                .iter()
                .find(|d| d.is_online())
                .map(|d| d.serial.clone())
        });
        let Some(serial) = serial else {
            self.error = Some("没有在线设备".into());
            return;
        };
        let tx = self.tx.clone();
        self.pending += 1;
        self.busy_label = Some(label.to_string());
        std::thread::spawn(move || {
            let msg = f(adb, serial);
            let _ = tx.send(msg);
        });
    }

    pub fn need_serial(&self) -> bool {
        self.serial.is_none()
    }

    pub fn refresh_devices(&mut self) {
        // 注意：不能走 spawn()——它要求已有 serial，而扫描设备正是为了发现 serial。
        let Some(adb) = self.adb.clone() else {
            return;
        };
        let tx = self.tx.clone();
        self.pending += 1;
        self.busy_label = Some("扫描设备".to_string());
        std::thread::spawn(move || {
            let msg = match adb.devices() {
                Ok(v) => Msg::Devices(v),
                Err(e) => Msg::Error(format!("{e:#}")),
            };
            let _ = tx.send(msg);
        });
    }

    pub fn refresh_info(&mut self) {
        if self.serial.is_none() {
            return;
        }
        self.spawn("读取设备信息", |adb, serial| {
            Msg::Info(Box::new(DeviceInfo::collect(&adb, &serial)))
        });
    }

    pub fn refresh_apps(&mut self) {
        if self.serial.is_none() {
            return;
        }
        let db = self.appdb.clone();
        self.spawn("读取小程序列表", move |adb, serial| {
            match crate::cli::list_apps(&adb, &serial) {
                Ok(mut apps) => {
                    for a in &mut apps {
                        a.name = db.name_of(&a.appid);
                    }
                    Msg::Apps(apps)
                }
                Err(e) => Msg::Error(format!("{e:#}")),
            }
        });
    }

    pub fn open_dir(&mut self, dir: impl Into<String>) {
        let dir = dir.into();
        self.files.loading = true;
        self.files.selected = None;
        self.spawn("读取目录", move |adb, serial| {
            match model::list_dir(&adb, &serial, &dir) {
                Ok((entries, _)) => Msg::Files { dir, entries },
                Err(e) => Msg::Error(format!("{e:#}")),
            }
        });
    }

    pub fn load_log_files(&mut self) {
        let show_all = self.logs.show_all;
        self.spawn("读取日志列表", move |adb, serial| {
            match model::list_dir(&adb, &serial, model::paths::LOG_DIR) {
                Ok((entries, _)) => Msg::LogList(
                    entries
                        .into_iter()
                        .filter(|e| !e.is_dir)
                        .filter(|e| show_all || model::is_app_log(&e.name))
                        .map(|e| e.name)
                        .collect(),
                ),
                Err(e) => Msg::Error(format!("{e:#}")),
            }
        });
    }

    pub fn open_log(&mut self, name: impl Into<String>) {
        let name = name.into();
        self.logs.selected = Some(name.clone());
        self.spawn("读取日志", move |adb, serial| {
            let path = format!("{}/{}", model::paths::LOG_DIR, name);
            match adb.shell(&serial, &["tail", "-n", "500", &path], Duration::from_secs(30)) {
                Ok(o) => Msg::LogText {
                    name,
                    text: o.text(),
                },
                Err(e) => Msg::Error(format!("{e:#}")),
            }
        });
    }

    pub fn preview_file(&mut self, name: String) {
        let path = format!("{}/{}", self.files.dir.trim_end_matches('/'), name);
        self.spawn("读取文件", move |adb, serial| {
            match adb.shell(&serial, &["cat", &path], Duration::from_secs(30)) {
                Ok(o) => Msg::Text {
                    title: path,
                    body: crate::model::tail_lines(&o.text(), 800),
                },
                Err(e) => Msg::Error(format!("{e:#}")),
            }
        });
    }

    pub fn take_screenshot(&mut self) {
        self.spawn("截图", |adb, serial| match crate::cli::capture(&adb, &serial) {
            Ok(bytes) => Msg::Image(bytes),
            Err(e) => Msg::Error(format!("{e:#}")),
        });
    }

    pub fn run_command(&mut self, line: String) {
        if line.trim().is_empty() {
            return;
        }
        self.term.lines.push((true, line.clone()));
        self.term.history.push(line.clone());
        self.term.history_pos = self.term.history.len();
        self.spawn("执行命令", move |adb, serial| {
            match adb.shell_line(&serial, &line, Duration::from_secs(120)) {
                Ok(o) => Msg::Terminal {
                    cmd: line,
                    out: o.text(),
                },
                Err(e) => Msg::Error(format!("{e:#}")),
            }
        });
    }

    /// 点击“解锁 shell”：弹出密码框。设备未重启时 root 下可直接创建标记文件；
    /// 重启后 /tmp 清空，必须用设备密码走 `adb shell auth`。
    pub fn unlock_shell(&mut self) {
        self.show_unlock = true;
    }

    /// 用密码解锁设备 shell。
    pub fn unlock_shell_with_password(&mut self, password: String) {
        self.spawn("解锁 shell", move |adb, serial| {
            // 1) 先试 root 直接 touch（未重启时有效）
            let touched = adb.unlock_shell(&serial).map(|o| o.success).unwrap_or(false);
            if touched && adb.is_shell_unlocked(&serial).unwrap_or(false) {
                return Msg::Status("已解锁：复合命令可用（重启后失效）".into());
            }
            // 2) 走 adb shell auth 密码认证
            match adb.shell_auth(&serial, &password, Duration::from_secs(30)) {
                Ok(o) => {
                    if adb.is_shell_unlocked(&serial).unwrap_or(false) {
                        Msg::Status("已解锁：复合命令可用（重启后失效）".into())
                    } else {
                        Msg::Error(format!(
                            "解锁失败：密码不正确或设备未响应（{}）",
                            o.text().trim()
                        ))
                    }
                }
                Err(e) => Msg::Error(format!("解锁失败: {e:#}")),
            }
        });
    }

    pub fn set_brightness(&mut self, value: u32) {
        let v = value.min(9999).to_string();
        self.spawn("设置亮度", move |adb, serial| {
            // 需要复合命令写 sysfs，先解锁
            let _ = adb.unlock_shell(&serial);
            let line = format!("echo {} > /sys/class/backlight/backlight/brightness", v);
            match adb.shell_line(&serial, &line, Duration::from_secs(15)) {
                Ok(o) if o.success => Msg::Status(format!("亮度已设为 {}", v)),
                Ok(o) => Msg::Error(format!("设置失败: {}", o.text())),
                Err(e) => Msg::Error(format!("{e:#}")),
            }
        });
    }

    pub fn set_volume(&mut self, percent: u32) {
        let p = percent.to_string();
        self.spawn("设置音量", move |adb, serial| {
            let line = format!("amixer -q sset 'Master' {}%", p);
            match adb.shell_line(&serial, &line, Duration::from_secs(15)) {
                Ok(o) if o.success => Msg::Status(format!("音量已设为 {}%", p)),
                Ok(o) => Msg::Error(format!("设置失败: {}", o.text())),
                Err(e) => Msg::Error(format!("{e:#}")),
            }
        });
    }

    pub fn install_amr(&mut self, path: String) {
        let p = std::path::PathBuf::from(&path);
        self.spawn("安装小程序", move |adb, serial| {
            match crate::cli::install_amr(&adb, &serial, &p) {
                Ok(appid) => Msg::Status(format!("安装完成：{appid}")),
                Err(e) => Msg::Error(format!("安装失败: {e:#}")),
            }
        });
    }

    pub fn uninstall_app(&mut self, appid: String) {
        self.spawn("卸载小程序", move |adb, serial| {
            let out = adb.shell(
                &serial,
                &["miniapp_cli", "uninstall", &appid],
                Duration::from_secs(120),
            );
            match out {
                Ok(o) if o.success => Msg::Status(format!("已卸载 {appid}")),
                Ok(o) => Msg::Error(format!("卸载失败: {}", o.text())),
                Err(e) => Msg::Error(format!("{e:#}")),
            }
        });
    }

    pub fn start_app(&mut self, appid: String, page: String) {
        self.spawn("启动小程序", move |adb, serial| {
            let mut cmd = vec!["miniapp_cli".to_string(), "start".into(), appid.clone()];
            if !page.trim().is_empty() {
                cmd.push(format!("--{}", page.trim().trim_start_matches("--")));
            }
            let refs: Vec<&str> = cmd.iter().map(|s| s.as_str()).collect();
            match adb.shell(&serial, &refs, Duration::from_secs(60)) {
                Ok(o) => Msg::Status(format!("启动 {appid}: {}", o.text())),
                Err(e) => Msg::Error(format!("{e:#}")),
            }
        });
    }

    pub fn run_custom_miniapp(&mut self, line: String) {
        self.spawn("执行 miniapp_cli", move |adb, serial| {
            let full = format!("miniapp_cli {}", line);
            match adb.shell_line(&serial, &full, Duration::from_secs(120)) {
                Ok(o) => Msg::Text {
                    title: full,
                    body: o.text(),
                },
                Err(e) => Msg::Error(format!("{e:#}")),
            }
        });
    }

    pub fn reboot(&mut self) {
        self.spawn("重启设备", |adb, serial| match adb.reboot(&serial) {
            Ok(_) => Msg::Status("已发送重启命令".into()),
            Err(e) => Msg::Error(format!("{e:#}")),
        });
    }

    pub fn shutdown_device(&mut self) {
        self.spawn("关机", |adb, serial| {
            match adb.shell(&serial, &["system_power_off"], Duration::from_secs(20)) {
                Ok(o) => Msg::Status(format!("关机命令：{}", o.text())),
                Err(e) => Msg::Error(format!("{e:#}")),
            }
        });
    }

    pub fn clear_cache(&mut self) {
        self.spawn("清理缓存", |adb, serial| {
            let _ = adb.unlock_shell(&serial);
            match adb.shell_line(
                &serial,
                "rm -rf /userdata/miniapp/data/mini_app/cache/lru/* 2>/dev/null; echo done",
                Duration::from_secs(30),
            ) {
                Ok(_) => Msg::Status("已清理小程序共享缓存".into()),
                Err(e) => Msg::Error(format!("{e:#}")),
            }
        });
    }

    pub fn connect_tcp(&mut self, endpoint: String) {
        let Some(adb) = self.adb.clone() else { return };
        let tx = self.tx.clone();
        self.pending += 1;
        self.busy_label = Some("网络连接".into());
        std::thread::spawn(move || {
            let msg = match adb.connect(&endpoint) {
                Ok(o) => Msg::Status(o.text()),
                Err(e) => Msg::Error(format!("{e:#}")),
            };
            let _ = tx.send(msg);
        });
    }

    pub fn disconnect_tcp(&mut self) {
        let Some(adb) = self.adb.clone() else { return };
        let tx = self.tx.clone();
        let endpoint = self.serial.clone().unwrap_or_default();
        self.pending += 1;
        self.busy_label = Some("断开网络设备".into());
        std::thread::spawn(move || {
            let msg = if endpoint.is_empty() {
                Msg::Status("当前设备不是网络连接".into())
            } else {
                match adb.disconnect(&endpoint) {
                    Ok(o) => Msg::Status(o.text()),
                    Err(e) => Msg::Error(format!("{e:#}")),
                }
            };
            let _ = tx.send(msg);
        });
    }

    pub fn restart_adb_server(&mut self) {
        let Some(adb) = self.adb.clone() else { return };
        let tx = self.tx.clone();
        self.pending += 1;
        self.busy_label = Some("重启 adb 服务".into());
        std::thread::spawn(move || {
            let _ = adb.server_kill();
            std::thread::sleep(Duration::from_millis(400));
            let msg = match adb.server_start() {
                Ok(_) => Msg::Status("adb 服务已重启".into()),
                Err(e) => Msg::Error(format!("{e:#}")),
            };
            let _ = tx.send(msg);
        });
    }

    pub fn inject_key(&mut self, code: String) {
        if code.trim().is_empty() {
            return;
        }
        self.spawn("注入按键", move |adb, serial| {
            match adb.shell(&serial, &["miniapp_cli", "injectKey", &code], Duration::from_secs(15)) {
                Ok(o) => Msg::Status(format!("injectKey {code}: {}", o.text())),
                Err(e) => Msg::Error(format!("{e:#}")),
            }
        });
    }

    pub fn delete_path(&mut self, path: String) {
        self.spawn("删除", move |adb, serial| {
            match adb.shell(&serial, &["rm", "-rf", &path], Duration::from_secs(30)) {
                Ok(o) if o.success => Msg::Status(format!("已删除 {path}")),
                Ok(o) => Msg::Error(format!("删除失败: {}", o.text())),
                Err(e) => Msg::Error(format!("{e:#}")),
            }
        });
    }

    pub fn rename_path(&mut self, from: String, to: String) {
        self.spawn("重命名", move |adb, serial| {
            match adb.shell(&serial, &["mv", &from, &to], Duration::from_secs(30)) {
                Ok(o) if o.success => Msg::Status(format!("已重命名为 {to}")),
                Ok(o) => Msg::Error(format!("重命名失败: {}", o.text())),
                Err(e) => Msg::Error(format!("{e:#}")),
            }
        });
    }

    pub fn make_dir(&mut self, path: String) {
        self.spawn("新建目录", move |adb, serial| {
            match adb.shell(&serial, &["mkdir", "-p", &path], Duration::from_secs(20)) {
                Ok(o) if o.success => Msg::Status(format!("已创建 {path}")),
                Ok(o) => Msg::Error(format!("创建失败: {}", o.text())),
                Err(e) => Msg::Error(format!("{e:#}")),
            }
        });
    }

    pub fn push_file(&mut self, local: String, remote: String) {
        let local_path = std::path::PathBuf::from(local);
        self.spawn("上传文件", move |adb, serial| {
            match adb.push(&serial, &local_path, &remote) {
                Ok(o) if o.success => Msg::Status(format!("已上传到 {remote}\n{}", o.text())),
                Ok(o) => Msg::Error(format!("上传失败: {}", o.text())),
                Err(e) => Msg::Error(format!("{e:#}")),
            }
        });
    }

    pub fn pull_file(&mut self, remote: String, local: String) {
        let local_path = std::path::PathBuf::from(&local);
        self.spawn("下载文件", move |adb, serial| {
            match adb.pull(&serial, &remote, &local_path) {
                Ok(o) if o.success => Msg::Status(format!("已下载到 {local}")),
                Ok(o) => Msg::Error(format!("下载失败: {}", o.text())),
                Err(e) => Msg::Error(format!("{e:#}")),
            }
        });
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), Instant::now()));
    }

    /// 处理后台消息。
    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            self.pending = self.pending.saturating_sub(1);
            if self.pending == 0 {
                self.busy_label = None;
            }
            match msg {
                Msg::Devices(devs) => {
                    let was = self.serial.clone();
                    self.devices = devs;
                    let online: Vec<&Device> = self.devices.iter().filter(|d| d.is_online()).collect();
                    if let Some(cur) = &was {
                        if !online.iter().any(|d| &d.serial == cur) {
                            self.serial = None;
                            self.info = None;
                            self.apps.clear();
                        }
                    }
                    if self.serial.is_none() {
                        if let Some(d) = online.first() {
                            self.serial = Some(d.serial.clone());
                        }
                    }
                    if self.serial.is_some() && !self.initialized {
                        self.initialized = true;
                        self.refresh_info();
                        self.refresh_apps();
                        self.load_log_files();
                    }
                    if let Some(s) = &self.serial {
                        let _ = s;
                        self.cfg.serial = self.serial.clone();
                        let _ = self.cfg.save();
                    }
                }
                Msg::Info(info) => {
                    self.brightness = info.backlight.parse().unwrap_or(self.brightness);
                    self.info = Some(*info);
                }
                Msg::Apps(apps) => self.apps = apps,
                Msg::Files { dir, entries } => {
                    self.files.dir = dir;
                    self.files.entries = entries;
                    self.files.loading = false;
                }
                Msg::LogList(files) => {
                    if self.logs.selected.is_none() {
                        self.logs.selected = files.first().cloned();
                    }
                    self.logs.files = files;
                }
                Msg::LogText { name, text } => {
                    self.logs.selected = Some(name);
                    self.logs.content = text;
                    self.logs.last = Some(Instant::now());
                }
                Msg::Text { title, body } => {
                    self.files.preview = Some((title, body));
                }
                Msg::Image(bytes) => {
                    if let Ok(img) = image::load_from_memory(&bytes) {
                        let rgba = img.to_rgba8();
                        let (w, h) = rgba.dimensions();
                        let color = egui::ColorImage::from_rgba_unmultiplied(
                            [w as usize, h as usize],
                            rgba.as_raw(),
                        );
                        let tex = ctx.load_texture("screenshot", color, egui::TextureOptions::LINEAR);
                        self.screen.tex = Some(tex);
                        self.screen.size = (w, h);
                    }
                    self.screen.png = Some(bytes);
                    self.screen.last = Some(Instant::now());
                }
                Msg::Terminal { cmd, out } => {
                    let _ = cmd;
                    self.term.lines.push((false, out));
                }
                Msg::Status(s) => {
                    self.toast(s.clone());
                    self.status = s;
                    self.refresh_info();
                }
                Msg::Error(e) => {
                    self.error = Some(e.clone());
                    self.toast(format!("出错：{e}"));
                }
            }
        }
    }

    fn auto_refresh(&mut self) {
        let secs = self.cfg.refresh_secs;
        if secs == 0 {
            return;
        }
        let now = Instant::now();
        if let Some(last) = self.last_auto {
            if now.duration_since(last) >= Duration::from_secs(secs) {
                self.last_auto = Some(now);
                self.refresh_info();
            }
        } else {
            self.last_auto = Some(now);
        }

        if self.logs.auto {
            if let (Some(last), Some(name)) = (self.logs.last, self.logs.selected.clone()) {
                if now.duration_since(last) >= Duration::from_secs(2) {
                    self.open_log(name);
                    let _ = last;
                }
            }
        }
        if self.screen.auto {
            if let Some(last) = self.screen.last {
                if now.duration_since(last) >= Duration::from_secs(2) {
                    self.take_screenshot();
                }
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll(ctx);
        self.auto_refresh();

        if self.pending > 0 {
            ctx.request_repaint_after(Duration::from_millis(120));
        }

        self.top_bar(ctx);
        self.nav(ctx);
        self.bottom_bar(ctx);

        egui::CentralPanel::default().show(ctx, |ui| match self.page {
            Page::Terminal => self.ui_terminal(ui),
            Page::Logs => self.ui_logs(ui),
            Page::Screen => self.ui_screen(ui),
            _ => {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.page {
                        Page::Dashboard => self.ui_dashboard(ui),
                        Page::Apps => self.ui_apps(ui),
                        Page::Files => self.ui_files(ui),
                        Page::System => self.ui_system(ui),
                        Page::Settings => self.ui_settings(ui),
                        _ => {}
                    });
            }
        });

        self.toast_window(ctx);
        self.confirm_window(ctx);
        self.unlock_window(ctx);
    }
}

impl App {
    fn top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("topbar").show(ctx, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.heading(RichText::new("有道词典笔管理器").strong());
                ui.label(RichText::new(format!("v{}", self.version)).weak().small());
                ui.separator();

                let current = self
                    .serial
                    .clone()
                    .unwrap_or_else(|| "未连接".to_string());
                let mut chosen: Option<String> = None;
                egui::ComboBox::from_id_source("device_picker")
                    .selected_text(current)
                    .width(360.0)
                    .show_ui(ui, |ui| {
                        if self.devices.is_empty() {
                            ui.label("（未发现设备）");
                        }
                        for d in &self.devices {
                            let mut label = format!("{}  [{}]", d.label(), d.state);
                            if !d.is_online() {
                                label.push_str("  ⚠");
                            }
                            if ui
                                .selectable_label(
                                    self.serial.as_deref() == Some(d.serial.as_str()),
                                    label,
                                )
                                .clicked()
                            {
                                chosen = Some(d.serial.clone());
                            }
                        }
                    });
                if let Some(s) = chosen {
                    self.serial = Some(s.clone());
                    self.cfg.serial = Some(s);
                    let _ = self.cfg.save();
                    self.info = None;
                    self.apps.clear();
                    self.refresh_info();
                    self.refresh_apps();
                }

                if ui.button("⟳ 扫描").on_hover_text("重新扫描 adb 设备").clicked() {
                    self.refresh_devices();
                }
                if self.pending > 0 {
                    ui.add(egui::Spinner::new().size(16.0));
                    if let Some(l) = &self.busy_label {
                        ui.label(RichText::new(l.as_str()).weak());
                    }
                }
            });
            ui.add_space(6.0);
        });
    }

    fn nav(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("nav")
            .resizable(false)
            .exact_width(148.0)
            .show(ctx, |ui| {
                ui.add_space(8.0);
                for page in Page::ALL {
                    let selected = self.page == page;
                    let text = format!("{}  {}", page.icon(), page.title());
                    if ui
                        .add_sized(
                            [ui.available_width(), 34.0],
                            egui::SelectableLabel::new(selected, RichText::new(text).size(15.0)),
                        )
                        .clicked()
                    {
                        self.page = page;
                        self.on_page_enter(page);
                    }
                }
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(6.0);
                if ui
                    .add_sized(
                        [ui.available_width(), 28.0],
                        egui::Button::new(RichText::new("⟳ 刷新全部").size(13.0)),
                    )
                    .clicked()
                {
                    self.refresh_devices();
                    self.refresh_info();
                    self.refresh_apps();
                }
                ui.add_space(20.0);
                if let Some(info) = &self.info {
                    ui.label(RichText::new("本机概览").small().weak());
                    ui.label(RichText::new(format!("电量 {}%", info.battery_capacity)).small());
                    ui.label(RichText::new(format!("内存 {}", info.mem_line())).small());
                }
            });
    }

    fn on_page_enter(&mut self, page: Page) {
        match page {
            Page::Apps => {
                if self.apps.is_empty() {
                    self.refresh_apps();
                }
            }
            Page::Files => {
                if self.files.entries.is_empty() {
                    self.open_dir(self.files.dir.clone());
                }
            }
            Page::Logs => {
                if self.logs.files.is_empty() {
                    self.load_log_files();
                }
            }
            _ => {}
        }
    }

    fn bottom_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("statusbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                let dot = if self.serial.is_some() { "●" } else { "○" };
                let color = if self.serial.is_some() {
                    Color32::from_rgb(60, 180, 90)
                } else {
                    Color32::from_rgb(200, 80, 80)
                };
                ui.label(RichText::new(dot).color(color));
                ui.label(RichText::new(self.status.clone()).small());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(err) = &self.error {
                        let short: String = err.lines().next().unwrap_or("").chars().take(160).collect();
                        ui.label(RichText::new(short).color(Color32::from_rgb(220, 90, 90)).small());
                    }
                });
            });
        });
    }

    fn toast_window(&mut self, ctx: &egui::Context) {
        let Some((text, at)) = self.toast.clone() else { return };
        if at.elapsed() > Duration::from_secs(4) {
            self.toast = None;
            return;
        }
        let text = text.lines().take(4).collect::<Vec<_>>().join("\n");
        egui::Window::new("提示")
            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -60.0])
            .collapsible(false)
            .resizable(false)
            .title_bar(false)
            .show(ctx, |ui| {
                ui.label(text);
            });
        ctx.request_repaint_after(Duration::from_millis(250));
    }

    fn confirm_window(&mut self, ctx: &egui::Context) {
        let Some(confirm) = self.confirm.clone() else { return };
        let (title, body, yes): (&str, String, &str) = match &confirm {
            Confirm::Reboot => (
                "确认重启",
                "设备将立即重启，未保存的操作可能丢失。".to_string(),
                "重启",
            ),
            Confirm::Shutdown => (
                "确认关机",
                "设备将关机，需要长按电源键重新开机。".to_string(),
                "关机",
            ),
            Confirm::Uninstall(id) => (
                "确认卸载",
                format!("将卸载小程序 {id}，其数据目录也会被删除。"),
                "卸载",
            ),
            Confirm::DeleteFile(p) => ("确认删除", format!("将删除 {p}，此操作不可撤销。"), "删除"),
            Confirm::ClearCache => (
                "确认清理缓存",
                "将删除小程序共享的图片缓存。".to_string(),
                "清理",
            ),
        };
        let mut open = true;
        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(body.as_str());
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(yes).clicked() {
                        match confirm.clone() {
                            Confirm::Reboot => self.reboot(),
                            Confirm::Shutdown => self.shutdown_device(),
                            Confirm::Uninstall(id) => self.uninstall_app(id),
                            Confirm::DeleteFile(p) => self.delete_path(p),
                            Confirm::ClearCache => self.clear_cache(),
                        }
                        self.confirm = None;
                    }
                    if ui.button("取消").clicked() {
                        self.confirm = None;
                    }
                });
            });
        if !open {
            self.confirm = None;
        }
    }

    /// 解锁设备 shell 的密码输入窗口。
    ///
    /// 设备重启后 `/tmp` 被清空，所有 shell 命令都会被拦截并提示
    /// `login with "adb shell auth" to continue.`，需要输入设备密码解锁。
    fn unlock_window(&mut self, ctx: &egui::Context) {
        if !self.show_unlock {
            return;
        }
        let mut open = true;
        let mut submit = false;
        egui::Window::new("解锁设备 shell")
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label("设备重启后 shell 命令会被拦截，需要输入设备密码解锁。");
                ui.label("提示：密码连续错误 3 次会退出，请确认后重试。");
                ui.add_space(6.0);
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.unlock_pwd)
                        .password(true)
                        .hint_text("设备密码")
                        .desired_width(220.0),
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    submit = true;
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("解锁").clicked() {
                        submit = true;
                    }
                    if ui.button("取消").clicked() {
                        self.show_unlock = false;
                        self.unlock_pwd.clear();
                    }
                });
            });
        if submit {
            let pwd = self.unlock_pwd.clone();
            self.show_unlock = false;
            self.unlock_pwd.clear();
            self.unlock_shell_with_password(pwd);
        }
        if !open {
            self.show_unlock = false;
            self.unlock_pwd.clear();
        }
    }

    /// 供页面使用的统一状态提示。
    pub fn card(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
        egui::Frame::none()
            .fill(ui.style().visuals.faint_bg_color)
            .rounding(egui::Rounding::same(6.0))
            .inner_margin(egui::Margin::same(10.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(title).strong());
                ui.add_space(4.0);
                add(ui);
            });
        ui.add_space(8.0);
    }

    pub fn kv(ui: &mut Ui, key: &str, value: &str) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{key}：")).weak());
            ui.label(RichText::new(value).strong());
        });
    }
}

