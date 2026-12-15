# Ferrite — instruções para agentes

Binário Rust único (`ferrite`), sem workspace, sem lib. Barra superior em egui
(`eframe`/`egui_glow`) + WebView nativa (`wry`) como janela filha. Alvo real:
Windows 10/11 com WebView2. Linux/macOS compilam mas não são alvos testados.
Rust 1.92+ (`rust-version` no `Cargo.toml`).

Cada aba tem dois modos: **Lite** (padrão) renderiza o HTML com a engine Rust
pura em `src/engine/`, sem criar WebView2; **WebView2** é a janela filha nativa.
O botão de modo fica na barra, ao lado de Home.

## Comandos

- Verificação completa espelhando a CI: `cargo fmt` (ou `--check`) + `cargo test --locked`.
- Um teste só: `cargo test webview_bounds_skips_toolbar_and_scales`. Sem testes de
  integração, fixtures, serviços externos ou setup de banco.
- Em Linux, `wry` linka a WebView do sistema também nos unit tests: instale
  `libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev` antes de compilar (igual ao passo
  da CI). Sem isso o build falha em link, não em código.
- Clippy deve ficar limpo: `cargo clippy --all-targets`.

## Armadilhas que já custaram debugging

- **Dupla escala HiDPI em `bounds`**: `webview_bounds` (`src/main.rs`) recebe
  `ctx.content_rect()` e `toolbar_bottom` em **pontos lógicos** do egui. A wry
  reaplica a escala do DPI do HWND em valores `Logical` (`set_bounds` ->
  `to_physical(scale_factor)` no `webview2/mod.rs`). Passe `PhysicalPosition`/
  `PhysicalSize` com os valores multiplicados por `ctx.pixels_per_point()` — nunca
  logical já escalado. No crate `dpi`, `Physical` é inteiro (`i32` posição, `u32`
  tamanho): arredonde antes de converter.
- **Não cachear `bounds`**: `Browser::apply_bounds` reenvia os bounds em todo
  frame de propósito — no Windows a wry reposiciona o HWND filho no `WM_SIZE` do
  pai; com cache a WebUI some que cobre a barra. O log `bounds agora` só aparece
  quando o retângulo muda.
- O smoke test do release falha se a WebView cobrir a barra (offset < 40 px) ou
  for maior que a janela: regressão de bounds quebra o workflow inteiro.
- **Teste headless de egui**: monte `egui::RawInput` com `screen_rect` +
  `viewports[ROOT].native_pixels_per_point`, depois `ctx.run_pass(input, |ctx| …)`.
  É o `native_pixels_per_point` que define `pixels_per_point()` dentro do teste.
- Release usa `panic = "abort"` e `windows_subsystem = "windows"`: sem console, o
  diagnóstico é o `log_line` em `dirs::data_local_dir()/Ferrite/ferrite.log`. Testes
  rodam em perfil dev (unwind), onde asserts normais funcionam.
- **Fetch da engine é em thread**: `ureq` é síncrono. `engine::spawn_load`
  dispara `std::thread` + `mpsc::sync_channel(1)` e `Browser::poll_loads` recebe
  com `try_recv` por frame. Fazer o fetch na UI congela o app por até 18s
  (6s de conexão + 12s de leitura) em rede ruim.
- **Aba no modo Lite não tem WebView**: `Tab.webview` é `Option<WebView>`. Toda
  operação sobre a janela filha (`bounds`, foco, `load_url`, `reload`, histórico
  nativo) tem de tolerar `None` — `apply_bounds`, `focus_*`, `back` e `forward`
  já ignoram, mas código novo precisa fazer o mesmo. O histórico do Lite é da
  própria aba (`Tab::history`): voltar/avançar refazem o fetch.
- **Id de campo de formulário precisa ser estável**: `renderer::render_form` usa
  `Id::unique((...))` com (índice do formulário, posição, nome). Um id que não
  inclua os três — ou que mude de frame para frame — perde o texto digitado.

## Convenções

- Código, comentários, docs e mensagens de commit em português.
- Commits conventional (`fix:`, `refactor(ci):`).
- rustfmt default, sem `.rustfmt.toml`; CI falha em `cargo fmt --check`.

## CI (fonte da verdade quando divergir do README)

- `ci.yml`: em push e PR, ubuntu-latest, `cargo fmt --check` e `cargo test --locked`.
- `release-windows.yml`: roda só em push na branch `Master`. Build x86_64 + aarch64
  (cross `amd64_arm64`); `cargo test --locked` só no x64; smoke test starta o app e
  procura a janela `WRY_WEBVIEW`; o job `release` (`needs: build`, condição
  `github.ref == 'refs/heads/Master'`) publica os zips na tag móvel `latest` com
  `softprops/action-gh-release`. Tags e branches `master`/`main` não disparam nada.
  O README ainda fala em tag `v*` e `workflow_dispatch` — o workflow é o que vale.
- A branch principal é `Master` (os gatilhos são case-sensitive).

## Layout

- `src/main.rs` — app eframe, layout, cálculo de bounds da WebView
- `src/browser.rs` — abas, `WebContext` persistente, eventos, histórico e foco
- `src/ui.rs` — barra de abas/botões/endereço e tema
- `src/navigation.rs` — normalização de URL e busca
- `src/shortcuts.rs` — atalhos nativos e ponte IPC
- `src/engine/mod.rs` — carregamento em thread, CSS inline + linkado
- `src/engine/net.rs` — cliente HTTP (GET e formulário GET/POST)
- `src/engine/css.rs` — estilo computado, declarações e folha de estilo
- `src/engine/dom.rs` — HTML interpretado em nós de renderização
- `src/engine/renderer.rs` — desenho dos nós no egui

Repositório indexado pelo CodeGraph (`.codegraph/`, gitignorado): prefira
`codegraph explore` antes de grep/leitura para localizar ou entender código.