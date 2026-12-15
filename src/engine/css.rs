//! CSS mínimo: estilo computado, análise de declarações e de folha de estilo.

use eframe::egui;

/// Estilo que um nó de texto ou bloco carrega.
///
/// `None` significa "não declarado": o valor herdado (ou o padrão do
/// renderizador) continua valendo.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ComputedStyle {
    pub color: Option<egui::Color32>,
    pub background: Option<egui::Color32>,
    pub font_size: Option<f32>,
    pub bold: Option<bool>,
    /// Monoespaçada: `<code>`, `<pre>` ou `font-family: monospace`.
    pub mono: bool,
    /// `display: none`: o nó não é renderizado.
    pub hidden: bool,
}

impl ComputedStyle {
    /// Sobrepõe `self` pelas declarações de `rule`; `None` não sobrescreve.
    pub fn apply(&mut self, rule: &Self) {
        self.color = rule.color.or(self.color);
        self.background = rule.background.or(self.background);
        self.font_size = rule.font_size.or(self.font_size);
        self.bold = rule.bold.or(self.bold);
        self.mono |= rule.mono;
        self.hidden |= rule.hidden;
    }
}

/// Regra com o seletor ainda em texto.
///
/// A compilação para `scraper::Selector` acontece em [`crate::engine::dom`], que
/// descarta os seletores que não compilam.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub selector: String,
    pub style: ComputedStyle,
    /// (ids, classes, tags): peso no desempate.
    pub specificity: (u16, u16, u16),
}

/// Folha de estilo já analisada.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stylesheet {
    pub rules: Vec<Rule>,
}

impl Stylesheet {
    /// Analisa um texto CSS. Regras sem efeito são descartadas.
    pub fn parse(css: &str) -> Self {
        let mut rules = Vec::new();

        for (selector, body) in rules_of(&strip_comments(css)) {
            // `@media` e amigos: o bloco inteiro morre com o seletor.
            if selector.starts_with('@') {
                continue;
            }
            let style = parse_declarations(body);
            if style == ComputedStyle::default() {
                continue;
            }
            for part in selector.split(',') {
                let part = part.trim();
                if part.is_empty() {
                    continue;
                }
                rules.push(Rule {
                    selector: part.to_string(),
                    specificity: specificity(part),
                    style,
                });
            }
        }

        Self { rules }
    }
}

/// Separa as regras em `(seletores, declarações)`.
///
/// Blocos aninhados (`@media`) são contados, para o `}` interno não fechar a
/// regra errada. O conteúdo do `@media` ainda é descartado.
fn rules_of(css: &str) -> Vec<(&str, &str)> {
    let mut rules = Vec::new();
    let mut rest = css;

    while let Some(open) = rest.find('{') {
        let selectors = rest[..open].trim();
        let body = &rest[open + 1..];
        let close = closing_brace(body);
        rules.push((selectors, &body[..close]));
        rest = &body[(close + 1).min(body.len())..];
    }

    rules
}

/// Índice do `}` que fecha o bloco que começa em `body`.
fn closing_brace(body: &str) -> usize {
    let mut depth = 0usize;

    for (position, c) in body.char_indices() {
        match c {
            '{' => depth += 1,
            '}' if depth == 0 => return position,
            '}' => depth -= 1,
            _ => {}
        }
    }

    body.len()
}

/// Remove `/* comentários */`, inclusive no meio de uma declaração.
fn strip_comments(css: &str) -> String {
    let mut clean = String::with_capacity(css.len());
    let mut rest = css;

    while let Some(start) = rest.find("/*") {
        clean.push_str(&rest[..start]);
        match rest[start..].find("*/") {
            Some(end) => rest = &rest[start + end + 2..],
            // Comentário não fechado: o resto do CSS vai com ele.
            None => return clean,
        }
    }
    clean.push_str(rest);
    clean
}

/// Analisa `color: #58a6ff; font-weight: bold`.
///
/// Propriedades desconhecidas são ignoradas.
pub fn parse_declarations(text: &str) -> ComputedStyle {
    let mut style = ComputedStyle::default();

    for declaration in text.split(';') {
        let Some((property, value)) = declaration.split_once(':') else {
            continue;
        };
        let property = property.trim().to_ascii_lowercase();
        let value = value.trim();

        match property.as_str() {
            "color" => style.color = parse_color(value),
            "background" | "background-color" => style.background = parse_color(value),
            "font-size" => style.font_size = parse_size(value),
            "font-weight" => style.bold = Some(parse_bold(value)),
            "font-family" if value.to_ascii_lowercase().contains("mono") => style.mono = true,
            "display" if value.eq_ignore_ascii_case("none") => style.hidden = true,
            _ => {}
        }
    }

    style
}

/// Cor em hexadecimal (`#rgb`, `#rrggbb`) ou nome conhecido.
///
/// shortcut: `rgb()`/`rgba()` e `#rrggbbaa` não são suportados.
pub fn parse_color(value: &str) -> Option<egui::Color32> {
    let value = value.trim();

    if let Some(hex) = value.strip_prefix('#') {
        let expanded = match hex.len() {
            3 => hex.chars().flat_map(|digit| [digit, digit]).collect(),
            6 => hex.to_string(),
            _ => return None,
        };
        let byte = |range| u8::from_str_radix(expanded.get(range)?, 16).ok();

        return Some(egui::Color32::from_rgb(
            byte(0..2)?,
            byte(2..4)?,
            byte(4..6)?,
        ));
    }

    named_color(&value.to_ascii_lowercase())
}

fn named_color(name: &str) -> Option<egui::Color32> {
    let color = match name {
        "black" => (0, 0, 0),
        "white" => (255, 255, 255),
        "red" => (200, 40, 40),
        "green" => (40, 150, 60),
        "blue" => (60, 100, 220),
        "gray" | "grey" => (128, 128, 128),
        "silver" => (192, 192, 192),
        "yellow" => (230, 200, 40),
        "orange" => (230, 140, 30),
        "purple" => (140, 60, 180),
        "teal" => (0, 128, 128),
        "navy" => (0, 0, 128),
        "maroon" => (128, 0, 0),
        "olive" => (128, 128, 0),
        "lime" => (0, 200, 0),
        "aqua" | "cyan" => (0, 200, 200),
        "fuchsia" | "magenta" => (200, 0, 200),
        _ => return None,
    };

    Some(egui::Color32::from_rgb(color.0, color.1, color.2))
}

/// Tamanho em pontos lógicos do egui.
///
/// shortcut: `rem`/`em` sempre contra os 16px padrão do navegador, sem herança
/// de tamanho relativo entre elementos.
pub fn parse_size(value: &str) -> Option<f32> {
    let value = value.trim();
    let unit = |suffix: &str| {
        value
            .strip_suffix(suffix)
            .and_then(|body| body.trim().parse::<f32>().ok())
    };

    if let Some(size) = unit("rem") {
        return Some(size * 16.0);
    }
    if let Some(size) = unit("em") {
        return Some(size * 16.0);
    }
    if let Some(size) = unit("px") {
        return Some(size);
    }
    if let Some(size) = unit("pt") {
        return Some(size * 4.0 / 3.0);
    }
    if let Some(size) = unit("%") {
        return Some(size * 0.16);
    }

    match value.to_ascii_lowercase().as_str() {
        "small" => Some(13.0),
        "medium" => Some(16.0),
        "large" => Some(19.0),
        "x-large" => Some(24.0),
        _ => None,
    }
}

fn parse_bold(value: &str) -> bool {
    match value.trim().to_ascii_lowercase().as_str() {
        "bold" | "bolder" => true,
        weight => weight.parse::<f32>().is_ok_and(|weight| weight >= 600.0),
    }
}

/// Peso do seletor no desempate.
///
/// shortcut: só seletores simples (tag, `.classe`, `#id`). Com combinadores
/// (`div p`, `a > b`) ou pseudo-classes o peso da tag fica 0 — o suficiente
/// para o caso que importa: `#id` > `.classe` > `tag`.
fn specificity(selector: &str) -> (u16, u16, u16) {
    (
        selector.matches('#').count() as u16,
        selector.matches('.').count() as u16,
        u16::from(single_tag(selector)),
    )
}

/// `true` quando o seletor é um único componente com nome de tag.
fn single_tag(selector: &str) -> bool {
    let mut rest = selector.trim().to_string();

    // Remove os identificadores de classe, id e pseudo-classe: o que sobra é a
    // tag quando o seletor é um componente único.
    while let Some(position) = rest.find(['#', '.', ':']) {
        let after = rest[position + 1..].trim_start().to_string();
        let end = after.find(|c: char| !is_ident(c)).unwrap_or(after.len());
        rest = format!("{}{}", &rest[..position], &after[end..]);
    }

    !rest.is_empty() && rest.chars().all(is_ident)
}

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blue() -> egui::Color32 {
        egui::Color32::from_rgb(0x58, 0xa6, 0xff)
    }

    #[test]
    fn hex_colors_parse() {
        assert_eq!(
            parse_color("#fff"),
            Some(egui::Color32::from_rgb(255, 255, 255))
        );
        assert_eq!(parse_color("#58a6ff"), Some(blue()));
        assert_eq!(
            parse_color("#000000"),
            Some(egui::Color32::from_rgb(0, 0, 0))
        );
    }

    #[test]
    fn invalid_and_named_colors() {
        assert_eq!(parse_color("#12345"), None);
        assert_eq!(parse_color("rgb(1,2,3)"), None);
        assert_eq!(
            parse_color("red"),
            Some(egui::Color32::from_rgb(200, 40, 40))
        );
        assert_eq!(parse_color("nonexistent"), None);
    }

    #[test]
    fn declarations_parse_known_properties() {
        let style = parse_declarations("color: #58a6ff; font-size: 14px; font-weight: bold");
        assert_eq!(style.color, Some(blue()));
        assert_eq!(style.font_size, Some(14.0));
        assert_eq!(style.bold, Some(true));
    }

    #[test]
    fn display_none_hides_and_unknown_properties_are_ignored() {
        let style = parse_declarations("display: none; cursor: pointer; margin: 10px");
        assert!(style.hidden);
        assert_eq!(style.color, None);
        assert_eq!(style.font_size, None);
    }

    #[test]
    fn font_family_monospace_marks_mono() {
        assert!(parse_declarations("font-family: monospace").mono);
        assert!(!parse_declarations("font-family: serif").mono);
    }

    #[test]
    fn sizes_convert_units() {
        assert_eq!(parse_size("12pt"), Some(16.0));
        assert_eq!(parse_size("1.5rem"), Some(24.0));
        assert_eq!(parse_size("200%"), Some(32.0));
        assert_eq!(parse_size("large"), Some(19.0));
        assert_eq!(parse_size("wide"), None);
    }

    #[test]
    fn weight_above_600_is_bold() {
        assert!(parse_declarations("font-weight: 700").bold.unwrap());
        assert!(!parse_declarations("font-weight: normal").bold.unwrap());
        assert!(!parse_declarations("font-weight: 400").bold.unwrap());
    }

    #[test]
    fn stylesheet_splits_rules_and_ignores_at_blocks() {
        let sheet = Stylesheet::parse(
            "body { color: #111; }\n\
             @media screen { p { color: red; } }\n\
             h1, .title { font-size: 20px }\n\
             div { color: transparent }",
        );

        let selectors: Vec<&str> = sheet
            .rules
            .iter()
            .map(|rule| rule.selector.as_str())
            .collect();
        assert_eq!(selectors, vec!["body", "h1", ".title"]);
        assert_eq!(sheet.rules[2].specificity, (0, 1, 0));
        assert_eq!(sheet.rules[1].specificity, (0, 0, 1));
        assert_eq!(sheet.rules[1].style.font_size, Some(20.0));
    }

    #[test]
    fn specificity_prefers_id_over_class_over_tag() {
        assert!(specificity("#a") > specificity(".a"));
        assert!(specificity(".a") > specificity("a"));
        assert!(specificity("div.a") > specificity(".a") || specificity("div.a") == (0, 1, 1));
    }

    #[test]
    fn comments_are_stripped() {
        let sheet = Stylesheet::parse("/* cabeça */ p { color: #111 /* no meio */ }");
        assert_eq!(sheet.rules.len(), 1);
        assert_eq!(
            sheet.rules[0].style.color,
            Some(egui::Color32::from_rgb(0x11, 0x11, 0x11))
        );
    }

    #[test]
    fn empty_rules_are_dropped() {
        assert!(Stylesheet::parse("p { color: transparent } q {}")
            .rules
            .is_empty());
    }
}
