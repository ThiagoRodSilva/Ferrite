//! Árvore de documentos: HTML interpretado em nós de renderização.

use eframe::egui;
use scraper::{ElementRef, Html, Node, Selector};
use url::Url;

use crate::engine::css::{parse_declarations, ComputedStyle, Rule as CssRule, Stylesheet};

/// Link: o renderizador devolve o endereço quando o texto é clicado.
pub const LINK_COLOR: egui::Color32 = egui::Color32::from_rgb(60, 100, 220);

/// Elementos cujo conteúdo não é visível.
const SKIP_TAGS: [&str; 14] = [
    "script", "style", "noscript", "head", "svg", "math", "template", "iframe", "link", "meta",
    "base", "title", "canvas", "object",
];

/// Tags que continuam dentro do parágrafo em que estão.
const INLINE_TAGS: [&str; 27] = [
    "a", "abbr", "b", "bdi", "bdo", "big", "cite", "code", "data", "dfn", "em", "font", "i", "kbd",
    "label", "mark", "q", "ruby", "s", "samp", "small", "span", "strike", "strong", "sub", "sup",
    "time",
];

/// Trecho de texto com estilo e link opcional.
#[derive(Clone, Debug)]
pub struct Span {
    pub text: String,
    pub style: ComputedStyle,
    /// Endereço do `<a>` que envolve o texto.
    pub href: Option<String>,
}

/// Campo de formulário, com o valor que o usuário digitou.
#[derive(Clone, Debug, Default)]
pub struct FormField {
    pub name: String,
    pub kind: FieldKind,
    pub value: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FieldKind {
    #[default]
    Text,
    Password,
    Hidden,
    Submit,
}

/// Bloco de renderização.
#[derive(Clone, Debug)]
pub enum DomNode {
    Paragraph(Vec<Span>),
    Heading {
        level: u8,
        spans: Vec<Span>,
    },
    List {
        ordered: bool,
        items: Vec<Vec<DomNode>>,
    },
    /// `<pre>`: o texto é mantido como está.
    Code {
        text: String,
        style: ComputedStyle,
    },
    Quote(Vec<DomNode>),
    Divider,
    Image {
        alt: String,
        href: Option<String>,
    },
    Form(FormModel),
}

/// Formulário desenhável: campos mutáveis e para onde enviar.
#[derive(Clone, Debug)]
pub struct FormModel {
    /// URL absoluta, já resolvida contra a página.
    pub action: String,
    /// `get` ou `post`.
    pub method: String,
    pub fields: Vec<FormField>,
}

/// Formulário pronto para envio.
#[derive(Clone, Debug, Default)]
pub struct FormSubmit {
    pub action: String,
    pub method: String,
    pub fields: Vec<(String, String)>,
}

impl FormSubmit {
    /// Pares nome/valor no estado atual do formulário.
    pub fn pairs(&self) -> &[(String, String)] {
        &self.fields
    }
}

impl From<&FormModel> for FormSubmit {
    fn from(model: &FormModel) -> Self {
        Self {
            action: model.action.clone(),
            method: model.method.clone(),
            // O botão de envio não entra nos dados, como no navegador.
            fields: model
                .fields
                .iter()
                .filter(|field| field.kind != FieldKind::Submit)
                .map(|field| (field.name.clone(), field.value.clone()))
                .collect(),
        }
    }
}

/// Página interpretada, pronta para desenhar.
pub struct ParsedPage {
    pub url: String,
    pub title: String,
    pub nodes: Vec<DomNode>,
}

/// Interpreta o HTML e devolve a página.
///
/// `css` é a folha já completa: inline da página mais a dos arquivos linkados,
/// buscados pelo worker.
pub fn parse_page(html: &str, url: &str, css: &str) -> ParsedPage {
    let document = Html::parse_document(html);
    let mut builder = Builder {
        rules: compile(&Stylesheet::parse(css).rules),
        base: Url::parse(url).ok(),
    };

    let title = visible_text(&document, "title");
    let nodes = builder.blocks(document.root_element(), &ComputedStyle::default());

    ParsedPage {
        url: url.to_string(),
        title,
        nodes,
    }
}

/// CSS inline e os endereços das folhas linkadas, para o worker buscar.
///
/// shortcut: a página é interpretada duas vezes — uma aqui e outra em
/// [`parse_page`], já com o CSS completo — e no máximo 5 folhas são buscadas.
pub fn stylesheets(html: &str, base: &str) -> (String, Vec<String>) {
    let document = Html::parse_document(html);
    let base_url = Url::parse(base).ok();
    let mut inline = String::new();
    let mut linked = Vec::new();

    if let Ok(selector) = Selector::parse("style") {
        for element in document.select(&selector) {
            inline.push_str(&element.text().collect::<String>());
            inline.push('\n');
        }
    }

    if let Ok(selector) = Selector::parse("link[rel~='stylesheet']") {
        for element in document.select(&selector) {
            if let Some(href) = element.attr("href") {
                if let Some(url) = join(&base_url, href) {
                    if url.starts_with("http") {
                        linked.push(url);
                    }
                }
            }
        }
    }

    (inline, linked)
}

/// Texto visível do primeiro elemento que casa com o seletor.
fn visible_text(document: &Html, selector: &str) -> String {
    match Selector::parse(selector) {
        Ok(selector) => document
            .select(&selector)
            .next()
            .map(|element| collapse(&element.text().collect::<String>()))
            .unwrap_or_default(),
        Err(_) => String::new(),
    }
}

/// Regra compilada: seletor válido, estilo e peso.
struct Rule {
    selector: Selector,
    style: ComputedStyle,
    specificity: (u16, u16, u16),
}

/// Compila as regras, descartando seletores inválidos.
fn compile(rules: &[CssRule]) -> Vec<Rule> {
    rules
        .iter()
        .filter_map(|rule| {
            Selector::parse(&rule.selector).ok().map(|selector| Rule {
                selector,
                style: rule.style,
                specificity: rule.specificity,
            })
        })
        .collect()
}

/// Resolve um endereço relativo contra a URL base.
fn join(base: &Option<Url>, href: &str) -> Option<String> {
    match base {
        Some(base) => base.join(href).map(|url| url.to_string()).ok(),
        None => Some(href.to_string()),
    }
}

/// Colapsa os espaços do texto, como o navegador faz antes de desenhar.
///
/// A fronteira entre dois elementos inline (`Olá <b>mundo</b>`) vive no espaço
/// do texto: por isso o espaço simples é mantido, e não descartado nas
/// pontas. Trechos só de espaço viram vazio.
fn collapse(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut pending_space = false;

    for c in text.chars() {
        if c.is_whitespace() {
            pending_space = true;
        } else {
            if pending_space {
                result.push(' ');
            }
            pending_space = false;
            result.push(c);
        }
    }

    // O espaço à direita é o que separa um texto do próximo elemento inline.
    if pending_space && !result.is_empty() {
        result.push(' ');
    }

    result
}

/// Nível de `h1`..`h6`, ou `None` quando a tag não é título.
fn head_level(name: &str) -> Option<u8> {
    name.strip_prefix('h')?.parse().ok()
}

/// Padrões do navegador para as tags que a engine conhece.
fn tag_style(name: &str) -> ComputedStyle {
    let mut style = ComputedStyle::default();

    match name {
        "b" | "strong" => style.bold = Some(true),
        "code" | "kbd" | "samp" | "tt" | "pre" => style.mono = true,
        "a" => style.color = Some(LINK_COLOR),
        _ => {}
    }

    style
}

/// Constrói os nós de renderização a partir da árvore do `scraper`.
struct Builder {
    rules: Vec<Rule>,
    base: Option<Url>,
}

impl Builder {
    /// Blocos filhos de `element`.
    ///
    /// O texto solto se acumula e só vira parágrafo quando um bloco começa,
    /// para uma mistura de texto e links não quebrar em pedaços.
    fn blocks(&mut self, element: ElementRef<'_>, inherited: &ComputedStyle) -> Vec<DomNode> {
        let mut blocks = Vec::new();
        let mut spans: Vec<Span> = Vec::new();

        for child in element.children() {
            match child.value() {
                Node::Text(text) => {
                    let text = collapse(text);
                    if !text.is_empty() {
                        spans.push(Span {
                            text,
                            style: *inherited,
                            href: None,
                        });
                    }
                }
                Node::Element(_) => {
                    let child = ElementRef::wrap(child).expect("nó é elemento");
                    self.block(child, inherited, &mut blocks, &mut spans);
                }
                _ => {}
            }
        }

        if !spans.is_empty() {
            blocks.push(DomNode::Paragraph(spans));
        }

        blocks
    }

    /// Um filho elemento: bloco próprio, container ou trecho inline.
    fn block(
        &mut self,
        child: ElementRef<'_>,
        inherited: &ComputedStyle,
        blocks: &mut Vec<DomNode>,
        spans: &mut Vec<Span>,
    ) {
        let name = child.value().name();
        if SKIP_TAGS.contains(&name) {
            return;
        }

        let style = self.computed(child, inherited);
        if style.hidden {
            return;
        }

        // `<br>` só fecha o parágrafo: o texto seguinte começa um novo.
        if name == "br" {
            flush(spans, blocks);
            return;
        }

        if let Some(level) = head_level(name) {
            flush(spans, blocks);
            let text = self.inline_spans(child, &style);
            blocks.push(DomNode::Heading { level, spans: text });
            return;
        }

        // Container sem semântica própria: os filhos viram blocos. As tags
        // inline continuam no parágrafo em que estão.
        if INLINE_TAGS.contains(&name) {
            spans.extend(self.inline_spans(child, &style));
            return;
        }

        flush(spans, blocks);
        let block = match name {
            "hr" => DomNode::Divider,
            "pre" => DomNode::Code {
                text: child.text().collect(),
                style,
            },
            "ul" | "ol" => self.list(child, name == "ol", &style),
            "blockquote" | "q" => DomNode::Quote(self.blocks(child, &style)),
            "form" => DomNode::Form(self.form(child)),
            "img" => DomNode::Image {
                alt: child.attr("alt").unwrap_or_default().trim().to_string(),
                href: self.resolve(child.attr("src")),
            },
            _ => {
                blocks.extend(self.blocks(child, &style));
                return;
            }
        };
        blocks.push(block);
    }

    /// `<ul>`/`<ol>`: só os `<li>` diretos viram itens.
    fn list(
        &mut self,
        element: ElementRef<'_>,
        ordered: bool,
        inherited: &ComputedStyle,
    ) -> DomNode {
        let mut items = Vec::new();

        for child in element.children() {
            let Some(child) = ElementRef::wrap(child) else {
                continue;
            };
            if child.value().name() != "li" {
                continue;
            }
            let style = self.computed(child, inherited);
            items.push(self.blocks(child, &style));
        }

        DomNode::List { ordered, items }
    }

    /// Trechos de texto dentro de um título, link ou tag inline.
    ///
    /// Elementos de bloco encontrados no caminho são achatados: o título
    /// continua sendo uma linha de texto.
    fn inline_spans(&mut self, element: ElementRef<'_>, inherited: &ComputedStyle) -> Vec<Span> {
        let href = self.resolve(element.attr("href"));
        let mut spans = Vec::new();

        for child in element.children() {
            match child.value() {
                Node::Text(text) => {
                    let text = collapse(text);
                    if !text.is_empty() {
                        spans.push(Span {
                            text,
                            style: *inherited,
                            href: href.clone(),
                        });
                    }
                }
                Node::Element(_) => {
                    let child = ElementRef::wrap(child).expect("nó é elemento");
                    let name = child.value().name();
                    if SKIP_TAGS.contains(&name) || name == "br" {
                        continue;
                    }
                    let style = self.computed(child, inherited);
                    if style.hidden {
                        continue;
                    }

                    let mut inner = self.inline_spans(child, &style);
                    if inner.is_empty() {
                        continue;
                    }
                    // `javascript:` e `#ancora` não navegam: `resolve` devolve
                    // `None` e o span fica sem link.
                    if let Some(href) = &href {
                        for span in &mut inner {
                            span.href.get_or_insert_with(|| href.clone());
                        }
                    }
                    spans.extend(inner);
                }
                _ => {}
            }
        }

        spans
    }

    fn form(&mut self, element: ElementRef<'_>) -> FormModel {
        let mut fields = Vec::new();
        self.fields(element, &mut fields);

        FormModel {
            // Sem `action` o formulário volta para a própria página.
            action: self
                .resolve(element.attr("action"))
                .unwrap_or_else(|| self.current_url()),
            method: element
                .attr("method")
                .unwrap_or("get")
                .trim()
                .to_ascii_lowercase(),
            fields,
        }
    }

    /// Campos dos `<input>`/`<textarea>` descendentes.
    ///
    /// shortcut: `<select>` não é suportado — a engine não guarda a lista de
    /// opções, então o campo não é enviado.
    fn fields(&mut self, element: ElementRef<'_>, out: &mut Vec<FormField>) {
        for child in element.children() {
            let Some(child) = ElementRef::wrap(child) else {
                continue;
            };
            let name = child.value().name();

            match name {
                "input" => {
                    let kind = match child
                        .attr("type")
                        .unwrap_or("text")
                        .trim()
                        .to_ascii_lowercase()
                        .as_str()
                    {
                        "hidden" => FieldKind::Hidden,
                        "password" => FieldKind::Password,
                        "submit" | "button" | "reset" | "image" => FieldKind::Submit,
                        _ => FieldKind::Text,
                    };
                    let fallback = if kind == FieldKind::Submit {
                        "Enviar"
                    } else {
                        ""
                    };
                    let value = child.attr("value").unwrap_or(fallback).trim().to_string();
                    out.push(FormField {
                        name: child.attr("name").unwrap_or_default().to_string(),
                        kind,
                        value,
                    });
                }
                "textarea" => out.push(FormField {
                    name: child.attr("name").unwrap_or_default().to_string(),
                    kind: FieldKind::Text,
                    value: collapse(&child.text().collect::<String>()),
                }),
                _ if !SKIP_TAGS.contains(&name) => self.fields(child, out),
                _ => {}
            }
        }
    }

    /// Estilo do elemento: herança, padrões da tag, folha e `style=`.
    fn computed(&self, element: ElementRef<'_>, inherited: &ComputedStyle) -> ComputedStyle {
        let mut style = *inherited;
        style.apply(&tag_style(element.value().name()));

        let mut matched: Vec<&Rule> = self
            .rules
            .iter()
            .filter(|rule| rule.selector.matches(&element))
            .collect();
        // Ordenação estável: empates ficam na ordem do documento.
        matched.sort_by_key(|rule| rule.specificity);
        for rule in matched {
            style.apply(&rule.style);
        }

        if let Some(inline) = element.attr("style") {
            style.apply(&parse_declarations(inline));
        }

        style
    }

    /// Endereço navegável do atributo, ou `None` quando não é link.
    fn resolve(&self, href: Option<&str>) -> Option<String> {
        let href = href?.trim();
        if href.is_empty() || href.starts_with('#') || href.starts_with("javascript:") {
            return None;
        }
        join(&self.base, href)
    }

    fn current_url(&self) -> String {
        self.base
            .as_ref()
            .map(Url::to_string)
            .unwrap_or_else(|| "about:blank".to_string())
    }
}

/// Fecha o parágrafo em aberto antes de um bloco.
fn flush(spans: &mut Vec<Span>, blocks: &mut Vec<DomNode>) {
    if !spans.is_empty() {
        let text = std::mem::take(spans);
        blocks.push(DomNode::Paragraph(text));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(html: &str) -> ParsedPage {
        parse_page(html, "https://example.com/dir/page.html", "")
    }

    #[test]
    fn title_and_paragraph() {
        let parsed = page(
            "<html><head><title>Exemplo</title></head><body><p>Olá <b>mundo</b></p></body></html>",
        );
        assert_eq!(parsed.title, "Exemplo");

        let DomNode::Paragraph(spans) = &parsed.nodes[0] else {
            panic!("esperava parágrafo, veio {:?}", parsed.nodes[0]);
        };
        let text: String = spans.iter().map(|span| span.text.as_str()).collect();
        assert_eq!(text, "Olá mundo");
        assert!(spans[1].style.bold.unwrap_or(false));
    }

    #[test]
    fn skips_invisible_tags() {
        let parsed = page(
            "<body><p>antes</p><script>var x = 1;</script><style>p{color:red}</style><noscript>js</noscript></body>",
        );
        let text: String = parsed
            .nodes
            .iter()
            .filter_map(|node| match node {
                DomNode::Paragraph(spans) => Some(
                    spans
                        .iter()
                        .map(|span| span.text.clone())
                        .collect::<String>(),
                ),
                _ => None,
            })
            .collect();
        assert_eq!(text, "antes");
    }

    #[test]
    fn relative_links_resolve() {
        let parsed = page("<body><p><a href='/x'>ir</a></p></body>");
        let DomNode::Paragraph(spans) = &parsed.nodes[0] else {
            panic!("esperava parágrafo")
        };
        assert_eq!(spans[0].href.as_deref(), Some("https://example.com/x"));
    }

    #[test]
    fn display_none_is_not_rendered() {
        let parsed = page("<body><p style='display:none'>some</p><p>fica</p></body>");
        assert_eq!(parsed.nodes.len(), 1);
        let DomNode::Paragraph(spans) = &parsed.nodes[0] else {
            panic!("esperava parágrafo")
        };
        assert_eq!(spans[0].text, "fica");
    }

    #[test]
    fn heading_level_and_list() {
        let parsed = page("<body><h2>Título</h2><ul><li>um</li><li>dois</li></ul></body>");
        match &parsed.nodes[0] {
            DomNode::Heading { level, spans } => {
                assert_eq!(*level, 2);
                assert_eq!(spans[0].text, "Título");
            }
            other => panic!("esperava título, veio {other:?}"),
        }
        match &parsed.nodes[1] {
            DomNode::List { ordered, items } => {
                assert!(!*ordered);
                assert_eq!(items.len(), 2);
            }
            other => panic!("esperava lista, veio {other:?}"),
        }
    }

    #[test]
    fn form_collects_fields_and_ignores_select() {
        let parsed = page(
            "<body><form action='/search' method='get'>\
             <input name='q' value='rust'>\
             <input type='hidden' name='src' value='ferrite'>\
             <input type='submit' value='Buscar'>\
             <select name='lang'><option>pt</option></select>\
             </form></body>",
        );
        let DomNode::Form(form) = &parsed.nodes[0] else {
            panic!("esperava formulário")
        };
        assert_eq!(form.action, "https://example.com/search");
        assert_eq!(form.method, "get");

        let submit = FormSubmit::from(form);
        assert_eq!(
            submit.pairs(),
            &[
                ("q".to_string(), "rust".to_string()),
                ("src".to_string(), "ferrite".to_string()),
            ]
        );
    }

    #[test]
    fn code_block_keeps_text() {
        let parsed = page("<body><pre><code>fn main() {}</code></pre></body>");
        let DomNode::Code { text, .. } = &parsed.nodes[0] else {
            panic!("esperava código")
        };
        assert_eq!(text.trim(), "fn main() {}");
    }

    #[test]
    fn paragraph_breaks_on_blocks() {
        let parsed = page("<body><div>um<div>dois</div></div><p>três</p></body>");
        assert_eq!(parsed.nodes.len(), 3);
    }

    #[test]
    fn css_selectors_apply() {
        let css = "p { color: #111; } .destaque { font-weight: bold } #unico { color: red }";
        let parsed = parse_page(
            "<body><p class='destaque'>um</p><p id='unico'>dois</p></body>",
            "https://example.com/",
            css,
        );

        match &parsed.nodes[0] {
            DomNode::Paragraph(spans) => {
                assert!(spans[0].style.bold.unwrap_or(false));
                assert_eq!(
                    spans[0].style.color,
                    Some(egui::Color32::from_rgb(0x11, 0x11, 0x11))
                );
            }
            other => panic!("esperava parágrafo, veio {other:?}"),
        }
        match &parsed.nodes[1] {
            DomNode::Paragraph(spans) => {
                // `#unico` tem peso maior que `p`, mas `.destaque` vale para o outro.
                assert_eq!(
                    spans[0].style.color,
                    Some(egui::Color32::from_rgb(200, 40, 40))
                );
            }
            other => panic!("esperava parágrafo, veio {other:?}"),
        }
    }

    #[test]
    fn image_alt_and_src_resolve() {
        let parsed = page("<body><img src='logo.png' alt='Logo'></body>");
        let DomNode::Image { alt, href } = &parsed.nodes[0] else {
            panic!("esperava imagem")
        };
        assert_eq!(alt, "Logo");
        assert_eq!(href.as_deref(), Some("https://example.com/dir/logo.png"));
    }

    #[test]
    fn whitespace_collapses() {
        assert_eq!(collapse("  olá\n\tmundo  "), " olá mundo ");
        assert_eq!(collapse("   "), "");
    }
}
