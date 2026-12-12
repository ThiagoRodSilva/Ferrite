#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod browser;
mod navigation;
mod shortcuts;
mod ui;

use eframe::egui;
use wry::dpi::{LogicalPosition, LogicalSize};
use wry::Rect;

use browser::Browser;
use ui::{ToolbarResponse, UiAction};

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
}

impl FerriteApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_style(&cc.egui_ctx);

        Self {
            browser: Browser::new(),
            address: String::new(),
            address_has_focus: false,
            request_address_focus: false,
            window_title: "Ferrite".to_string(),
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
                    .open_tab(frame, bounds, navigation::HOME_URL, ctx)
                {
                    self.address = self.browser.active_url();
                }
            }
            UiAction::CloseTab(index) => {
                self.browser.close_tab(index);
                if self.browser.tabs().is_empty() {
                    self.browser
                        .open_tab(frame, bounds, navigation::HOME_URL, ctx);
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

    fn update_title(&mut self, ctx: &egui::Context) {
        let active = self.browser.active_title();
        let title = if active == "Ferrite" {
            "Ferrite".to_string()
        } else {
            format!("{active} - Ferrite")
        };

        if title != self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
    }
}

impl eframe::App for FerriteApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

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
                self.browser.open_tab(frame, bounds, &url, &ctx);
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
                if let Some(error) = self.browser.error() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(40.0);
                        ui.heading("Ferrite");
                        ui.label(error);
                        ui.add_space(6.0);
                        ui.label("Digite uma URL acima para tentar abrir a WebView novamente.");
                    });
                }
            });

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

fn webview_bounds(ctx: &egui::Context, toolbar_bottom: f32) -> Rect {
    let content = ctx.content_rect();
    let zoom = ctx.zoom_factor();

    let left = content.min.x * zoom;
    let top = toolbar_bottom * zoom;
    let bottom = content.max.y * zoom;
    let width = content.width() * zoom;

    Rect {
        position: LogicalPosition::new(left, top).into(),
        size: LogicalSize::new(width.max(0.0), (bottom - top).max(0.0)).into(),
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
