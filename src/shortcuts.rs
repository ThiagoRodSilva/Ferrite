//! Atalhos de teclado nativos e pontes vindas da WebView.

use eframe::egui;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    NewTab,
    CloseTab,
    Reload,
    FocusAddress,
    NextTab,
    PreviousTab,
}

/// Mapeia uma tecla pressionada no egui para uma ação.
pub fn from_key(modifiers: egui::Modifiers, key: egui::Key) -> Option<Action> {
    if key == egui::Key::F5 {
        return Some(Action::Reload);
    }

    if !(modifiers.ctrl || modifiers.command) {
        return None;
    }

    match key {
        egui::Key::T => Some(Action::NewTab),
        egui::Key::W => Some(Action::CloseTab),
        egui::Key::L => Some(Action::FocusAddress),
        egui::Key::R => Some(Action::Reload),
        egui::Key::Tab if modifiers.shift => Some(Action::PreviousTab),
        egui::Key::Tab => Some(Action::NextTab),
        _ => None,
    }
}

/// Lê o primeiro atalho pressionado neste frame.
pub fn from_egui(ctx: &egui::Context) -> Option<Action> {
    ctx.input(|input| {
        input.events.iter().find_map(|event| match event {
            egui::Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } => from_key(*modifiers, *key),
            _ => None,
        })
    })
}

/// Converte uma mensagem enviada pelo script injetado na WebView.
pub fn parse_ipc(message: &str) -> Option<Action> {
    match message.trim().strip_prefix("shortcut:")? {
        "new_tab" => Some(Action::NewTab),
        "close_tab" => Some(Action::CloseTab),
        "reload" => Some(Action::Reload),
        "focus_address" => Some(Action::FocusAddress),
        "next_tab" => Some(Action::NextTab),
        "prev_tab" => Some(Action::PreviousTab),
        _ => None,
    }
}

/// Instalado em cada documento. A WebView2 foca no conteúdo, então os atalhos
/// nativos do egui não chegam enquanto o usuário navega.
pub const INIT_SCRIPT: &str = r#"
(function () {
  if (window.__ferriteShortcuts) return;
  window.__ferriteShortcuts = true;

  window.addEventListener('keydown', function (event) {
    var ctrl = event.ctrlKey || event.metaKey;
    var name = null;

    if (ctrl && !event.altKey && !event.shiftKey) {
      switch (event.key.toLowerCase()) {
        case 't': name = 'new_tab'; break;
        case 'w': name = 'close_tab'; break;
        case 'l': name = 'focus_address'; break;
        case 'r': name = 'reload'; break;
      }
      if (event.key === 'Tab') name = 'next_tab';
    }

    if (ctrl && event.shiftKey && event.key === 'Tab') {
      name = 'prev_tab';
    }

    if (event.key === 'F5') {
      name = 'reload';
    }

    if (name && window.ipc && window.ipc.postMessage) {
      event.preventDefault();
      window.ipc.postMessage('shortcut:' + name);
    }
  }, true);
})();
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn ctrl() -> egui::Modifiers {
        egui::Modifiers::CTRL
    }

    #[test]
    fn ctrl_t_new_tab() {
        assert_eq!(from_key(ctrl(), egui::Key::T), Some(Action::NewTab));
    }

    #[test]
    fn f5_reloads() {
        assert_eq!(
            from_key(egui::Modifiers::default(), egui::Key::F5),
            Some(Action::Reload)
        );
    }

    #[test]
    fn plain_key_is_ignored() {
        assert_eq!(from_key(egui::Modifiers::default(), egui::Key::T), None);
    }

    #[test]
    fn ctrl_shift_tab_goes_back() {
        let modifiers = egui::Modifiers {
            shift: true,
            ..egui::Modifiers::CTRL
        };
        assert_eq!(
            from_key(modifiers, egui::Key::Tab),
            Some(Action::PreviousTab)
        );
    }

    #[test]
    fn ipc_names_parse() {
        assert_eq!(parse_ipc("shortcut:new_tab"), Some(Action::NewTab));
        assert_eq!(parse_ipc(" shortcut:close_tab "), Some(Action::CloseTab));
        assert_eq!(parse_ipc("whatever"), None);
    }
}
