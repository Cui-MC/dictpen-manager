//! 设置页。

use eframe::egui;
use egui::{RichText, Ui};

use crate::app::App;

impl App {
    pub fn ui_settings(&mut self, ui: &mut Ui) {
        let mut detect = false;
        let mut save = false;
        let mut pick_download = false;

        App::card(ui, "adb 可执行文件", |ui| {
            ui.horizontal(|ui| {
                ui.label("路径：");
                ui.add(
                    egui::TextEdit::singleline(&mut self.cfg.adb_path)
                        .hint_text("留空则自动探测（ADB_PATH、winget、Android SDK、PATH）")
                        .desired_width(420.0),
                );
                if ui.button("浏览…").clicked() {
                    if let Some(p) = rfd::FileDialog::new()
                        .add_filter("adb", &["exe"])
                        .set_title("选择 adb.exe")
                        .pick_file()
                    {
                        self.cfg.adb_path = p.display().to_string();
                        detect = true;
                    }
                }
                if ui.button("重新探测").clicked() {
                    detect = true;
                }
            });
            ui.label(
                RichText::new(format!(
                    "当前使用：{}",
                    self.adb
                        .as_ref()
                        .map(|a| a.exe.display().to_string())
                        .unwrap_or_else(|| "未找到".into())
                ))
                .small()
                .weak(),
            );
        });

        App::card(ui, "下载与截图目录", |ui| {
            ui.horizontal(|ui| {
                ui.label("目录：");
                ui.add(
                    egui::TextEdit::singleline(&mut self.cfg.download_dir)
                        .desired_width(420.0),
                );
                if ui.button("选择…").clicked() {
                    pick_download = true;
                }
            });
            ui.label(
                RichText::new("日志保存、文件下载、截图都默认存到这里。")
                    .small()
                    .weak(),
            );
        });

        App::card(ui, "刷新与安全", |ui| {
            ui.horizontal(|ui| {
                ui.label("自动刷新设备信息：");
                ui.add(egui::DragValue::new(&mut self.cfg.refresh_secs).range(0..=60));
                ui.label("秒（0 = 关闭）");
            });
            ui.checkbox(
                &mut self.cfg.allow_unlock,
                "允许管理器自动解锁设备 shell（写 /tmp/.adb_auth_verified）",
            );
            ui.label(
                RichText::new("解锁只影响当前开机周期，重启后自动失效；不会修改设备固件。")
                    .small()
                    .weak(),
            );
        });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button("保存配置").clicked() {
                save = true;
            }
            ui.label(
                RichText::new("配置保存在程序目录的 dictpen.json / apps.json，可随程序一起拷贝。")
                    .small()
                    .weak(),
            );
        });

        ui.add_space(12.0);
        App::card(ui, "设备端路径速查", |ui| {
            egui::Grid::new("paths_grid")
                .num_columns(2)
                .spacing([16.0, 4.0])
                .show(ui, |ui| {
                    for (k, v) in [
                        ("小程序包目录", "/userdisk/Favorite"),
                        ("小程序数据", "/userdisk/miniapp/data/mini_app/pkg/<appid>"),
                        ("日志目录", "/userdata/applog"),
                        ("系统日志", "/userdata/syslog"),
                        ("用户数据", "/userdata/DictPenData"),
                        ("配置", "/userdata/cfg"),
                        ("系统小程序资源", "/etc/miniapp"),
                        ("厂商目录", "/oem/YoudaoDictPen"),
                    ] {
                        ui.label(RichText::new(k).weak());
                        ui.label(RichText::new(v).monospace());
                        ui.end_row();
                    }
                });
        });

        ui.add_space(8.0);
        ui.label(RichText::new(format!("版本 {} · 基于 adb 与 miniapp_cli，不修改固件。", self.version)).small().weak());

        if pick_download {
            if let Some(dir) = rfd::FileDialog::new()
                .set_title("选择下载目录")
                .pick_folder()
            {
                self.cfg.download_dir = dir.display().to_string();
            }
        }
        if detect {
            self.detect_adb();
        }
        if save {
            match self.cfg.save() {
                Ok(_) => self.toast("配置已保存"),
                Err(e) => self.toast(format!("保存失败：{e}")),
            }
        }
    }
}
