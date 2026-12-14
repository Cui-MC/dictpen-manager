//! 小程序管理页。

use eframe::egui;
use egui::{RichText, Ui};

use crate::app::{App, Confirm};

impl App {
    pub fn ui_apps(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if ui.button("⟳ 刷新列表").clicked() {
                self.refresh_apps();
            }
            if ui.button("＋ 安装 .amr").clicked() {
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("小程序包", &["amr"])
                    .set_title("选择小程序包（.amr）")
                    .pick_file()
                {
                    self.install_amr(p.display().to_string());
                }
            }
            ui.separator();
            ui.label("过滤：");
            ui.add(
                egui::TextEdit::singleline(&mut self.app_filter)
                    .hint_text("appid 或名称")
                    .desired_width(180.0),
            );
            if ui.button("清空").clicked() {
                self.app_filter.clear();
            }
        });
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            ui.label("启动页：");
            ui.add(
                egui::TextEdit::singleline(&mut self.app_launch_page)
                    .hint_text("可留空，或填 home 等页面名")
                    .desired_width(200.0),
            );
            ui.label(RichText::new("（启动时传入 -- 页面名，需设备支持）").small().weak());
        });
        ui.add_space(8.0);

        let filter = self.app_filter.trim().to_lowercase();
        let rows: Vec<crate::model::MiniApp> = self
            .apps
            .iter()
            .filter(|a| {
                if filter.is_empty() {
                    return true;
                }
                a.appid.to_lowercase().contains(&filter)
                    || a.name
                        .as_deref()
                        .map(|n| n.to_lowercase().contains(&filter))
                        .unwrap_or(false)
            })
            .cloned()
            .collect();

        if rows.is_empty() {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("没有已安装的小程序").weak());
                ui.label(
                    RichText::new("点击「安装 .amr」把本地小程序包装进词典笔。")
                        .small()
                        .weak(),
                );
            });
        } else {
            let mut start_appid: Option<String> = None;
            let mut uninstall_appid: Option<String> = None;
            let launch_page = self.app_launch_page.clone();
            egui::Grid::new("apps_grid")
                .num_columns(4)
                .striped(true)
                .spacing([16.0, 6.0])
                .show(ui, |ui| {
                    ui.strong("AppID");
                    ui.strong("名称");
                    ui.strong("修改时间");
                    ui.strong("操作");
                    ui.end_row();
                    for a in &rows {
                        ui.label(RichText::new(&a.appid).monospace());
                        ui.label(a.name.clone().unwrap_or_else(|| "—".into()));
                        ui.label(RichText::new(&a.modified).small().weak());
                        ui.horizontal(|ui| {
                            if ui.small_button("启动").clicked() {
                                start_appid = Some(a.appid.clone());
                            }
                            if ui.small_button("卸载").clicked() {
                                uninstall_appid = Some(a.appid.clone());
                            }
                            if ui.small_button("数据").on_hover_text(a.data_dir.as_str()).clicked() {
                                self.files.dir = a.data_dir.clone();
                                self.page = crate::app::Page::Files;
                                self.open_dir(a.data_dir.clone());
                            }
                        });
                        ui.end_row();
                    }
                });
            if let Some(id) = start_appid {
                self.start_app(id, launch_page);
            }
            if let Some(id) = uninstall_appid {
                self.confirm = Some(Confirm::Uninstall(id));
            }
        }

        ui.add_space(14.0);
        ui.separator();
        ui.add_space(8.0);

        App::card(ui, "miniapp_cli 高级命令", |ui| {
            ui.label(
                RichText::new("设备端实际支持的命令：memoryApp、trimImageCache、debugApp <appid>、debugService <appid>、memoryUsage、memoryUsageGC、dumpMemory、install <amr>、uninstall <appid>、start <appid> --<page>、startService <appid> <service>、capture <path>、captureFB <path>、beginMonkey、stopMonkey、injectKey <keyCode>、setRenderConfig <k> <v>。")
                    .small()
                    .weak(),
            );
            ui.add_space(6.0);
            let mut custom_input = self.app_custom_cmd.clone();
            let mut exec_custom: Option<String> = None;
            ui.horizontal(|ui| {
                ui.label("参数：");
                ui.add(
                    egui::TextEdit::singleline(&mut custom_input)
                        .hint_text("例如 memoryApp")
                        .desired_width(260.0),
                );
                if ui.button("执行").clicked() {
                    exec_custom = Some(custom_input.clone());
                }
            });
            self.app_custom_cmd = custom_input;
            if let Some(c) = exec_custom {
                self.run_custom_miniapp(c);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                for (label, cmd) in [
                    ("内存占用", "memoryApp"),
                    ("QuickJS 内存", "memoryUsage"),
                    ("GC 后内存", "memoryUsageGC"),
                    ("清理图片缓存", "trimImageCache"),
                    ("开始 Monkey", "beginMonkey"),
                    ("停止 Monkey", "stopMonkey"),
                ] {
                    if ui.small_button(label).clicked() {
                        self.run_custom_miniapp(cmd.to_string());
                    }
                }
            });
        });
    }
}
