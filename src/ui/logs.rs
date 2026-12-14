//! 日志查看页：读取 /userdata/applog 下的日志文件。

use eframe::egui;
use egui::{RichText, Ui};

use crate::app::{App, Page};

impl App {
    pub fn ui_logs(&mut self, ui: &mut Ui) {
        let files = self.logs.files.clone();
        let mut selected = self.logs.selected.clone();
        let mut auto = self.logs.auto;
        let mut open: Option<String> = None;
        let mut refresh = false;
        let mut goto_dir = false;
        let mut show_all = self.logs.show_all;
        let mut toggle_all = false;

        ui.horizontal(|ui| {
            if ui.button("⟳ 刷新文件列表").clicked() {
                refresh = true;
            }
            if ui.checkbox(&mut show_all, "显示系统日志").changed() {
                toggle_all = true;
            }
            ui.separator();
            ui.label("日志文件：");
            let current = selected
                .clone()
                .unwrap_or_else(|| "（请选择）".to_string());
            egui::ComboBox::from_id_source("log_file_pick")
                .selected_text(current)
                .width(320.0)
                .show_ui(ui, |ui| {
                    if files.is_empty() {
                        ui.label("（没有日志文件）");
                    }
                    for f in &files {
                        if ui
                            .selectable_label(selected.as_deref() == Some(f.as_str()), f)
                            .clicked()
                        {
                            open = Some(f.clone());
                        }
                    }
                });
            if ui.checkbox(&mut auto, "自动刷新（2 秒）").changed() && auto {
                if let Some(name) = &selected {
                    open = Some(name.clone());
                }
            }
            if ui.button("打开日志目录").clicked() {
                goto_dir = true;
            }
        });

        self.logs.auto = auto;
        self.logs.show_all = show_all;
        if toggle_all {
            self.load_log_files();
        }
        if refresh {
            self.load_log_files();
        }
        if goto_dir {
            self.page = Page::Files;
            self.open_dir(crate::model::paths::LOG_DIR.to_string());
        }
        if let Some(f) = open {
            selected = Some(f.clone());
            self.open_log(f);
        }
        self.logs.selected = selected;

        ui.add_space(6.0);

        let mut save = false;
        ui.horizontal(|ui| {
            ui.label("过滤：");
            ui.add(
                egui::TextEdit::singleline(&mut self.logs.filter)
                    .hint_text("只显示包含该关键字的行")
                    .desired_width(300.0),
            );
            if ui.button("保存到本地").clicked() {
                save = true;
            }
            ui.label(
                RichText::new(format!(
                    "{} 行 · {} 字符",
                    self.logs.content.lines().count(),
                    self.logs.content.len()
                ))
                .small()
                .weak(),
            );
        });
        if save {
            self.save_log_to_local();
        }
        ui.add_space(4.0);

        let filter = self.logs.filter.trim().to_lowercase();
        let shown: String = if filter.is_empty() {
            self.logs.content.clone()
        } else {
            self.logs
                .content
                .lines()
                .filter(|l| l.to_lowercase().contains(&filter))
                .collect::<Vec<_>>()
                .join("\n")
        };

        let height = (ui.available_height() - 10.0).max(160.0);
        ui.separator();
        egui::ScrollArea::vertical()
            .max_height(height)
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show(ui, |ui| {
                if shown.is_empty() {
                    ui.label(RichText::new("（无内容）").weak());
                } else {
                    ui.add(
                        egui::Label::new(RichText::new(&shown).monospace().size(12.0))
                            .wrap_mode(egui::TextWrapMode::Extend),
                    );
                }
            });
    }

    fn save_log_to_local(&mut self) {
        let name = self
            .logs
            .selected
            .clone()
            .unwrap_or_else(|| "logcat.txt".into());
        let dir = self.cfg.download_dir.clone();
        let target = format!(
            "{}/{}_{}",
            dir,
            chrono::Local::now().format("%Y%m%d_%H%M%S"),
            name.replace('/', "_")
        );
        match std::fs::create_dir_all(&dir).and_then(|_| {
            std::fs::write(&target, self.logs.content.as_bytes())
        }) {
            Ok(_) => self.toast(format!("日志已保存：{target}")),
            Err(e) => self.toast(format!("保存失败：{e}")),
        }
    }
}
