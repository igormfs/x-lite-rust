<div align="center">

<br />

# `X - L I T E` // 記録

**軽量デスクトップクライアント — cliente leve para o X (`x.com`) em Rust + Tauri v2**

<br />

[![CI](https://img.shields.io/github/actions/workflow/status/igormfs/x-lite-rust/ci.yml?branch=main&style=flat-square&label=ci&color=141418&labelColor=0b0b0e)](https://github.com/igormfs/x-lite-rust/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/igormfs/x-lite-rust?style=flat-square&label=release&color=141418&labelColor=0b0b0e)](https://github.com/igormfs/x-lite-rust/releases)
[![Rust](https://img.shields.io/badge/rust-2021%20edition-141418?style=flat-square&labelColor=0b0b0e)](https://www.rust-lang.org/)
[![Tauri](https://img.shields.io/badge/tauri-v2-141418?style=flat-square&labelColor=0b0b0e)](https://tauri.app/)
[![Platform](https://img.shields.io/badge/windows-10%20%2F%2011-141418?style=flat-square&labelColor=0b0b0e)](#02--download--instalação)
[![License](https://img.shields.io/badge/license-MIT-141418?style=flat-square&labelColor=0b0b0e)](LICENSE)

<br />

[Arquitetura](#01--o-que-é-e-como-funciona) &nbsp;·&nbsp; [Download](#02--download--instalação) &nbsp;·&nbsp; [Memória & WebView2](#03--gerenciamento-de-memória-windows) &nbsp;·&nbsp; [Segurança](#04--segurança--privacidade) &nbsp;·&nbsp; [Build](#05--compilar-do-código-fonte)

<br />

</div>

---

<p align="center">
  <strong>Transparência primeiro:</strong> o X-Lite <strong>não</strong> é uma reimplementação nativa da API do X.<br />
  É um <em>wrapper</em> mínimo em <strong>WebView2</strong> carregando diretamente <code>https://x.com</code>, com bandeja do sistema e suspensão ativa de memória no Windows.
</p>

<br />

### `01 // O QUE É E COMO FUNCIONA`

O código completo está concentrado em [`src/main.rs`](src/main.rs) (~397 linhas). Não há backend próprio, servidor intermediário, banco local ou telemetria.

```text
  Iniciar x-lite.exe ──▶ WebView2 (https://x.com) ──▶ INIT_SCRIPT (content-visibility + pausa de mídia)
                                │
             ┌──────────────────┴──────────────────┐
             ▼                                     ▼
     Fechar janela / Clique na bandeja      Minimizar janela
             │                                     │
             ▼                                     ▼
     Pausa vídeo/áudio + Hide               MemoryUsage LOW + EcoQoS
     TrySuspend + EcoQoS + Trim (600ms)     Trim Working Set
```

| Módulo | Comportamento real |
| :--- | :--- |
| **Janela principal** | `1150×820` (mín. `420×500`), redimensionável, apontando para `https://x.com` via `WebviewUrl::External`. |
| **Fallback local** | [`dist/index.html`](dist/index.html) contém apenas a tela mínima `Loading X...` exigida por `frontendDist` no Tauri v2. |
| **Bandeja (*System Tray*)** | Fechar a janela **oculta** o app em vez de encerrar. Clique esquerdo alterna exibir/ocultar. |
| **Menu da bandeja** | **Abrir X** (restaura e foca) · **Limpar RAM** (pausa mídia, limpa cache e reduz *working set*) · **Sair** (`app.exit(0)`). |
| **Script injetado (`INIT_SCRIPT`)** | Aplica `content-visibility: auto; contain-intrinsic-size: auto 320px;` em `article[data-testid="tweet"]` e pausa `<video>`/`<audio>` no evento `visibilitychange` quando oculto. |

<br />

### `02 // DOWNLOAD & INSTALAÇÃO`

O executável compilado **não** fica versionado no histórico do Git. Baixe sempre pela aba **[Releases](https://github.com/igormfs/x-lite-rust/releases)** — os binários são compilados automaticamente em runner Windows pelo [`.github/workflows/release.yml`](.github/workflows/release.yml).

| Arquivo | Descrição |
| :--- | :--- |
| **`x-lite.exe`** | Executável portátil (`opt-level="s"`, LTO, `strip`), sem instalador. |
| **`SHA256SUMS.txt`** | Hash SHA-256 gerado no build para validar a integridade antes de executar. |

<details>
<summary><strong>Verificar integridade SHA-256 (PowerShell)</strong></summary>

<br />

```powershell
Get-FileHash .\x-lite.exe -Algorithm SHA256
Get-Content .\SHA256SUMS.txt
```

Compare o hash exibido — ambos devem ser idênticos.

</details>

> **Requisito em tempo de execução:** *Microsoft Edge WebView2 Runtime* (já incluso na maioria das instalações do Windows 10/11).

<br />

### `03 // GERENCIAMENTO DE MEMÓRIA (WINDOWS)`

No módulo `win_mem` em [`src/main.rs`](src/main.rs), o app captura o PID raiz do navegador WebView2 (`CoreWebView2::BrowserProcessId`) e percorre toda a árvore de processos filha via `CreateToolhelp32Snapshot`:

- **Suspensão:** `controller.SetIsVisible(false)` + `ICoreWebView2_3::TrySuspend` (revertidos com `SetIsVisible(true)` e `Resume` ao restaurar).
- **Alvo de memória baixo:** `ICoreWebView2_19::SetMemoryUsageTargetLevel(LOW)` quando minimizado/oculto e `NORMAL` ao focar/exibir.
- **EcoQoS / Power Throttling:** `SetProcessInformation(..., ProcessPowerThrottling, ...)` com `PROCESS_POWER_THROTTLING_EXECUTION_SPEED` em toda a árvore enquanto inativo.
- **Working Set Trim:** `SetProcessWorkingSetSizeEx(..., usize::MAX, usize::MAX, ...)` no processo principal e nos filhos do WebView2 (com atraso de `600 ms` ao ocultar na bandeja, ao minimizar e via **Limpar RAM**).
- **Limpeza de cache manual:** **Limpar RAM** chama `ICoreWebView2Profile2::ClearBrowsingData` removendo **apenas** `DISK_CACHE` e `CACHE_STORAGE` — cookies e sessão de login são preservados.

#### Argumentos aplicados ao WebView2 (`WEBVIEW2_ARGS`)

```text
--disable-features=msWebOOUI,msPdfOOUI,BackForwardCache,Translate,InterestFeedContentSuggestions
--disable-background-networking
--disable-component-update
--disable-sync
--media-cache-size=33554432    # 32 MiB
--disk-cache-size=67108864     # 64 MiB
```

> Em sistemas não-Windows (`#[cfg(not(target_os = "windows"))]`), `win_mem` é compilado como *stubs* vazios sem efeito.

<br />

### `04 // SEGURANÇA & PRIVACIDADE`

- **SmartScreen ativo:** a flag `msSmartScreenProtection` **não** é desativada (corrigido para manter a proteção nativa do WebView2 ligada).
- **Isolamento do Tauri:** `withGlobalTauri: false` em [`tauri.conf.json`](tauri.conf.json), sem comandos Tauri expostos ao site remoto.
- **Zero coleta:** sem analytics, sem telemetria, sem proxy/backend próprio e sem credenciais embutidas.
- **Proveniência pública:** releases oficiais são compiladas diretamente via GitHub Actions com `cargo build --release --locked` e acompanhadas de `SHA256SUMS.txt`.

<br />

### `05 // COMPILAR DO CÓDIGO-FONTE`

**Pré-requisitos (Windows):** Rust (`stable`) + Cargo, Visual Studio Build Tools (C++/MSVC), Windows SDK e Microsoft Edge WebView2 Runtime.

```powershell
git clone https://github.com/igormfs/x-lite-rust.git
cd x-lite-rust

cargo build --release --locked
```

O binário final será gerado em `target\release\x-lite.exe`.

<details>
<summary><strong>Estrutura do repositório</strong></summary>

<br />

```text
x-lite-rust/
├── .github/
│   └── workflows/
│       ├── ci.yml          # cargo check --locked em push/PR (windows-latest)
│       └── release.yml     # build release + SHA256SUMS.txt + GitHub Release em tags v*
├── dist/
│   └── index.html          # Fallback mínimo de carregamento
├── icons/
│   └── icon.ico            # Ícone da janela e da bandeja
├── src/
│   └── main.rs             # Janela, bandeja, JS injetado e win_mem (WebView2/Win32)
├── build.rs                # Chama tauri_build::build()
├── Cargo.toml              # Metadados, dependências e perfil release (LTO + opt-level="s" + strip)
├── Cargo.lock              # Versões travadas para build reproduzível
├── tauri.conf.json         # Configuração Tauri v2 (withGlobalTauri: false, bundle.active: false)
├── LICENSE                 # MIT
└── README.md
```

</details>

<br />

### `06 // LIMITAÇÕES CONHECIDAS`

- **Foco em Windows:** as APIs de suspensão, EcoQoS, trim e flags do WebView2 se aplicam apenas ao Windows.
- **Acoplamento ao DOM do X:** mudanças no seletor `article[data-testid="tweet"]` podem afetar a otimização `content-visibility: auto`.
- **Sem *single-instance*:** abrir o executável mais de uma vez inicia instâncias separadas.
- **Projeto não oficial:** sem vínculo ou endosso da X Corp.

---

<div align="center">
  <sub>Licensed under <a href="LICENSE">MIT</a> • <a href="https://slicesec.me">slicesec.me</a> • 知性第一</sub>
</div>
