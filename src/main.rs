#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod browser;
mod engine;
mod navigation;
mod shortcuts;
mod ui;

use std::{
    fs,
    io::Write,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use eframe::egui;
use wry::dpi::{PhysicalPosition, PhysicalSize};
use wry::Rect;

use browser::{Browser, TabMode};
use ui::{ToolbarResponse, UiAction};

const LOG_NAME: &str = "ferrite.log";
const LOG_MAX_BYTES: u64 = 1_000_000;

/// Escreve diagnóstico em `%LOCALAPPDATA%\Ferrite\ferrite.log`.
/// O release não tem console (`windows_subsystem = "windows"`), então o log é a
/// única forma de saber porque a WebView falhou.
pub(crate) fn log_line(message: &str) {
    let Some(data_dir) = dirs::data_local_dir().or_else(dirs::data_dir) else {
        return;
    };
    let dir = data_dir.join("Ferrite");
    if fs::create_dir_all(&dir).is_err() {
        return;
    }

    let path = dir.join(LOG_NAME);
    let oversized = fs::metadata(&path)
        .map(|meta| meta.len() > LOG_MAX_BYTES)
        .unwrap_or(false);

    let mut options = fs::OpenOptions::new();
    if oversized {
        options.write(true).truncate(true);
    } else {
        options.create(true).append(true);
    }

    let Ok(mut file) = options.open(&path) else {
        return;
    };
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default();
    let _ = file.write_all(format!("[{seconds}] {message}\n").as_bytes());
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([640.0, 400.0])
            .with_title("Ferrite"),
        ..Default::default()
    };

    eframe::run_native(
        "Ferrite",
        options,
        Box::new(|cc| Ok(Box::new(FerriteApp::new(cc)))),
    )
}

struct FerriteApp {
    browser: Browser,
    address: String,
    address_has_focus: bool,
    request_address_focus: bool,
    window_title: String,
    heartbeat: Instant,
}

impl FerriteApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_style(&cc.egui_ctx);
        log_line(&format!(
            "Ferrite {} iniciado, log em {:?}",
            env!("CARGO_PKG_VERSION"),
            dirs::data_local_dir()
                .or_else(dirs::data_dir)
                .map(|dir| dir.join("Ferrite").join(LOG_NAME))
        ));

        Self {
            browser: Browser::new(),
            address: String::new(),
            address_has_focus: false,
            request_address_focus: false,
            window_title: "Ferrite".to_string(),
            heartbeat: Instant::now(),
        }
    }

    fn handle_action(
        &mut self,
        action: UiAction,
        frame: &eframe::Frame,
        bounds: Rect,
        ctx: &egui::Context,
    ) {
        match action {
            UiAction::NewTab => {
                if self
                    .browser
                    .open_tab(frame, bounds, navigation::HOME_URL, ctx, TabMode::Lite)
                {
                    self.address = self.browser.active_url();
                }
            }
            UiAction::CloseTab(index) => {
                self.browser.close_tab(index);
                if self.browser.tabs().is_empty() {
                    self.browser
                        .open_tab(frame, bounds, navigation::HOME_URL, ctx, TabMode::Lite);
                }
                self.address = self.browser.active_url();
            }
            UiAction::CloseActiveTab => {
                let index = self.browser.active_index();
                self.handle_action(UiAction::CloseTab(index), frame, bounds, ctx);
                return;
            }
            UiAction::SelectTab(index) => {
                self.browser.select_tab(index);
                self.address = self.browser.active_url();
            }
            UiAction::NextTab => {
                self.browser.next_tab();
                self.address = self.browser.active_url();
            }
            UiAction::PreviousTab => {
                self.browser.previous_tab();
                self.address = self.browser.active_url();
            }
            UiAction::Back => self.browser.back(),
            UiAction::Forward => self.browser.forward(),
            UiAction::Reload => self.browser.reload_active(),
            UiAction::Home => {
                self.browser.load_active(navigation::HOME_URL);
                self.address = navigation::HOME_URL.to_string();
            }
            UiAction::ToggleMode => {
                self.browser.toggle_mode(frame, bounds, ctx);
                self.address = self.browser.active_url();
            }
            UiAction::FocusPage => {}
        }

        self.browser.apply_bounds(bounds);
        ctx.memory_mut(|memory| {
            memory.surrender_focus(egui::Id::unique(ui::ADDRESS_ID));
        });
        self.address_has_focus = false;
        self.browser.focus_active();
        ctx.request_repaint();
    }

    fn apply_render_action(
        &mut self,
        action: engine::renderer::RenderAction,
        bounds: Rect,
        ctx: &egui::Context,
    ) {
        match action {
            engine::renderer::RenderAction::Navigate(url) => {
                self.browser.load_active(&url);
                self.address = url;
            }
            engine::renderer::RenderAction::Submit(form) => {
                self.browser.submit_form(form);
                self.address = self.browser.active_url();
            }
        }

        self.browser.apply_bounds(bounds);
        ctx.request_repaint();
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let active = self.browser.active_title();
        let title = window_title(&active);

        if title != self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
    }
}

impl eframe::App for FerriteApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // egui só desenha quando acontece algo; o timer mantém o polling e o
        // log de estado rodando mesmo sem eventos. Com carregamento em
        // andamento o intervalo encurta, para a página aparecer sem esperar
        // os 5s — o fetch roda em thread e não gera evento nenhum.
        let idle = if self.browser.is_loading() {
            Duration::from_millis(100)
        } else {
            Duration::from_secs(5)
        };
        ctx.request_repaint_after(idle);

        let mut actions = self.browser.poll();
        if let Some(action) = shortcuts::from_egui(&ctx) {
            actions.push(action);
        }

        if actions.contains(&shortcuts::Action::FocusAddress) {
            actions.retain(|action| *action != shortcuts::Action::FocusAddress);
            self.request_address_focus = true;
            if !self.address_has_focus {
                self.address = self.browser.active_url();
            }
            self.browser.focus_parent();
        }

        if !self.address_has_focus && !self.request_address_focus {
            self.address = self.browser.active_url();
        }

        let toolbar: ToolbarResponse = ui::top_bar(
            ui,
            &self.browser,
            &mut self.address,
            &mut self.request_address_focus,
        );
        self.address_has_focus = toolbar.address_focused;

        let bounds = webview_bounds(&ctx, toolbar.bottom);

        let toolbar_clicked = ctx.input(|input| {
            input.pointer.any_click()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|pos| pos.y <= toolbar.bottom)
        });
        if toolbar_clicked {
            self.browser.focus_parent();
        }

        for action in actions {
            self.handle_action(shortcut_action(action), frame, bounds, &ctx);
        }
        if let Some(action) = toolbar.action {
            self.handle_action(action, frame, bounds, &ctx);
        }

        if toolbar.focus_page {
            self.browser.focus_active();
            ctx.request_repaint();
        }

        if let Some(text) = toolbar.navigate {
            let url = navigation::resolve(&text);
            self.address = url.clone();
            self.address_has_focus = false;
            self.request_address_focus = false;

            if self.browser.tabs().is_empty() {
                self.browser
                    .open_tab(frame, bounds, &url, &ctx, TabMode::Lite);
            } else {
                self.browser.load_active(&url);
            }
            self.browser.focus_active();
            ctx.request_repaint();
        }

        let had_tabs = !self.browser.tabs().is_empty();
        self.browser.ensure_initial_tab(frame, bounds, &ctx);
        if !had_tabs && !self.browser.tabs().is_empty() {
            self.address = self.browser.active_url();
            self.address_has_focus = false;
            ctx.request_repaint();
        }

        self.browser.apply_bounds(bounds);

        egui::CentralPanel::no_frame()
            .frame(egui::Frame::NONE.fill(egui::Color32::from_rgb(18, 18, 20)))
            .show(ui, |ui| {
                // Modo Lite: a engine Rust pura desenha a página aqui.
                if self.browser.active_is_lite() {
                    if let Some(action) = self.browser.render_lite(ui) {
                        self.apply_render_action(action, bounds, &ctx);
                    }
                    return;
                }
                if let Some(error) = self.browser.error() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(60.0);
                        ui.label(egui::RichText::new("Ferrite não conseguiu abrir a página").size(24.0));
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new(error).size(16.0));
                        ui.add_space(12.0);
                        ui.label(egui::RichText::new(
                            "Instale a WebView2 Runtime da Microsoft e digite uma URL acima para tentar de novo.",
                        ).size(14.0));
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(
                                "Os detalhes ficam em %LOCALAPPDATA%\\Ferrite\\ferrite.log",
                            )
                            .size(13.0)
                            .color(egui::Color32::from_rgb(150, 150, 155)),
                        );
                    });
                }
            });

        if self.heartbeat.elapsed() >= Duration::from_secs(5) {
            self.heartbeat = Instant::now();
            log_line(&format!(
                "estado: {} | bounds={bounds:?}",
                self.browser.describe()
            ));
        }

        self.update_title(&ctx);
    }
}

fn shortcut_action(action: shortcuts::Action) -> UiAction {
    match action {
        shortcuts::Action::NewTab => UiAction::NewTab,
        shortcuts::Action::CloseTab => UiAction::CloseActiveTab,
        shortcuts::Action::Reload => UiAction::Reload,
        shortcuts::Action::NextTab => UiAction::NextTab,
        shortcuts::Action::PreviousTab => UiAction::PreviousTab,
        shortcuts::Action::FocusAddress => UiAction::FocusPage,
    }
}

/// Título da janela: "Ferrite" enquanto a aba ativa não tem título.
pub(crate) fn window_title(active: &str) -> String {
    if active == "Ferrite" {
        "Ferrite".to_string()
    } else {
        format!("{active} - Ferrite")
    }
}

fn webview_bounds(ctx: &egui::Context, toolbar_bottom: f32) -> Rect {
    let content = ctx.content_rect();
    // `content_rect()` e `toolbar_bottom` estão em pontos lógicos do egui.
    // `pixels_per_point()` inclui a escala do monitor; a conversão para pixels
    // físicos acontece aqui porque a wry trata `Physical` como valor final e
    // não reaplica a escala do HWND.
    let scale = ctx.pixels_per_point();

    let left = content.min.x * scale;
    let top = toolbar_bottom * scale;
    let bottom = content.max.y * scale;
    let width = content.width() * scale;

    Rect {
        position: PhysicalPosition::new(left.round() as i32, top.round() as i32).into(),
        size: PhysicalSize::new(
            width.max(0.0).round() as u32,
            (bottom - top).max(0.0).round() as u32,
        )
        .into(),
    }
}

fn configure_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = egui::Color32::from_rgb(32, 32, 34);
    visuals.window_fill = egui::Color32::from_rgb(24, 24, 26);
    visuals.extreme_bg_color = egui::Color32::from_rgb(18, 18, 20);
    visuals.selection.bg_fill = egui::Color32::from_rgb(52, 86, 132);
    visuals.hyperlink_color = egui::Color32::from_rgb(110, 160, 230);

    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals(visuals);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(4.0, 3.0);
        style.spacing.button_padding = egui::vec2(6.0, 2.0);
        style.spacing.interact_size.y = 20.0;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_title_marks_page_name() {
        assert_eq!(window_title("Ferrite"), "Ferrite");
        assert_eq!(window_title("example.com"), "example.com - Ferrite");
    }

    /// Entrada headless: tela 800x600 em pontos, escala 2.0 do monitor.
    fn screen_input() -> egui::RawInput {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        };
        input.viewports.insert(
            egui::ViewportId::ROOT,
            egui::ViewportInfo {
                native_pixels_per_point: Some(2.0),
                ..Default::default()
            },
        );
        input
    }

    #[test]
    fn webview_bounds_skips_toolbar_and_scales() {
        let ctx = egui::Context::default();
        let bounds = {
            let bounds = std::cell::Cell::new(Rect::default());
            let mut output = ctx.run_pass(screen_input(), |ctx| {
                bounds.set(webview_bounds(ctx, 70.0));
            });
            output.textures_delta.clear();
            bounds.get()
        };

        match bounds.position {
            wry::dpi::Position::Physical(pos) => {
                assert_eq!(pos.x, 0);
                assert_eq!(pos.y, 140);
            }
            other => panic!("expected physical position, got {other:?}"),
        }
        match bounds.size {
            wry::dpi::Size::Physical(size) => {
                assert_eq!(size.width, 1600);
                assert_eq!(size.height, 1060);
            }
            other => panic!("expected physical size, got {other:?}"),
        }
    }
}
