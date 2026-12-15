//! Barra superior nativa: abas, navegação, endereço e tema escuro.

use eframe::egui;

use crate::browser::Browser;

pub const ADDRESS_ID: &str = "ferrite-address";
const TOOLBAR_HEIGHT: f32 = 70.0;
const BAR_BG: egui::Color32 = egui::Color32::from_rgb(32, 32, 34);
const ADDRESS_BG: egui::Color32 = egui::Color32::from_rgb(20, 20, 22);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiAction {
    NewTab,
    CloseTab(usize),
    CloseActiveTab,
    SelectTab(usize),
    NextTab,
    PreviousTab,
    Back,
    Forward,
    Reload,
    Home,
    /// Troca a aba ativa entre a engine Rust pura e a WebView2.
    ToggleMode,
    FocusPage,
}

pub struct ToolbarResponse {
    pub bottom: f32,
    pub action: Option<UiAction>,
    pub navigate: Option<String>,
    pub address_focused: bool,
    pub focus_page: bool,
}

pub fn top_bar(
    ui: &mut egui::Ui,
    browser: &Browser,
    address: &mut String,
    focus_address: &mut bool,
) -> ToolbarResponse {
    let mut action = None;
    let mut navigate = None;
    let mut focus_page = false;
    let mut address_focused = false;

    let response = egui::Panel::top("ferrite-toolbar")
        .exact_size(TOOLBAR_HEIGHT)
        .frame(
            egui::Frame::NONE
                .fill(BAR_BG)
                .inner_margin(egui::Margin::symmetric(6, 4)),
        )
        .show(ui, |ui| {
            egui::ScrollArea::horizontal()
                .id_salt("ferrite-tabs")
                .max_height(24.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (index, tab) in browser.tabs().iter().enumerate() {
                            let selected = index == browser.active_index();
                            let label = tab_label(&tab.display_title());

                            if ui.selectable_label(selected, label).clicked() {
                                action = Some(UiAction::SelectTab(index));
                            }
                            if ui.small_button("x").on_hover_text("Close tab").clicked() {
                                action = Some(UiAction::CloseTab(index));
                            }
                            ui.separator();
                        }

                        if ui.small_button("+").on_hover_text("New tab").clicked() {
                            action = Some(UiAction::NewTab);
                        }
                    });
                });

            ui.add_space(2.0);

            ui.horizontal(|ui| {
                if ui.small_button("<").on_hover_text("Back").clicked() {
                    action = Some(UiAction::Back);
                }
                if ui.small_button(">").on_hover_text("Forward").clicked() {
                    action = Some(UiAction::Forward);
                }
                if ui.small_button("R").on_hover_text("Reload").clicked() {
                    action = Some(UiAction::Reload);
                }
                if ui.small_button("H").on_hover_text("Home").clicked() {
                    action = Some(UiAction::Home);
                }
                if ui
                    .small_button(browser.active_mode_label())
                    .on_hover_text(
                        "Modo da aba: engine Rust pura (Lite) ou WebView2. Clique para trocar.",
                    )
                    .clicked()
                {
                    action = Some(UiAction::ToggleMode);
                }

                let width = ui.available_width().max(80.0) - 2.0;
                let response = ui.add_sized(
                    [width, 24.0],
                    egui::TextEdit::singleline(address)
                        .id(egui::Id::unique(ADDRESS_ID))
                        .hint_text("Search or type a URL")
                        .background_color(ADDRESS_BG),
                );

                if *focus_address {
                    response.request_focus();
                    *focus_address = false;
                    address_focused = true;
                }

                let submitted =
                    response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));

                if submitted {
                    navigate = Some(address.clone());
                    address_focused = false;
                } else if response.has_focus() {
                    address_focused = true;

                    if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                        response.surrender_focus();
                        focus_page = true;
                        address_focused = false;
                    }
                }
            });
        });

    ToolbarResponse {
        bottom: response.response.rect.bottom(),
        action,
        navigate,
        address_focused,
        focus_page,
    }
}

fn tab_label(title: &str) -> String {
    const MAX: usize = 24;
    if title.chars().count() <= MAX {
        return title.to_string();
    }

    let mut label: String = title.chars().take(MAX - 3).collect();
    label.push_str("...");
    label
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_title_is_kept() {
        assert_eq!(tab_label("abc"), "abc");
        assert_eq!(tab_label(&"x".repeat(24)), "x".repeat(24));
    }

    #[test]
    fn long_title_is_truncated() {
        let label = tab_label(&"x".repeat(25));
        assert_eq!(label.chars().count(), 24);
        assert!(label.ends_with("..."));
    }

    #[test]
    fn truncation_counts_chars_not_bytes() {
        let title = "é".repeat(30);
        let label = tab_label(&title);
        assert_eq!(label.chars().count(), 24);
        assert!(label.starts_with(&"é".repeat(21)));
    }
}
