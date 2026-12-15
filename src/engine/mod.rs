//! Engine de renderização web em Rust puro.
//!
//! Baixa a página, interpreta o HTML/CSS e desenha no egui, sem instanciar a
//! WebView2. É o modo padrão das abas; a WebView2 continua disponível por aba
//! para páginas que precisam de JS.

pub mod css;
pub mod dom;
pub mod net;
pub mod renderer;

use std::{
    sync::mpsc::{self, Receiver},
    thread,
};

use dom::ParsedPage;

/// Quantas folhas de estilo linkadas são buscadas por página.
///
/// shortcut: sem limite por tamanho nem ordenação; sites que espalham o CSS em
/// dezenas de arquivos ficam com aparência parcial.
const MAX_LINKED_SHEETS: usize = 5;

/// Pedido de carregamento: GET simples ou envio de formulário.
#[derive(Clone, Debug)]
pub enum LoadRequest {
    Get(String),
    Form(dom::FormSubmit),
}

/// Página interpretada, ou a mensagem de erro pronta para a UI.
pub type LoadOutcome = Result<ParsedPage, String>;

/// Dispara o carregamento em outra thread e devolve o receptor do resultado.
///
/// O cliente de rede é síncrono: sem thread, um timeout de 6s (conexão) + 12s
/// (leitura) congelaria a interface until a rede responder.
pub fn spawn_load(request: &LoadRequest) -> Receiver<LoadOutcome> {
    let (sender, receiver) = mpsc::sync_channel(1);
    let request = request.clone();

    thread::spawn(move || {
        let outcome = load(&request);
        // Receptor descartado (aba fechada): não há nada a atualizar.
        let _ = sender.send(outcome);
    });

    receiver
}

fn load(request: &LoadRequest) -> LoadOutcome {
    let client = net::NetworkClient::new()?;

    let (url, html) = match request {
        LoadRequest::Get(url) => client.fetch_get(url)?,
        LoadRequest::Form(form) => client.submit_form(form)?,
    };

    let (mut sheet, linked) = dom::stylesheets(&html, &url);
    for href in linked.iter().take(MAX_LINKED_SHEETS) {
        if let Ok((_, css)) = client.fetch_get(href) {
            sheet.push('\n');
            sheet.push_str(&css);
        }
    }

    Ok(dom::parse_page(&html, &url, &sheet))
}
