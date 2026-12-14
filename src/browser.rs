//! Estado do navegador, abas e WebContext persistente.

use std::{
    collections::VecDeque,
    fs,
    sync::{Arc, Mutex},
};

use eframe::egui;
#[cfg(target_os = "windows")]
use wry::WebViewBuilderExtWindows as _;
use wry::{Rect, WebContext, WebView, WebViewBuilder};

use crate::log_line;
use crate::{navigation, shortcuts::Action};

#[derive(Debug)]
enum BrowserEvent {
    Title(u64, String),
    Url(u64, String),
    Shortcut(Action),
}

pub struct Tab {
    id: u64,
    title: String,
    url: String,
    webview: WebView,
    visible: bool,
}

impl Tab {
    pub fn display_title(&self) -> String {
        let title = self.title.trim();
        if !title.is_empty() {
            return title.to_string();
        }
        fallback_title(&self.url)
    }
}

/// Título de aba sem título carregado: o host da URL ou "New Tab".
fn fallback_title(url: &str) -> String {
    match host_of(url) {
        Some(host) => host.to_string(),
        None => "New Tab".to_string(),
    }
}

fn host_of(url: &str) -> Option<&str> {
    let rest = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    let host = rest.split(['/', '?', '#']).next()?;
    (!host.is_empty()).then_some(host)
}

/// Args extra do WebView2 no Windows.
///
/// A WebView2 compõe a janela filha via DirectComposition quando
/// `RemoveRedirectionBitmap` está ativo (padrão nas versões recentes do
/// runtime): sobre o canvas OpenGL do `egui_glow` a janela `WRY_WEBVIEW`
/// não aparece, e a página fica só atrás do `CentralPanel` opaco.
/// `with_additional_browser_args` **substitui** os defaults da wry, então
/// eles são repetidos aqui.
#[cfg(target_os = "windows")]
fn windows_webview_browser_args() -> &'static str {
    "--disable-features=RemoveRedirectionBitmap,msWebOOUI,msPdfOOUI,msSmartScreenProtection"
}

pub struct Browser {
    // `tabs` precisa ser declarado antes do contexto: WebViews são dropadas primeiro.
    tabs: Vec<Tab>,
    context: WebContext,
    active: usize,
    events: Arc<Mutex<VecDeque<BrowserEvent>>>,
    next_id: u64,
    initial_attempted: bool,
    error: Option<String>,
    last_bounds: Option<Rect>,
}

impl Browser {
    pub fn new() -> Self {
        let (context, warning) = data_context();
        if let Some(warning) = warning {
            eprintln!("ferrite: {warning}");
        }

        Self {
            tabs: Vec::new(),
            context,
            active: 0,
            events: Arc::new(Mutex::new(VecDeque::new())),
            next_id: 1,
            initial_attempted: false,
            error: None,
            last_bounds: None,
        }
    }

    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    pub fn active_index(&self) -> usize {
        self.active
    }

    pub fn active_url(&self) -> String {
        self.tabs
            .get(self.active)
            .map(|tab| tab.url.clone())
            .unwrap_or_default()
    }

    pub fn active_title(&self) -> String {
        self.tabs
            .get(self.active)
            .map(Tab::display_title)
            .unwrap_or_else(|| "Ferrite".to_string())
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Resumo do estado das abas, usado pelo log periódico.
    ///
    /// Inclui o retângulo real da janela filha via `bounds()`, para comparar
    /// com o que foi pedido em `set_bounds` (no Windows o retorno é em pixels
    /// físicos, então o valor deve ser maior sob escala HiDPI).
    pub fn describe(&self) -> String {
        let tabs: Vec<String> = self
            .tabs
            .iter()
            .map(|tab| {
                let real = match tab.webview.bounds() {
                    Ok(rect) => format!("{rect:?}"),
                    Err(err) => format!("erro={err}"),
                };
                format!(
                    "(id={} visivel={} pedido={:?} real={} titulo={:?} url={})",
                    tab.id, tab.visible, self.last_bounds, real, tab.title, tab.url
                )
            })
            .collect();

        format!("abas={}", tabs.join(", "))
    }

    /// Lê a fila preenchida pelos callbacks da WebView.
    pub fn poll(&mut self) -> Vec<Action> {
        let mut actions = Vec::new();
        let mut queue = self.events.lock().unwrap();

        while let Some(event) = queue.pop_front() {
            match event {
                BrowserEvent::Title(id, title) => {
                    if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) {
                        tab.title = title;
                    }
                }
                BrowserEvent::Url(id, url) => {
                    if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) {
                        tab.url = url;
                    }
                }
                BrowserEvent::Shortcut(action) => actions.push(action),
            }
        }

        actions
    }

    pub fn ensure_initial_tab(&mut self, frame: &eframe::Frame, bounds: Rect, ctx: &egui::Context) {
        if self.tabs.is_empty() && !self.initial_attempted {
            self.initial_attempted = true;
            self.open_tab(frame, bounds, navigation::HOME_URL, ctx);
        }
    }

    /// Cria e ativa uma aba. Retorna `false` se a WebView falhar.
    pub fn open_tab(
        &mut self,
        frame: &eframe::Frame,
        bounds: Rect,
        url: &str,
        ctx: &egui::Context,
    ) -> bool {
        self.error = None;
        let id = self.next_id;
        self.next_id += 1;

        log_line(&format!("abrindo aba {id} url={url} bounds={bounds:?}"));

        let events = self.events.clone();
        let repaint = ctx.clone();

        let navigation_events = events.clone();
        let navigation_repaint = repaint.clone();
        let title_events = events.clone();
        let title_repaint = repaint.clone();
        let ipc_events = events;
        let ipc_repaint = repaint;

        let builder = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_url(url)
            .with_bounds(bounds)
            .with_visible(true)
            .with_focused(true)
            .with_initialization_script(crate::shortcuts::INIT_SCRIPT)
            .with_navigation_handler(move |url| {
                navigation_events
                    .lock()
                    .unwrap()
                    .push_back(BrowserEvent::Url(id, url));
                navigation_repaint.request_repaint();
                true
            })
            .with_document_title_changed_handler(move |title| {
                title_events
                    .lock()
                    .unwrap()
                    .push_back(BrowserEvent::Title(id, title));
                title_repaint.request_repaint();
            })
            .with_ipc_handler(move |request| {
                if let Some(action) = crate::shortcuts::parse_ipc(request.body()) {
                    ipc_events
                        .lock()
                        .unwrap()
                        .push_back(BrowserEvent::Shortcut(action));
                    ipc_repaint.request_repaint();
                }
            });

        #[cfg(target_os = "windows")]
        let builder = builder.with_additional_browser_args(windows_webview_browser_args());

        match builder.build_as_child(frame) {
            Ok(webview) => {
                self.tabs.push(Tab {
                    id,
                    title: String::new(),
                    url: url.to_string(),
                    webview,
                    visible: true,
                });
                self.active = self.tabs.len() - 1;
                log_line(&format!("aba {id} criada (total={})", self.tabs.len()));
                true
            }
            Err(err) => {
                log_line(&format!("aba {id} falhou: {err}"));
                self.error = Some(format!("Falha ao criar o WebView: {err}"));
                false
            }
        }
    }

    /// Novo `active` depois de remover a aba `index` de `len` abas.
    /// `None` se o índice não existe (nada é removido).
    pub fn close_tab(&mut self, index: usize) {
        if let Some(active) = close_index(self.tabs.len(), self.active, index) {
            self.tabs.remove(index);
            self.active = active;
        }
    }

    pub fn select_tab(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.active = index;
        }
    }

    pub fn next_tab(&mut self) {
        if !self.tabs.is_empty() {
            self.active = (self.active + 1) % self.tabs.len();
        }
    }

    pub fn previous_tab(&mut self) {
        if !self.tabs.is_empty() {
            self.active = (self.active + self.tabs.len() - 1) % self.tabs.len();
        }
    }

    pub fn load_active(&mut self, url: &str) {
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.url = url.to_string();
            log_line(&format!("carregando {} na aba {}", url, tab.id));
            if let Err(err) = tab.webview.load_url(url) {
                log_line(&format!("load_url falhou na aba {}: {err}", tab.id));
                self.error = Some(format!("Falha ao navegar: {err}"));
            }
        }
    }

    pub fn reload_active(&mut self) {
        if let Some(tab) = self.tabs.get(self.active) {
            let _ = tab.webview.reload();
        }
    }

    pub fn back(&mut self) {
        if let Some(tab) = self.tabs.get(self.active) {
            let _ = tab.webview.go_back();
        }
    }

    pub fn forward(&mut self) {
        if let Some(tab) = self.tabs.get(self.active) {
            let _ = tab.webview.go_forward();
        }
    }

    pub fn focus_active(&self) {
        if let Some(tab) = self.tabs.get(self.active) {
            let _ = tab.webview.focus();
        }
    }

    pub fn focus_parent(&self) {
        if let Some(tab) = self.tabs.get(self.active) {
            let _ = tab.webview.focus_parent();
        }
    }

    /// Mostra só a aba ativa e reaplica os bounds em todas as abas.
    ///
    /// Os bounds são reenviados em todo frame: no Windows a wry instala um
    /// subclass no HWND pai que redefine os bounds do WebView para a área
    /// cliente inteira quando chega `WM_SIZE`. Com cache, a redefinição ficava
    /// permanente e a WebView cobria a barra.
    pub fn apply_bounds(&mut self, bounds: Rect) {
        if self.last_bounds != Some(bounds) {
            log_line(&format!("bounds agora {bounds:?}"));
            self.last_bounds = Some(bounds);
        }

        for (index, tab) in self.tabs.iter_mut().enumerate() {
            let should_show = index == self.active;
            if tab.visible != should_show {
                let _ = tab.webview.set_visible(should_show);
                tab.visible = should_show;
                log_line(&format!("aba {} visivel={should_show}", tab.id));
            }
            let actual = tab.webview.bounds().ok();
            if !should_reapply_bounds(self.last_bounds, actual, bounds) {
                continue;
            }
            if let Err(err) = tab.webview.set_bounds(bounds) {
                log_line(&format!("aba {} set_bounds falhou: {err}", tab.id));
            }
        }
    }
}

/// Decide se `set_bounds` precisa ser reenviado.
///
/// A wry redefine os bounds da janela filha no `WM_SIZE` do pai
/// (`resize_to_parent` em `webview2/mod.rs`), então cachear só o último
/// valor pedido não basta: depois de um resize o retângulo real pode
/// divergir do desejado. Chamar `set_bounds` em todo frame ocioso, por outro
/// lado, só queima `SetWindowPos` sem necessidade.
fn should_reapply_bounds(
    last_bounds: Option<Rect>,
    actual_bounds: Option<Rect>,
    desired: Rect,
) -> bool {
    last_bounds != Some(desired) || actual_bounds != Some(desired)
}

/// Novo `active` depois de remover a aba `index` de `len` abas.
/// `None` se o índice não existe (nada é removido).
fn close_index(len: usize, active: usize, index: usize) -> Option<usize> {
    if index >= len {
        return None;
    }

    let remaining = len - 1;
    Some(if remaining == 0 {
        0
    } else if active > index {
        active - 1
    } else if active >= remaining {
        remaining - 1
    } else {
        active
    })
}

fn data_context() -> (WebContext, Option<String>) {
    let data_dir = dirs::data_local_dir()
        .or_else(dirs::data_dir)
        .map(|dir| dir.join("Ferrite").join("webview2"));

    if let Some(dir) = &data_dir {
        log_line(&format!("perfil WebView2 em {}", dir.display()));
    }

    match data_dir {
        Some(dir) => match fs::create_dir_all(&dir) {
            Ok(()) => (WebContext::new(Some(dir)), None),
            Err(err) => (
                WebContext::default(),
                Some(format!(
                    "não foi possível criar {} ({err}); usando o diretório padrão do WebView2",
                    dir.display()
                )),
            ),
        },
        None => (
            WebContext::default(),
            Some("diretório de dados indisponível; usando o padrão do WebView2".to_string()),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Retângulo desejado, em pixels físicos, como `webview_bounds` devolve.
    fn sample_rect() -> Rect {
        Rect {
            position: wry::dpi::PhysicalPosition::new(0, 140).into(),
            size: wry::dpi::PhysicalSize::new(1600, 720).into(),
        }
    }

    /// Retângulo que a wry impõe no `WM_SIZE`: a área cliente inteira, sem
    /// descontar a barra superior.
    fn parent_rect() -> Rect {
        Rect {
            position: wry::dpi::PhysicalPosition::new(0, 0).into(),
            size: wry::dpi::PhysicalSize::new(1600, 840).into(),
        }
    }

    #[test]
    fn skips_redundant_set_bounds_when_desired_matches_actual() {
        let desired = sample_rect();
        assert!(!should_reapply_bounds(
            Some(desired),
            Some(desired),
            desired
        ));
    }

    #[test]
    fn reapplies_bounds_when_wry_resets_actual_bounds_after_resize() {
        let desired = sample_rect();
        let reset = parent_rect();
        assert!(should_reapply_bounds(Some(desired), Some(reset), desired));
        // Primeiro frame: nada aplicado ainda.
        assert!(should_reapply_bounds(None, Some(desired), desired));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_args_disable_remove_redirection_bitmap() {
        let args = windows_webview_browser_args();
        assert!(args.contains("--disable-features="), "{args}");
        assert!(args.contains("RemoveRedirectionBitmap"), "{args}");
        // Defaults da wry, que `with_additional_browser_args` substitui.
        assert!(
            args.contains("msWebOOUI,msPdfOOUI,msSmartScreenProtection"),
            "{args}"
        );
    }

    #[test]
    fn close_out_of_range_is_noop() {
        assert_eq!(close_index(3, 1, 3), None);
        assert_eq!(close_index(0, 0, 0), None);
    }

    #[test]
    fn close_only_tab_resets_active() {
        assert_eq!(close_index(1, 0, 0), Some(0));
    }

    #[test]
    fn close_tab_before_active_shifts_active() {
        assert_eq!(close_index(3, 2, 0), Some(1));
        assert_eq!(close_index(4, 2, 1), Some(1));
    }

    #[test]
    fn close_active_tab_keeps_position() {
        assert_eq!(close_index(3, 1, 1), Some(1));
    }

    #[test]
    fn close_tab_after_active_keeps_active() {
        assert_eq!(close_index(3, 0, 2), Some(0));
    }

    #[test]
    fn close_last_of_two_active_first() {
        assert_eq!(close_index(2, 0, 1), Some(0));
    }

    #[test]
    fn fallback_title_uses_host() {
        assert_eq!(fallback_title("https://example.com/x?y"), "example.com");
        assert_eq!(fallback_title("about:blank"), "about:blank");
    }

    #[test]
    fn fallback_title_without_host_is_new_tab() {
        assert_eq!(fallback_title("https://"), "New Tab");
        assert_eq!(fallback_title(""), "New Tab");
    }
}
