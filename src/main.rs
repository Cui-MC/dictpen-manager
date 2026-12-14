//! 有道词典笔管理器：入口。
//!
//! 默认启动图形界面；带参数时走命令行模式（便于脚本化与自检）：
//! ```text
//! dictpen devices                列出设备
//! dictpen info                   设备概览
//! dictpen apps                   已安装小程序
//! dictpen install <file.amr>     安装小程序
//! dictpen uninstall <appid>      卸载小程序
//! dictpen start <appid> [page]   启动小程序
//! dictpen screenshot <out.png>   截图并保存
//! dictpen shell <命令...>         执行 shell 命令
//! dictpen unlock [密码]          解锁设备 shell（设备重启后需密码走 adb shell auth）
//! dictpen logs [文件名]           查看 /userdata/applog
//! ```

mod adb;
mod app;
mod cli;
mod config;
mod model;
mod ui;


fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if let Some(first) = args.first() {
        if first != "--gui" && first != "-g" && !first.starts_with("--") {
            cli::run(&args);
            return Ok(());
        }
    }

    #[cfg(windows)]
    hide_console();

    let cfg = config::Config::load();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([880.0, 560.0])
            .with_title("有道词典笔管理器"),
        ..Default::default()
    };

    eframe::run_native(
        "有道词典笔管理器",
        options,
        Box::new(move |cc| {
            install_fonts(&cc.egui_ctx);
            let app = app::App::new(cfg);
            Ok(Box::new(app) as Box<dyn eframe::App>)
        }),
    )
}

/// 图形界面模式隐藏控制台窗口（命令行模式保留，便于脚本读取输出）。
#[cfg(windows)]
fn hide_console() {
    unsafe {
        #[link(name = "user32")]
        extern "system" {
            fn GetConsoleWindow() -> *mut std::ffi::c_void;
            fn ShowWindow(hwnd: *mut std::ffi::c_void, cmd: i32) -> i32;
        }
        let hwnd = GetConsoleWindow();
        if !hwnd.is_null() {
            // SW_HIDE = 0
            ShowWindow(hwnd, 0);
        }
    }
}

/// 载入中文字体（egui 默认字体不含 CJK，不装会显示方块）。
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    // 只使用单一 TTF，避免 TTC 集合字体解析问题。
    let candidates = [
        r"C:\Windows\Fonts\simhei.ttf",
        r"C:\Windows\Fonts\Deng.ttf",
        r"C:\Windows\Fonts\simsun.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
        "/System/Library/Fonts/PingFang.ttc",
    ];
    let mut loaded = false;
    for path in candidates {
        let Ok(bytes) = std::fs::read(path) else { continue };
        fonts
            .font_data
            .insert("cjk".to_owned(), egui::FontData::from_owned(bytes));
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            if let Some(list) = fonts.families.get_mut(&family) {
                list.insert(0, "cjk".to_owned());
            }
        }
        loaded = true;
        break;
    }
    if loaded {
        ctx.set_fonts(fonts);
    }
}

