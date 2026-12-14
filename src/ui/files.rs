//! 文件管理页。

use eframe::egui;
use egui::{RichText, Ui};

use crate::app::{App, Confirm};

impl App {
    pub fn ui_files(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label("路径：");
            ui.add(
                egui::TextEdit::singleline(&mut self.files.dir)
                    .desired_width(420.0)
                    .font(egui::TextStyle::Monospace),
            );
            if ui.button("转到").clicked() {
                let dir = self.files.dir.clone();
                self.open_dir(dir);
            }
            if ui.button("↑ 上级").clicked() {
                let parent = parent_dir(&self.files.dir);
                self.open_dir(parent);
            }
            if ui.button("⟳").clicked() {
                let dir = self.files.dir.clone();
                self.open_dir(dir);
            }
        });
        ui.add_space(4.0);

        ui.horizontal(|ui| {
            for p in [
                "/userdisk",
                "/userdisk/Favorite",
                "/userdata",
                "/userdata/applog",
                "/etc",
                "/oem",
            ] {
                if ui.small_button(p).clicked() {
                    self.open_dir(p.to_string());
                }
            }
        });
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            if ui.button("⤒ 上传文件").clicked() {
                if let Some(path) = rfd::FileDialog::new().pick_file() {
                    let name = path
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "upload.bin".into());
                    let remote = format!("{}/{}", self.files.dir.trim_end_matches('/'), name);
                    self.push_file(path.display().to_string(), remote);
                }
            }
            ui.separator();
            ui.label("新建目录：");
            ui.add(
                egui::TextEdit::singleline(&mut self.files.new_dir)
                    .hint_text("目录名")
                    .desired_width(150.0),
            );
            if ui.button("创建").clicked() {
                let name = self.files.new_dir.trim().to_string();
                if !name.is_empty() {
                    let path = format!("{}/{}", self.files.dir.trim_end_matches('/'), name);
                    self.make_dir(path);
                    self.files.new_dir.clear();
                }
            }
            ui.separator();
            if ui.button("下载目录").clicked() {
                let dir = self.cfg.download_dir.clone();
                std::fs::create_dir_all(&dir).ok();
                if let Err(e) = opener_open_dir(&dir) {
                    self.toast(format!("无法打开下载目录: {e}"));
                }
            }
        });
        ui.add_space(8.0);

        if self.files.loading {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new());
                ui.label("读取中…");
            });
        }

        let mut open_dir: Option<String> = None;
        let mut preview: Option<String> = None;
        let mut download: Option<(String, String)> = None;
        let mut delete: Option<String> = None;
        let mut select: Option<usize> = None;
        let dir = self.files.dir.trim_end_matches('/').to_string();
        let download_dir = self.cfg.download_dir.clone();

        egui::Grid::new("files_grid")
            .num_columns(4)
            .striped(true)
            .spacing([18.0, 4.0])
            .show(ui, |ui| {
                ui.strong("名称");
                ui.strong("大小");
                ui.strong("日期");
                ui.strong("操作");
                ui.end_row();
                for (i, e) in self.files.entries.iter().enumerate() {
                    let selected = self.files.selected == Some(i);
                    let label = if e.is_dir {
                        RichText::new(format!("📁 {}", e.name)).strong()
                    } else if e.is_link {
                        RichText::new(format!("🔗 {}", e.name)).italics()
                    } else {
                        RichText::new(&e.name)
                    };
                    let mut name_clicked = false;
                    ui.horizontal(|ui| {
                        if ui.selectable_label(selected, label).clicked() {
                            name_clicked = true;
                        }
                    });
                    ui.label(RichText::new(e.size_human()).small().weak());
                    ui.label(RichText::new(&e.date_text).small().weak());
                    ui.horizontal(|ui| {
                        if ui.small_button("打开").clicked() {
                            select = Some(i);
                            if e.is_dir {
                                open_dir = Some(format!("{dir}/{}", e.name));
                            } else {
                                preview = Some(e.name.clone());
                            }
                        }
                        if ui.small_button("下载").clicked() {
                            let remote = format!("{dir}/{}", e.name);
                            let target = format!("{download_dir}/{}", e.name);
                            download = Some((remote, target));
                        }
                        if ui.small_button("删除").clicked() {
                            delete = Some(format!("{dir}/{}", e.name));
                        }
                    });
                    if name_clicked {
                        select = Some(i);
                    }
                    ui.end_row();
                }
            });

        if let Some(i) = select {
            self.files.selected = Some(i);
        }
        if let Some(d) = open_dir {
            self.open_dir(d);
        }
        if let Some(name) = preview {
            self.preview_file(name);
        }
        if let Some((remote, target)) = download {
            std::fs::create_dir_all(&download_dir).ok();
            self.pull_file(remote, target);
        }
        if let Some(p) = delete {
            self.confirm = Some(Confirm::DeleteFile(p));
        }

        // 选中项的重命名
        if let Some(i) = self.files.selected {
            if let Some(e) = self.files.entries.get(i).cloned() {
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(format!("已选：{}", e.name));
                    ui.separator();
                    ui.label("重命名为：");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.files.rename_to)
                            .hint_text(e.name.as_str())
                            .desired_width(200.0),
                    );
                    if ui.button("重命名").clicked() {
                        let to = self.files.rename_to.trim().to_string();
                        if !to.is_empty() {
                            let from = format!("{dir}/{}", e.name);
                            let target = format!("{dir}/{to}");
                            self.rename_path(from, target);
                            self.files.rename_to.clear();
                        }
                    }
                });
            }
        }

        // 文本预览窗口
        if let Some((title, body)) = self.files.preview.clone() {
            let mut open = true;
            egui::Window::new(format!("预览：{title}"))
                .open(&mut open)
                .default_size([760.0, 460.0])
                .show(ui.ctx(), |ui| {
                    egui::ScrollArea::both().show(ui, |ui| {
                        ui.add(
                            egui::Label::new(RichText::new(body).monospace().size(12.0))
                                .wrap_mode(egui::TextWrapMode::Extend),
                        );
                    });
                });
            if !open {
                self.files.preview = None;
            }
        }

        ui.add_space(10.0);
        ui.label(
            RichText::new(format!(
                "共 {} 项 · 下载目录：{}",
                self.files.entries.len(),
                self.cfg.download_dir
            ))
            .small()
            .weak(),
        );
    }
}

fn parent_dir(dir: &str) -> String {
    let t = dir.trim_end_matches('/');
    match t.rfind('/') {
        Some(0) => "/".to_string(),
        Some(i) => t[..i].to_string(),
        None => "/".to_string(),
    }
}

/// Windows 下用资源管理器打开目录。
fn opener_open_dir(dir: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(dir)
            .spawn()
            .map(|_| ())
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open").arg(dir).spawn().map(|_| ())
    }
}
