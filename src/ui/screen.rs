//! 截图页。

use eframe::egui;
use egui::{RichText, Ui};

use crate::app::App;

impl App {
    pub fn ui_screen(&mut self, ui: &mut Ui) {
        let mut shoot = false;
        let mut save = false;
        ui.horizontal(|ui| {
            if ui.button("⟳ 立即截图").clicked() {
                shoot = true;
            }
            ui.checkbox(&mut self.screen.auto, "每 2 秒自动截图");
            ui.separator();
            ui.label("保存为：");
            ui.add(
                egui::TextEdit::singleline(&mut self.screen.save_name)
                    .hint_text("留空则自动命名")
                    .desired_width(220.0),
            );
            if ui.button("保存 PNG").clicked() {
                save = true;
            }
        });
        if shoot {
            self.take_screenshot();
        }
        if save {
            self.save_screenshot();
        }

        ui.add_space(6.0);
        if self.screen.tex.is_none() {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("还没有截图").weak());
                ui.label(
                    RichText::new("点击「立即截图」获取词典笔当前画面（960 × 266）")
                        .small()
                        .weak(),
                );
            });
            return;
        }

        let (w, h) = self.screen.size;
        ui.label(
            RichText::new(format!(
                "分辨率 {} × {} · 最近更新 {}",
                w,
                h,
                self.screen
                    .last
                    .map(|t| format!("{:.0} 秒前", t.elapsed().as_secs_f32()))
                    .unwrap_or_else(|| "—".into())
            ))
            .small()
            .weak(),
        );
        ui.add_space(6.0);

        if let Some(tex) = &self.screen.tex {
            let size = egui::vec2(w as f32, h as f32);
            let avail = ui.available_size();
            let scale = (avail.x / size.x).min(1.0);
            ui.add(egui::Image::new(egui::load::SizedTexture::new(
                tex.id(),
                size * scale,
            )));
        }

        if self.screen.auto {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    fn save_screenshot(&mut self) {
        let Some(png) = &self.screen.png else {
            self.toast("还没有截图可保存");
            return;
        };
        let mut name = self.screen.save_name.trim().to_string();
        if name.is_empty() {
            name = format!(
                "dictpen_{}.png",
                chrono::Local::now().format("%Y%m%d_%H%M%S")
            );
        } else if !name.to_lowercase().ends_with(".png") {
            name.push_str(".png");
        }
        let dir = self.cfg.download_dir.clone();
        let target = std::path::Path::new(&dir).join(&name);
        match std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&target, png)) {
            Ok(_) => self.toast(format!("截图已保存：{}", target.display())),
            Err(e) => self.toast(format!("保存失败：{e}")),
        }
    }
}
