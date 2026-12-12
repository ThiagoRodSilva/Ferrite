# Ferrite

Navegador desktop leve em Rust. Usa a WebView nativa do sistema e uma barra superior nativa em egui.

Alvo suportado: Windows 10/11 (x64 e ARM64) com WebView2. Linux e macOS podem compilar, mas não são alvos testados.

## Stack

- `wry` para a WebView nativa
- `eframe`/`egui` para a barra superior, tema escuro e entrada
- `WebContext` persistente em `dirs::data_local_dir()/Ferrite/webview2`

`tao` não é usado: `egui-winit` só aceita janela e eventos do `winit`. O `eframe` entrega `winit` + `egui-winit` + `egui_glow`/`glutin`, mantendo a barra nativa leve e a WebView como janela filha.

## Requisitos

- Rust 1.92 ou mais novo
- Windows 10/11 com WebView2 Runtime. Windows 11 já inclui. No Windows 10 instale o Evergreen Runtime da Microsoft.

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
- Qualquer outro texto vira busca no DuckDuckGo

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
src/main.rs        aplicação eframe, layout, bounds e redimensionamento
src/browser.rs     abas, WebContext, eventos e foco
src/ui.rs          barra de abas, botões, endereço e tema
src/navigation.rs  normalização de URL e busca
src/shortcuts.rs   atalhos nativos e ponte IPC
```

## Dados do usuário

Cookies, cache e sessão ficam no `WebContext`:

- Windows: `%LOCALAPPDATA%\Ferrite\webview2`
- Linux: `~/.local/share/Ferrite/webview2`
- macOS: `~/Library/Application Support/Ferrite/webview2`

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
