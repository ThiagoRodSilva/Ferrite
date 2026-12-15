# Ferrite

Navegador desktop leve em Rust. Usa a WebView nativa do sistema e uma barra superior nativa em egui.

Alvo suportado: Windows 10/11 (x64 e ARM64) com WebView2. Linux e macOS podem compilar, mas não são alvos testados.

## Dois modos por aba

- **Lite** (padrão das abas novas): engine de renderização em Rust puro. Baixa o HTML, interpreta o CSS e desenha no egui, sem instanciar a WebView2. É o modo ultraleve: cada aba usa só a memória do processo.
- **WebView2**: a WebView nativa, para páginas que precisam de JS, login, vídeo etc.

O botão ao lado de "Home" mostra o modo da aba ativa (`Lite` ou `WebView2`) e troca entre eles. Saindo do Lite a WebView2 é criada e a página recarregada; voltando ao Lite, a engine busca a página de novo. Voltar, Avançar, Recarregar e os atalhos funcionam nos dois modos — no Lite, voltar e avançar refazem o fetch da entrada do histórico.

## Stack

- `wry` para a WebView nativa
- `eframe`/`egui` para a barra superior, tema escuro e entrada
- `ureq` e `scraper` para a engine Rust pura em `src/engine/`
- `WebContext` persistente em `dirs::data_local_dir()/Ferrite/webview2`

`tao` não é usado: `egui-winit` só aceita janela e eventos do `winit`. O `eframe` entrega `winit` + `egui-winit` + `egui_glow`/`glutin`, mantendo a barra nativa leve e a WebView como janela filha.

## Requisitos

- Rust 1.92 ou mais novo
- Windows 11 (x64 ou ARM64): a WebView2 Runtime já vem com o sistema
- Windows 10 em ARM64: instale a WebView2 Evergreen Runtime ARM64 da Microsoft. Sem ela o Ferrite continua usável: as abas nascem no modo Lite e a WebView2 só é criada quando você pedir

## Build

```sh
cargo build --release
```

Windows:

```powershell
cargo build --release --target x86_64-pc-windows-msvc
cargo build --release --target aarch64-pc-windows-msvc
```

O perfil de release usa `opt-level = "z"`, LTO, `codegen-units = 1`, `strip` e `panic = "abort"`.

## Uso

Digite uma URL ou um termo de busca na barra de endereço.

- URL com esquema conhecido (`http`, `https`, `file`, `about`, `data`) abre direto
- Domínio, IP ou `localhost` com porta recebe `https://`
- Qualquer outro texto vira busca. `FERRITE_SEARCH_URL` sobrescreve o endereço de busca; o padrão é o HTML sem JS do `lite.duckduckgo.com`

## Atalhos

- `Ctrl+T`: nova aba
- `Ctrl+W`: fecha a aba ativa
- `Ctrl+L`: foca a barra de endereço
- `Ctrl+R` ou `F5`: recarrega
- `Ctrl+Tab`: próxima aba
- `Ctrl+Shift+Tab`: aba anterior

Funcionam com foco na barra egui e também com foco na página, via script injetado e IPC da WebView.

## Estrutura

```text
src/main.rs            aplicação eframe, layout, bounds e redimensionamento
src/browser.rs         abas, WebContext, eventos, histórico e foco
src/ui.rs              barra de abas, botões, endereço e tema
src/navigation.rs      normalização de URL e busca
src/shortcuts.rs       atalhos nativos e ponte IPC
src/engine/mod.rs      carregamento em thread e CSS da página
src/engine/net.rs      cliente HTTP (GET e formulário)
src/engine/css.rs      estilo computado, declarações e folha de estilo
src/engine/dom.rs      HTML interpretado em nós de renderização
src/engine/renderer.rs desenho dos nós no egui
```

## Dados do usuário

Cookies, cache e sessão ficam no `WebContext`:

- Windows: `%LOCALAPPDATA%\Ferrite\webview2`
- Linux: `~/.local/share/Ferrite/webview2`
- macOS: `~/Library/Application Support/Ferrite/webview2`

## Diagnóstico

O build de release não abre console, então o Ferrite grava um log em:

- `%LOCALAPPDATA%\Ferrite\ferrite.log`

Lá ficam a abertura de cada aba (com o modo, `Lite` ou `WebView2`), os bounds enviados à WebView, o estado das abas a cada ~5 segundos e o erro exato da wry quando a WebView não é criada. Em falha, a interface também mostra a mensagem na área da página.

## CI/CD

`.github/workflows/release-windows.yml`:

- roda em tag `v*` e por `workflow_dispatch`
- gera x86_64 e ARM64 em `windows-latest`
- ARM64 usa cross-compile MSVC (`amd64_arm64`)
- testa no x64, empacota os `.exe` em zip e publica o release na tag

Artefatos:

- `ferrite-windows-x86_64.zip`
- `ferrite-windows-arm64.zip`

## Limitações

Sem downloads gerenciados, senhas, extensões, modo privado, múltiplas janelas, bloqueador de anúncios ou restauração de abas. A sessão da WebView persiste; a lista de abas não.

No modo Lite a engine é propositalmente mínima: sem JavaScript, sem cookies ou sessão, sem `select`, checkbox ou upload, sem tabelas, imagens ou iframes de verdade (viram marcador de texto), sem media queries e com cascata limitada a seletor simples (tag, classe, id). Os pedidos saem sem `Accept-Encoding`, então as respostas vêm sem compressão. Para qualquer coisa além disso, troque a aba para WebView2 — é para isso que o botão existe.
