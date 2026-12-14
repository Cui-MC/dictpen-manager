//! 终端页：直接执行设备 shell 命令。

use eframe::egui;
use egui::{Color32, RichText, Ui};

use crate::app::App;

impl App {
    pub fn ui_terminal(&mut self, ui: &mut Ui) {
        let mut unlock = false;
        let mut clear = false;
        ui.horizontal(|ui| {
            if ui.button("解锁 shell").clicked() {
                unlock = true;
            }
            if ui.button("清屏").clicked() {
                clear = true;
            }
            ui.label(
                RichText::new("含 ; | > && 的复合命令需要先解锁（重启后失效）")
                    .small()
                    .weak(),
            );
        });
        if unlock {
            self.unlock_shell();
        }
        if clear {
            self.term.lines.clear();
        }

        let height = (ui.available_height() - 64.0).max(160.0);
        let mut scroll = egui::ScrollArea::vertical()
            .max_height(height)
            .auto_shrink([false, false])
            .stick_to_bottom(true);
        if self.pending > 0 {
            scroll = scroll.stick_to_bottom(true);
        }
        scroll.show(ui, |ui| {
            if self.term.lines.is_empty() {
                ui.label(
                    RichText::new("输入命令后回车执行，例如：\n  ls -la /userdisk\n  cat /etc/os-release\n  miniapp_cli\n  df -h")
                        .weak(),
                );
            }
            for (is_cmd, text) in &self.term.lines {
                if *is_cmd {
                    ui.label(
                        RichText::new(format!("$ {text}"))
                            .monospace()
                            .color(Color32::from_rgb(90, 180, 110)),
                    );
                } else {
                    ui.add(
                        egui::Label::new(RichText::new(text).monospace().size(12.0))
                            .wrap_mode(egui::TextWrapMode::Extend),
                    );
                }
            }
        });

        ui.add_space(4.0);
        ui.separator();
        ui.add_space(4.0);

        let mut submit = false;
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 80.0).max(120.0);
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.term.input)
                    .hint_text("输入 shell 命令，回车执行")
                    .desired_width(width)
                    .font(egui::TextStyle::Monospace),
            );
            if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                submit = true;
            }
            if ui.button("执行").clicked() {
                submit = true;
            }
            if response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                if let Some(cmd) = self.term.history.last().cloned() {
                    self.term.input = cmd;
                }
            }
        });

        if submit {
            let line = std::mem::take(&mut self.term.input);
            self.run_command(line);
        }
    }
}
