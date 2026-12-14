//! 概览页。

use eframe::egui;
use egui::{Color32, RichText, Ui};

use crate::app::{App, Page};

impl App {
    pub fn ui_dashboard(&mut self, ui: &mut Ui) {
        if self.adb.is_none() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new("未找到 adb")
                        .size(22.0)
                        .strong()
                        .color(Color32::from_rgb(220, 90, 90)),
                );
                ui.add_space(8.0);
                if let Some(e) = &self.adb_err {
                    ui.label(e);
                }
                ui.add_space(14.0);
                if ui.button("前往设置").clicked() {
                    self.page = Page::Settings;
                }
            });
            return;
        }

        ui.add_space(4.0);
        let Some(info) = self.info.clone() else {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new());
                ui.label("正在读取设备信息…");
                if ui.button("重新读取").clicked() {
                    self.refresh_info();
                }
            });
            return;
        };

        ui.horizontal(|ui| {
            if ui.button("⟳ 刷新").clicked() {
                self.refresh_info();
            }
            if ui.button("解锁 shell").on_hover_text("允许执行包含 ; | > 等符号的复合命令（重启后失效）").clicked() {
                self.unlock_shell();
            }
            if ui.button("截图").clicked() {
                self.take_screenshot();
                self.page = Page::Screen;
            }
        });
        ui.add_space(6.0);

        App::card(ui, "设备", |ui| {
            egui::Grid::new("dev_grid").num_columns(2).spacing([16.0, 5.0]).show(ui, |ui| {
                App::kv(ui, "序列号", self.serial.as_deref().unwrap_or("—"));
                App::kv(ui, "主机名", &info.hostname);
                ui.end_row();
                App::kv(ui, "系统", info.os_release.lines().next().unwrap_or("—"));
                App::kv(
                    ui,
                    "内核",
                    info.uname.split(" #").next().unwrap_or(&info.uname),
                );
                ui.end_row();
                App::kv(ui, "板卡", info.board.trim());
                App::kv(ui, "运行时长", info.uptime.trim());
                ui.end_row();
                App::kv(ui, "设备时间", &info.local_date);
                App::kv(ui, "IPv4", if info.ipv4.is_empty() { "—" } else { &info.ipv4 });
                ui.end_row();
                App::kv(ui, "WiFi", if info.wifi_ssid.is_empty() { "—" } else { &info.wifi_ssid });
                App::kv(
                    ui,
                    "shell 解锁",
                    if info.shell_unlocked { "已解锁" } else { "未解锁" },
                );
                ui.end_row();
            });
        });

        App::card(ui, "电源与屏幕", |ui| {
            let capacity: f32 = info.battery_capacity.parse().unwrap_or(0.0);
            ui.horizontal(|ui| {
                ui.label("电量");
                let bar = egui::ProgressBar::new(capacity / 100.0)
                    .desired_width(240.0)
                    .text(format!("{:.0}% {}", capacity, info.battery_status));
                ui.add(bar);
            });
            ui.add_space(4.0);
            App::kv(ui, "内存", &info.mem_line());
            App::kv(
                ui,
                "背光",
                &format!("{} / {}", info.backlight, info.backlight_max),
            );
            App::kv(ui, "屏幕", "960 × 266");
        });

        App::card(ui, "存储", |ui| {
            egui::Grid::new("storage_grid")
                .num_columns(5)
                .striped(true)
                .spacing([14.0, 4.0])
                .show(ui, |ui| {
                    ui.strong("挂载点");
                    ui.strong("容量");
                    ui.strong("已用");
                    ui.strong("可用");
                    ui.strong("使用率");
                    ui.end_row();
                    for s in &info.storage {
                        ui.label(&s.mount);
                        ui.label(&s.size);
                        ui.label(&s.used);
                        ui.label(&s.available);
                        let ratio: f32 = s
                            .use_percent
                            .trim_end_matches('%')
                            .parse()
                            .unwrap_or(0.0);
                        let color = if ratio >= 90.0 {
                            Color32::from_rgb(220, 90, 90)
                        } else if ratio >= 75.0 {
                            Color32::from_rgb(210, 160, 60)
                        } else {
                            Color32::from_rgb(70, 170, 100)
                        };
                        ui.label(RichText::new(&s.use_percent).color(color));
                        ui.end_row();
                    }
                });
        });

        ui.add_space(4.0);
        let unlocked = self.info.as_ref().map(|i| i.shell_unlocked).unwrap_or(false);
        if unlocked {
            ui.label(
                RichText::new("提示：复合命令（含 ; | >）可直接执行；设备重启后解锁失效，需重新解锁。")
                    .small()
                    .weak(),
            );
        } else {
            ui.label(
                RichText::new("提示：设备的 adb shell 默认允许 root 简单命令；含 ; | > 的复合命令需要先「解锁 shell」。")
                    .small()
                    .weak(),
            );
        }
    }
}
