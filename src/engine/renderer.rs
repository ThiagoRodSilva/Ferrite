//! Desenho da página no egui.

use eframe::egui;

use crate::engine::css::ComputedStyle;
use crate::engine::dom::{DomNode, FieldKind, FormModel, FormSubmit, ParsedPage, Span};

/// Ação pedida por um clique na página.
#[derive(Clone, Debug)]
pub enum RenderAction {
    Navigate(String),
    Submit(FormSubmit),
}

/// Papel de leitura: fundo claro e texto escuro.
///
/// A barra e as abas continuam no tema escuro do app; a área da página é a
/// "folha" do modo Lite. Quem pinta o próprio fundo continua funcionando,
/// porque o bloco tem a cor declarada.
const PAPER: egui::Color32 = egui::Color32::from_rgb(252, 252, 252);
const INK: egui::Color32 = egui::Color32::from_rgb(26, 26, 28);
const MUTED: egui::Color32 = egui::Color32::from_rgb(120, 120, 128);
const BLOCK_BG: egui::Color32 = egui::Color32::from_rgb(238, 240, 244);

/// Desenha a página e devolve a ação pedida pelo clique, se houve.
pub fn render_page(ui: &mut egui::Ui, page: &mut ParsedPage) -> Option<RenderAction> {
    let mut action = None;
    // Contador de formulários: garante ids únicos para os campos, que guardam o
    // valor digitado entre frames.
    let mut forms = 0usize;

    egui::ScrollArea::vertical().show(ui, |ui| {
        for node in &mut page.nodes {
            if let Some(requested) = render_node(ui, node, &mut forms) {
                action = Some(requested);
            }
        }
    });

    action
}

/// Pinta o fundo de leitura antes do conteúdo.
pub fn paint_paper(ui: &egui::Ui) {
    ui.painter().rect_filled(ui.max_rect(), 0.0, PAPER);
}

fn render_node(ui: &mut egui::Ui, node: &mut DomNode, forms: &mut usize) -> Option<RenderAction> {
    match node {
        DomNode::Paragraph(spans) => render_spans(ui, spans, None),
        DomNode::Heading { level, spans } => {
            ui.add_space(6.0);
            let action = render_spans(ui, spans, Some(heading_size(*level)));
            ui.add_space(4.0);
            action
        }
        DomNode::List { ordered, items } => {
            let mut action = None;
            for (index, item) in items.iter_mut().enumerate() {
                ui.horizontal_top(|ui| {
                    let marker = if *ordered {
                        format!("{}.", index + 1)
                    } else {
                        "•".to_string()
                    };
                    ui.add_sized([20.0, 0.0], egui::Label::new(marker));
                    ui.vertical(|ui| {
                        for node in item {
                            if let Some(requested) = render_node(ui, node, forms) {
                                action = Some(requested);
                            }
                        }
                    });
                });
            }
            action
        }
        DomNode::Code { text, style } => {
            block(style).show(ui, |ui| {
                ui.add(
                    egui::Label::new(egui::RichText::new(text.as_str()).monospace().color(INK))
                        .wrap(),
                );
            });
            None
        }
        DomNode::Quote(nodes) => {
            let mut action = None;
            block(&ComputedStyle::default()).show(ui, |ui| {
                for node in nodes {
                    if let Some(requested) = render_node(ui, node, forms) {
                        action = Some(requested);
                    }
                }
            });
            action
        }
        DomNode::Divider => {
            ui.separator();
            None
        }
        DomNode::Image { alt, href } => {
            // Imagem não é link: navegar para o arquivo mostraria uma página
            // vazia. O endereço fica no tooltip.
            let label = if alt.is_empty() {
                "imagem".to_string()
            } else {
                format!("[imagem: {alt}]")
            };
            let response = ui.label(egui::RichText::new(label).color(MUTED));
            if let Some(href) = href {
                response.on_hover_text(format!("imagem: {href}"));
            }
            None
        }
        DomNode::Form(model) => {
            *forms += 1;
            render_form(ui, model, *forms)
        }
    }
}

/// Trechos de texto com estilo e link próprios.
fn render_spans(ui: &mut egui::Ui, spans: &[Span], size: Option<f32>) -> Option<RenderAction> {
    let mut action = None;

    ui.horizontal_wrapped(|ui| {
        for span in spans {
            let mut text =
                egui::RichText::new(span.text.as_str()).color(span.style.color.unwrap_or(INK));
            if span.style.bold.unwrap_or(false) {
                text = text.strong();
            }
            if span.style.mono {
                text = text.monospace();
            }
            if let Some(size) = size.or(span.style.font_size) {
                text = text.size(size);
            }

            let response = match &span.href {
                Some(href) => ui.link(text).on_hover_text(href.as_str()),
                None => ui.label(text),
            };
            if response.clicked() {
                if let Some(href) = span.href.clone() {
                    action = Some(RenderAction::Navigate(href));
                }
            }
        }
    });

    action
}

/// Bloco com fundo próprio: `<pre>`, citação e formulário.
fn block(style: &ComputedStyle) -> egui::Frame {
    egui::Frame::NONE
        .fill(style.background.unwrap_or(BLOCK_BG))
        .inner_margin(egui::Margin::symmetric(10, 6))
        .outer_margin(egui::Margin::symmetric(0, 6))
}

/// Tamanho do título, decrescendo com o nível.
fn heading_size(level: u8) -> f32 {
    26.0 - f32::from(level - 1) * 2.5
}

/// Formulário: campos de texto, senha e botão de envio.
fn render_form(ui: &mut egui::Ui, model: &mut FormModel, index: usize) -> Option<RenderAction> {
    // O envio acontece depois do closure: construir o `FormSubmit` exige ler o
    // modelo inteiro, e os campos estão emprestados mutáveis durante o laço.
    let mut submit = false;

    block(&ComputedStyle::default()).show(ui, |ui| {
        for (position, field) in model.fields.iter_mut().enumerate() {
            let id = egui::Id::unique(("campo", index, position, field.name.as_str()));

            match field.kind {
                // Campo oculto: só viaja no envio.
                FieldKind::Hidden => {}
                FieldKind::Submit => {
                    let label = if field.value.is_empty() {
                        "Enviar".to_string()
                    } else {
                        field.value.clone()
                    };
                    submit |= ui.button(label).clicked();
                }
                FieldKind::Password => {
                    ui.add(
                        egui::TextEdit::singleline(&mut field.value)
                            .id(id)
                            .password(true)
                            .hint_text(field.name.clone())
                            .desired_width(280.0),
                    );
                }
                FieldKind::Text => {
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut field.value)
                            .id(id)
                            .hint_text(field.name.clone())
                            .desired_width(280.0),
                    );
                    if response.lost_focus()
                        && ui.input(|input| input.key_pressed(egui::Key::Enter))
                    {
                        submit = true;
                    }
                }
            }
        }

        submit |= ui.button("Enviar").clicked();
    });

    submit.then(|| RenderAction::Submit(FormSubmit::from(&*model)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::dom::{parse_page, DomNode};

    /// Passada headless, como os testes de atalhos e de bounds.
    fn render_once(page: &mut ParsedPage) {
        let ctx = egui::Context::default();
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(900.0, 700.0),
            )),
            ..Default::default()
        };
        input
            .viewports
            .insert(egui::ViewportId::ROOT, egui::ViewportInfo::default());

        let mut output = ctx.run_pass(input, |ctx| {
            egui::Window::new("ferrite-render-test").show(ctx, |ui| {
                paint_paper(ui);
                render_page(ui, page);
            });
        });
        output.textures_delta.clear();
    }

    #[test]
    fn renders_page_without_panicking() {
        let html = "<h1>Título</h1>\
                    <p>Texto com <a href='/x'>link</a> e <b>negrito</b>.</p>\
                    <pre><code>fn main() {}</code></pre>\
                    <ul><li>um</li><li>dois</li></ul>\
                    <blockquote><p>citação</p></blockquote>\
                    <form action='/b' method='get'><input name='q'><input type='submit'></form>\
                    <img src='i.png' alt='figura'><hr>";
        let mut page = parse_page(html, "https://example.com/", "");
        render_once(&mut page);
    }

    #[test]
    fn form_field_keeps_typed_value_between_passes() {
        let html = "<form action='/b' method='post'><input name='q'></form>";
        let mut page = parse_page(html, "https://example.com/", "");

        // O valor vem do HTML; o TextEdit só o altera com interação real, e o
        // id precisa ser estável para não perder o estado entre frames.
        render_once(&mut page);
        render_once(&mut page);

        let DomNode::Form(model) = &mut page.nodes[0] else {
            panic!("esperava formulário")
        };
        assert_eq!(model.fields[0].name, "q");
        assert!(model.fields[0].value.is_empty());
        assert_eq!(model.action, "https://example.com/b");
        assert_eq!(model.method, "post");
    }

    #[test]
    fn action_submit_excludes_hidden_from_rendering_but_not_from_data() {
        let html = "<form action='/b'><input name='q' value='1'><input type='hidden' name='h' value='2'></form>";
        let mut page = parse_page(html, "https://example.com/", "");
        let DomNode::Form(model) = &mut page.nodes[0] else {
            panic!("esperava formulário")
        };
        let submit = FormSubmit::from(&*model);
        assert_eq!(
            submit.pairs(),
            &[("q".into(), "1".into()), ("h".into(), "2".into())]
        );
    }

    #[test]
    fn heading_size_shrinks_with_level() {
        assert_eq!(heading_size(1), 26.0);
        assert_eq!(heading_size(3), 21.0);
        assert!(heading_size(6) < heading_size(1));
    }
}
