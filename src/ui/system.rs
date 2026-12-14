//! 系统控制页：电源、亮度、音量、网络与常用系统命令。

use eframe::egui;
use egui::{RichText, Ui};

use crate::app::{App, Confirm};

impl App {
    pub fn ui_system(&mut self, ui: &mut Ui) {
        let mut set_brightness: Option<u32> = None;
        let mut set_volume: Option<u32> = None;
        let mut unlock = false;
        let mut run_cmd: Option<String> = None;
        let mut inject: Option<String> = None;

        App::card(ui, "屏幕与声音", |ui| {
            let max: f32 = self
                .info
                .as_ref()
                .and_then(|i| i.backlight_max.parse::<f32>().ok())
                .filter(|v| *v > 0.0)
                .unwrap_or(255.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::Slider::new(&mut self.brightness, 0.0..=max)
                        .text("背光亮度")
                        .clamping(egui::SliderClamping::Always),
                );
                if ui.button("应用亮度").clicked() {
                    set_brightness = Some(self.brightness.max(1.0) as u32);
                }
            });
            ui.horizontal(|ui| {
                ui.add(
                    egui::Slider::new(&mut self.volume, 0.0..=100.0).text("音量（百分比）"),
                );
                if ui.button("应用音量").clicked() {
                    set_volume = Some(self.volume as u32);
                }
            });
            ui.label(
                RichText::new("写入亮度会先自动解锁 shell（写入 /sys/class/backlight）。")
                    .small()
                    .weak(),
            );
        });

        App::card(ui, "设备操作", |ui| {
            ui.horizontal(|ui| {
                if ui.button("重启设备").clicked() {
                    self.confirm = Some(Confirm::Reboot);
                }
                if ui.button("关机").clicked() {
                    self.confirm = Some(Confirm::Shutdown);
                }
                if ui.button("解锁 shell").clicked() {
                    unlock = true;
                }
                if ui.button("清理图片缓存").clicked() {
                    self.confirm = Some(Confirm::ClearCache);
                }
            });
            ui.add_space(6.0);
            egui::Grid::new("sys_cmds").num_columns(3).spacing([10.0, 6.0]).show(ui, |ui| {
                for (label, cmd) in [
                    ("内存占用（进程）", "memoryApp"),
                    ("QuickJS 内存", "memoryUsage"),
                    ("GC 后内存", "memoryUsageGC"),
                    ("trim 图片缓存", "trimImageCache"),
                    ("开始 Monkey", "beginMonkey"),
                    ("停止 Monkey", "stopMonkey"),
                ] {
                    if ui.small_button(label).clicked() {
                        run_cmd = Some(cmd.to_string());
                    }
                }
            });
        });

        App::card(ui, "网络（ADB over TCP）", |ui| {
            ui.horizontal(|ui| {
                ui.label("地址：");
                ui.add(
                    egui::TextEdit::singleline(&mut self.connect_endpoint)
                        .hint_text("127.0.0.1:5555")
                        .desired_width(220.0),
                );
                if ui.button("连接").clicked() {
                    let ep = self.connect_endpoint.clone();
                    self.connect_tcp(ep);
                }
                if ui.button("断开").clicked() {
                    self.disconnect_tcp();
                }
                if ui.button("重启 adb 服务").clicked() {
                    self.restart_adb_server();
                }
            });
            ui.label(
                RichText::new(format!(
                    "WiFi：{} · IPv4：{}",
                    self.info
                        .as_ref()
                        .map(|i| i.wifi_ssid.clone())
                        .unwrap_or_default(),
                    self.info
                        .as_ref()
                        .map(|i| i.ipv4.clone())
                        .unwrap_or_default()
                ))
                .small()
                .weak(),
            );
        });

        App::card(ui, "键盘注入（injectKey）", |ui| {
            ui.horizontal(|ui| {
                ui.label("keyCode：");
                ui.add(
                    egui::TextEdit::singleline(&mut self.inject_keycode)
                        .hint_text("如 4（返回）、24（音量+）")
                        .desired_width(120.0),
                );
                if ui.button("发送").clicked() {
                    inject = Some(self.inject_keycode.clone());
                }
            });
            ui.label(
                RichText::new("键值以设备实际映射为准，可先在终端试 miniapp_cli injectKey <code>。")
                    .small()
                    .weak(),
            );
        });

        if unlock {
            self.unlock_shell();
        }
        if let Some(v) = set_brightness {
            self.set_brightness(v);
        }
        if let Some(v) = set_volume {
            self.set_volume(v);
        }
        if let Some(cmd) = run_cmd {
            self.run_custom_miniapp(cmd);
        }
        if let Some(code) = inject {
            self.inject_key(code);
        }
    }
}


