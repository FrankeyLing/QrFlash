//! 三个页面：生成、扫描、历史。

use std::collections::HashSet;

use egui::{Color32, RichText, Ui};

use crate::app::{App, ExportState, ImportState, Tab};
use crate::qr::{self, Ec};
use crate::storage::Direction;
use crate::theme;

/// 主窗口字体 scale 与控件间距在 theme 里统一定义，这里只排布局。
pub fn generate(app: &mut App, ui: &mut Ui) {
    egui::ScrollArea::vertical()
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            ui.add_space(2.0);
            ui.columns(2, |cols| {
                generate_left(app, &mut cols[0]);
                generate_preview(app, &mut cols[1]);
            });
        });
}

fn generate_left(app: &mut App, ui: &mut Ui) {
    ui.label(RichText::new("内容").size(13.0).color(theme::MUTED));
    ui.add_space(6.0);
    let response = ui.add(
        egui::TextEdit::multiline(&mut app.text)
            .desired_width(f32::INFINITY)
            .desired_rows(7)
            .hint_text("例如 https://example.com，或一段文字、邮箱、电话")
            .font(egui::TextStyle::Body),
    );
    if response.changed() {
        app.last_gen = None;
        app.qr_error = None;
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if ui.button("粘贴").clicked() {
            app.paste_into_generate();
        }
        if ui.button("示例链接").clicked() {
            app.text = "https://github.com/FrankeyLing/QrFlash".to_string();
            app.last_gen = None;
            app.qr_error = None;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("清空").clicked() {
                app.text.clear();
                app.last_gen = None;
                app.qr = None;
                app.qr_texture = None;
                app.qr_error = None;
            }
        });
    });
    ui.label(
        RichText::new(format!(
            "{} 字节 · 支持链接、纯文本、邮箱、电话与中文",
            app.text.as_bytes().len()
        ))
        .size(11.5)
        .color(theme::FAINT),
    );

    ui.add_space(18.0);
    ui.label(RichText::new("纠错级别").size(13.0).color(theme::MUTED));
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        for ec in Ec::ALL {
            let selected = app.ec == ec;
            let button = egui::Button::new(
                RichText::new(ec.label())
                    .size(13.5)
                    .color(if selected { Color32::WHITE } else { theme::TEXT }),
            )
            .fill(if selected { theme::ACCENT_DARK } else { theme::SURFACE })
            .stroke(if selected {
                egui::Stroke::new(1.0, theme::ACCENT)
            } else {
                egui::Stroke::new(1.0, theme::BORDER)
            })
            .min_size(egui::vec2(74.0, 34.0));
            if ui.add(button).clicked() {
                app.ec = ec;
                app.last_gen = None;
                app.store.set_ec(ec.key());
            }
        }
    });
    ui.add_space(5.0);
    ui.label(
        RichText::new("L 7% 容量大、码更疏；H 30% 容错强，适合打印、曲面或远距离")
            .size(11.5)
            .color(theme::FAINT),
    );

    ui.add_space(18.0);
    if let Some(err) = &app.qr_error {
        egui::Frame::NONE
            .fill(theme::ERROR_DARK)
            .stroke(egui::Stroke::new(1.0, theme::ERROR))
            .corner_radius(10)
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                ui.label(RichText::new("无法生成").size(13.0).strong().color(theme::ERROR));
                ui.label(RichText::new(err).size(12.5).color(theme::ERROR));
            });
        ui.add_space(12.0);
    }

    egui::Frame::NONE
        .fill(theme::SURFACE)
        .stroke(egui::Stroke::new(1.0, theme::BORDER))
        .corner_radius(12)
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            info_row(ui, "复制二维码图片", "图片直接进剪贴板，可粘到微信、QQ、文档");
            info_row(ui, "保存 PNG", "高分辨率 PNG 写到本机，不经过任何服务器");
            info_row(ui, "历史记录", "复制或保存时会记一条；可在「历史」页关闭");
        });
}

fn generate_preview(app: &mut App, ui: &mut Ui) {
    ui.label(RichText::new("预览").size(13.0).color(theme::MUTED));
    ui.add_space(6.0);
    egui::Frame::NONE
        .fill(Color32::WHITE)
        .corner_radius(16)
        .inner_margin(egui::Margin::same(18))
        .show(ui, |ui| {
            ui.set_min_width(340.0);
            ui.set_min_height(330.0);
            ui.scope(|ui| {
                ui.visuals_mut().override_text_color = Some(Color32::from_rgb(105, 112, 120));
                if let Some(tex) = &app.qr_texture {
                    ui.vertical_centered(|ui| {
                        let side = ui.available_width().min(360.0);
                        ui.add(
                            egui::Image::new((tex.id(), egui::vec2(side, side)))
                                .maintain_aspect_ratio(true),
                        );
                    });
                } else {
                    ui.vertical_centered(|ui| {
                        ui.add_space(105.0);
                        ui.label(RichText::new("输入内容后").size(16.0));
                        ui.label(RichText::new("这里显示二维码").size(14.0));
                        ui.add_space(105.0);
                    });
                }
            });
        });
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if let Some(qr) = &app.qr {
            chip(ui, qr.ec.label(), theme::ACCENT, theme::ACCENT_DARK);
            chip(
                ui,
                &format!("v{} · {} 模块", qr.version(), qr.modules),
                theme::MUTED,
                theme::SURFACE,
            );
            chip(
                ui,
                qr::content_kind(&qr.text),
                theme::GREEN,
                theme::GREEN_DARK,
            );
        } else {
            chip(ui, "等待内容", theme::FAINT, theme::SURFACE);
        }
    });
    ui.add_space(12.0);

    let has_qr = app.qr.is_some();
    ui.add_enabled_ui(has_qr, |ui| {
        if ui
            .add_sized(
                [ui.available_width(), 42.0],
                egui::Button::new(
                    RichText::new("复制二维码图片")
                        .size(15.0)
                        .strong()
                        .color(Color32::from_rgb(4, 20, 30)),
                )
                .fill(theme::ACCENT),
            )
            .clicked()
        {
            app.copy_qr_image();
        }
    });
    ui.add_space(6.0);
    ui.add_enabled_ui(has_qr, |ui| {
        ui.horizontal(|ui| {
            let half = (ui.available_width() - 6.0) / 2.0;
            if ui
                .add_sized(
                    [half, 36.0],
                    egui::Button::new(RichText::new("保存 PNG").color(theme::TEXT))
                        .fill(theme::SURFACE_HI)
                        .stroke(egui::Stroke::new(1.0, theme::BORDER)),
                )
                .clicked()
            {
                app.save_qr_png();
            }
            if ui
                .add_sized(
                    [half, 36.0],
                    egui::Button::new(RichText::new("复制文本").color(theme::TEXT))
                        .fill(theme::SURFACE_HI)
                        .stroke(egui::Stroke::new(1.0, theme::BORDER)),
                )
                .clicked()
            {
                let text = app.text.clone();
                app.copy_text(&text, "复制文本");
            }
        });
    });
    ui.add_space(7.0);
    ui.label(
        RichText::new("提示：复制的是图片本身，不是文件路径。")
            .size(11.5)
            .color(theme::FAINT),
    );
}

pub fn scan(app: &mut App, ui: &mut Ui) {
    egui::ScrollArea::vertical()
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            ui.heading("扫描二维码");
            ui.label(
                RichText::new("拖入图片、选择文件，或直接 Ctrl+V 粘贴剪贴板里的图片")
                    .size(12.5)
                    .color(theme::MUTED),
            );
            ui.add_space(14.0);

            egui::Frame::NONE
                .fill(theme::SURFACE)
                .stroke(egui::Stroke::new(1.0, theme::BORDER))
                .corner_radius(16)
                .inner_margin(egui::Margin::same(18))
                .show(ui, |ui| {
                    ui.set_min_height(210.0);
                    ui.vertical_centered(|ui| {
                        ui.add_space(4.0);
                        if let Some(tex) = &app.scan.preview {
                            ui.add(
                                egui::Image::from_texture(tex)
                                    .max_height(170.0)
                                    .maintain_aspect_ratio(true),
                            );
                            if let Some(name) = &app.scan.preview_name {
                                ui.label(
                                    RichText::new(name).size(12.0).color(theme::MUTED),
                                );
                            }
                        } else {
                            ui.add_space(47.0);
                            ui.label(
                                RichText::new("把二维码图片拖到这里")
                                    .size(19.0)
                                    .color(theme::TEXT),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("或点下面的按钮 / Ctrl+V 粘贴（Win+V 历史图片也可以）")
                                    .size(12.5)
                                    .color(theme::FAINT),
                            );
                            ui.add_space(47.0);
                        }
                    });
                });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("选择图片文件")
                                .color(Color32::from_rgb(4, 20, 30)),
                        )
                        .fill(theme::ACCENT),
                    )
                    .clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter(
                            "图片",
                            &["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff"],
                        )
                        .pick_file()
                {
                    app.tab = Tab::Scan;
                    app.decode_file(
                        &ui.ctx().clone(),
                        path,
                        "文件",
                    );
                }
                if ui.button("从剪贴板识别（Ctrl+V）").clicked() {
                    let ctx = ui.ctx().clone();
                    app.paste_from_clipboard(&ctx);
                }
                if ui.button("清空图片").clicked() {
                    app.scan = crate::app::ScanState::default();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new("PNG · JPEG · WebP · BMP · GIF · TIFF · 不上传")
                            .size(11.0)
                            .color(theme::FAINT),
                    );
                });
            });

            if app.scan.busy {
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    let elapsed = app
                        .scan
                        .started
                        .map(|s| s.elapsed().as_millis())
                        .unwrap_or(0);
                    ui.label(
                        RichText::new(format!("正在识别…  {} ms", elapsed))
                            .size(13.0)
                            .color(theme::ACCENT),
                    );
                });
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            }

            if let Some(err) = &app.scan.error {
                ui.add_space(14.0);
                egui::Frame::NONE
                    .fill(theme::ERROR_DARK)
                    .stroke(egui::Stroke::new(1.0, theme::ERROR))
                    .corner_radius(10)
                    .inner_margin(egui::Margin::same(14))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(err).size(13.0).color(theme::ERROR),
                        );
                    });
            }

            if !app.scan.results.is_empty() {
                ui.add_space(14.0);
                scan_result(app, ui);
            }
        });
}

fn scan_result(app: &mut App, ui: &mut Ui) {
    let total = app.scan.results.len();
    let mut copy = false;
    let mut open = false;
    let mut generate = false;
    let mut clear = false;
    let mut next = 0i64;

    egui::Frame::NONE
        .fill(theme::SURFACE)
        .stroke(egui::Stroke::new(1.0, theme::GREEN))
        .corner_radius(14)
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                chip(ui, "识别成功", theme::GREEN, theme::GREEN_DARK);
                let text = app.scan.results[app.scan.shown].text.clone();
                chip(ui, qr::content_kind(&text), theme::ACCENT, theme::ACCENT_DARK);
                if total > 1 {
                    chip(
                        ui,
                        &format!("{}/{}", app.scan.shown + 1, total),
                        theme::MUTED,
                        theme::SURFACE_HI,
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} · {} ms",
                            app.scan.results[app.scan.shown].strategy, app.scan.elapsed_ms
                        ))
                        .size(10.5)
                        .color(theme::FAINT),
                    );
                });
            });
            ui.add_space(8.0);

            let text = app.scan.results[app.scan.shown].text.clone();
            egui::Frame::NONE
                .fill(theme::EXTREME_BG)
                .stroke(egui::Stroke::new(1.0, theme::BORDER))
                .corner_radius(10)
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(170.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&text).monospace().size(13.0).color(theme::TEXT),
                                )
                                .wrap(),
                            );
                        });
                });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("复制文本")
                                .strong()
                                .color(Color32::from_rgb(4, 20, 30)),
                        )
                        .fill(theme::ACCENT),
                    )
                    .clicked()
                {
                    copy = true;
                }
                let is_link = text.starts_with("http://") || text.starts_with("https://");
                ui.add_enabled_ui(is_link, |ui| {
                    if ui.button("在浏览器打开").clicked() {
                        open = true;
                    }
                });
                if ui.button("用来生成二维码").clicked() {
                    generate = true;
                }
                if total > 1 {
                    if ui.button("上一个").clicked() {
                        next = -1;
                    }
                    if ui.button("下一个").clicked() {
                        next = 1;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("清除结果").clicked() {
                        clear = true;
                    }
                });
            });
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!(
                    "{} · {}",
                    if app.scan.recorded {
                        "本次识别已记入历史（可在「历史」页关闭）"
                    } else {
                        "历史记录已关闭，本次识别不会写入"
                    },
                    app.scan.source
                ))
                .size(11.0)
                .color(theme::FAINT),
            );
        });

    if next != 0 {
        let n = app.scan.results.len() as i64;
        app.scan.shown = ((app.scan.shown as i64 + next + n) % n) as usize;
    }
    if copy {
        let text = app.scan.results[app.scan.shown].text.clone();
        app.copy_plain(&text, "识别结果已复制到剪贴板");
    }
    if open {
        let text = app.scan.results[app.scan.shown].text.clone();
        if let Err(e) = webbrowser::open(&text) {
            app.toast_err(format!("打开链接失败：{e}"));
        }
    }
    if generate {
        let text = app.scan.results[app.scan.shown].text.clone();
        app.use_text_for_generate(text);
    }
    if clear {
        app.scan.results.clear();
        app.scan.shown = 0;
        app.scan.error = None;
    }
}

pub fn history(app: &mut App, ui: &mut Ui) {
    ui.heading("历史记录");
    ui.add_space(2.0);
    ui.label(
        RichText::new("默认记录「生成」与「解析」两个方向的内容；只保存在本机。")
            .size(12.0)
            .color(theme::MUTED),
    );
    ui.add_space(10.0);

    let mut enabled = app.store.settings.history_enabled;
    if ui
        .checkbox(&mut enabled, "记录生成与解析历史")
        .on_hover_text("关闭后不再写入新记录，已有记录仍然可以查看、删除和导出")
        .changed()
    {
        app.store.set_history_enabled(enabled);
        app.toast_ok(if enabled {
            "历史记录已开启"
        } else {
            "历史记录已关闭"
        });
    }
    ui.label(
        RichText::new(format!("保存在：{}", app.store.history_path().display()))
            .size(11.0)
            .color(theme::FAINT),
    );

    ui.add_space(14.0);
    let total = app.store.entries.len();
    let selected_count = app
        .store
        .entries
        .iter()
        .filter(|e| app.selected.contains(&e.id))
        .count();

    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut app.search)
                .hint_text("搜索内容或来源")
                .desired_width(230.0),
        );
        ui.add_space(4.0);
        if ui.button("全选").clicked() {
            let ids: Vec<String> = filtered_ids(app);
            app.selected.extend(ids);
        }
        if ui.button("取消选择").clicked() {
            app.selected.clear();
        }
        if ui
            .add_enabled(
                selected_count > 0,
                egui::Button::new(
                    RichText::new(format!("删除所选 {selected_count}")).color(theme::ERROR),
                )
                .fill(theme::ERROR_DARK)
                .stroke(egui::Stroke::new(1.0, theme::ERROR)),
            )
            .clicked()
        {
            let ids: HashSet<String> = app.selected.clone();
            let removed = app.store.delete_ids(&ids);
            app.selected.clear();
            app.toast_ok(format!("已删除 {removed} 条历史"));
        }
        if ui
            .add_enabled(
                total > 0,
                egui::Button::new(RichText::new("清空全部").color(theme::ERROR)),
            )
            .clicked()
        {
            app.confirm_clear = true;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("导入 7z").clicked() {
                app.import = Some(ImportState {
                    path: None,
                    password: String::new(),
                    error: None,
                });
            }
            if ui
                .add_enabled(
                    total > 0,
                    egui::Button::new(RichText::new("导出 7z").color(theme::TEXT)),
                )
                .clicked()
            {
                app.export = Some(ExportState {
                    only_selected: selected_count > 0,
                    password: String::new(),
                    confirm: String::new(),
                    error: None,
                    show_password: false,
                });
            }
        });
    });
    ui.add_space(12.0);

    if total == 0 {
        egui::Frame::NONE
            .fill(theme::SURFACE)
            .stroke(egui::Stroke::new(1.0, theme::BORDER))
            .corner_radius(12)
            .inner_margin(egui::Margin::same(20))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(24.0);
                    ui.label(RichText::new("还没有历史记录").size(16.0).color(theme::TEXT));
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("生成时复制/保存二维码，或扫描一张图，这里就会出现记录。")
                            .size(12.5)
                            .color(theme::FAINT),
                    );
                    ui.add_space(24.0);
                });
            });
        return;
    }

    let filtered = filtered_indices(app);
    if filtered.is_empty() {
        ui.label(
            RichText::new("没有匹配的记录").size(13.0).color(theme::FAINT),
        );
        return;
    }

    let mut copy: Option<String> = None;
    let mut generate: Option<String> = None;
    let mut delete: Option<String> = None;
    let entries = &app.store.entries;
    let selected = &mut app.selected;
    egui::ScrollArea::vertical()
        .auto_shrink([false; 2])
        .show_rows(ui, 64.0, filtered.len(), |ui, range| {
            for i in range {
                let entry = &entries[filtered[i]];
                egui::Frame::NONE
                    .fill(theme::SURFACE)
                    .stroke(egui::Stroke::new(1.0, theme::BORDER))
                    .corner_radius(10)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_min_height(44.0);
                        ui.horizontal(|ui| {
                            let mut checked = selected.contains(&entry.id);
                            if ui.checkbox(&mut checked, "").changed() {
                                if checked {
                                    selected.insert(entry.id.clone());
                                } else {
                                    selected.remove(&entry.id);
                                }
                            }
                            let (fg, bg) = match entry.direction {
                                Direction::Generate => (theme::ACCENT, theme::ACCENT_DARK),
                                Direction::Decode => (theme::GREEN, theme::GREEN_DARK),
                            };
                        chip(ui, entry.direction.label(), fg, bg);
                            ui.add_space(2.0);
                            ui.vertical(|ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(entry.preview())
                                            .size(13.5)
                                            .color(theme::TEXT),
                                    )
                                    .truncate(),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{} · {} · {} 字",
                                        entry.time_label(),
                                        entry.source,
                                        entry.text.chars().count()
                                    ))
                                    .size(11.0)
                                    .color(theme::FAINT),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("删除").clicked() {
                                        delete = Some(entry.id.clone());
                                    }
                                    if ui.small_button("生成").clicked() {
                                        generate = Some(entry.text.clone());
                                    }
                                    if ui.small_button("复制").clicked() {
                                        copy = Some(entry.text.clone());
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(6.0);
            }
        });

    if let Some(id) = delete {
        let ids: HashSet<String> = HashSet::from([id]);
        let removed = app.store.delete_ids(&ids);
        app.selected.retain(|id| !ids.contains(id));
        app.toast_ok(format!("已删除 {removed} 条历史"));
    }
    if let Some(text) = copy {
        app.copy_plain(&text, "历史内容已复制到剪贴板");
    }
    if let Some(text) = generate {
        app.use_text_for_generate(text);
    }
}

fn chip(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) {
    egui::Frame::NONE
        .fill(bg)
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.5).color(fg));
        });
}

fn info_row(ui: &mut Ui, title: &str, body: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(title).size(12.5).strong().color(theme::TEXT));
        ui.label(RichText::new(body).size(12.0).color(theme::FAINT));
    });
    ui.add_space(5.0);
}
/// 当前搜索过滤后的条目下标（按 store.entries 的原始顺序，已是时间倒序）。
pub fn filtered_indices(app: &App) -> Vec<usize> {
    let needle = app.search.trim().to_lowercase();
    app.store
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            needle.is_empty()
                || e.text.to_lowercase().contains(&needle)
                || e.source.to_lowercase().contains(&needle)
        })
        .map(|(i, _)| i)
        .collect()
}

pub fn filtered_ids(app: &App) -> Vec<String> {
    filtered_indices(app)
        .into_iter()
        .map(|i| app.store.entries[i].id.clone())
        .collect()
}
