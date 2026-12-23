<div align="center">

<br />

# `X - L I T E` // 記録

*軽量クライアント — desktop wrapper leve para o X (`x.com`) em Rust + Tauri v2*

<br />

[![CI](https://img.shields.io/github/actions/workflow/status/igormfs/x-lite-rust/ci.yml?branch=main&style=flat-square&label=ci&color=141418&labelColor=0b0b0e)](https://github.com/igormfs/x-lite-rust/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/igormfs/x-lite-rust?style=flat-square&label=release&color=141418&labelColor=0b0b0e)](https://github.com/igormfs/x-lite-rust/releases)
[![Rust](https://img.shields.io/badge/rust-2021-141418?style=flat-square&labelColor=0b0b0e)](https://www.rust-lang.org/)
[![Tauri](https://img.shields.io/badge/tauri-v2-141418?style=flat-square&labelColor=0b0b0e)](https://tauri.app/)
[![Platform](https://img.shields.io/badge/windows-10%20%2F%2011-141418?style=flat-square&labelColor=0b0b0e)](#01--download)
[![License](https://img.shields.io/badge/license-MIT-141418?style=flat-square&labelColor=0b0b0e)](LICENSE)

<br />

[Download](#01--download) &nbsp;·&nbsp; [Como funciona](#02--como-funciona) &nbsp;·&nbsp; [Memória](#03--gerenciamento-de-memória) &nbsp;·&nbsp; [Segurança](#04--segurança) &nbsp;·&nbsp; [Build](#05--compilar)

<br />

</div>

---

<p align="center">
  Um cliente desktop minimalista para rodar <code>https://x.com</code> fora do navegador.<br />
  Sem backend próprio, sem telemetria — só <strong>Rust</strong>, <strong>Tauri v2</strong> e <strong>WebView2</strong> com suspensão ativa de memória no Windows.
</p>

<br />

### `01 // DOWNLOAD`

Baixe a versão mais recente em **[Releases](https://github.com/igormfs/x-lite-rust/releases)**:

| Arquivo | Uso |
| :--- | :--- |
| **`x-lite.exe`** | Executável portátil (~3,15 MiB), sem instalador. |
| **`SHA256SUMS.txt`** | Hash SHA-256 gerado no build do GitHub Actions. |

> **Requisito:** *Microsoft Edge WebView2 Runtime* (já presente na maioria das instalações do Windows 10/11).

<details>
<summary><strong>Conferir hash SHA-256 (PowerShell)</strong></summary>

<br />

```powershell
Get-FileHash .\x-lite.exe -Algorithm SHA256
Get-Content .\SHA256SUMS.txt
```

</details>

<br />

### `02 // COMO FUNCIONA`

O X-Lite carrega a versão web oficial (`https://x.com`) dentro de uma janela **WebView2** e gerencia ciclo de vida e consumo de memória enquanto fica em segundo plano.

```text
  x-lite.exe ──▶ WebView2 (https://x.com) ──▶ content-visibility + pausa de mídia
                        │
        ┌───────────────┴───────────────┐
        ▼                               ▼
  Fechar / Bandeja                  Minimizar
        │                               │
        ▼                               ▼
  Pausa vídeo/áudio + Hide          MemoryUsage LOW + EcoQoS
  TrySuspend + EcoQoS + Trim        Trim Working Set
```

| Recurso | Detalhe |
| :--- | :--- |
| **Janela** | `1150×820` (mín. `420×500`), redimensionável. |
| **Bandeja do sistema** | Fechar a janela minimiza para a bandeja em vez de encerrar. Clique esquerdo alterna exibir/ocultar. |
| **Menu rápido** | **Abrir X** · **Limpar RAM** (limpa cache temporário e mantém login) · **Sair**. |
| **Timeline mais leve** | Injeta `content-visibility: auto` em `article[data-testid="tweet"]` e pausa `<video>`/`<audio>` quando a janela fica oculta. |

<br />

### `03 // GERENCIAMENTO DE MEMÓRIA`

No Windows (`mod win_mem` em [`src/main.rs`](src/main.rs)), o app identifica a árvore de processos do WebView2 a partir do PID raiz (`CoreWebView2::BrowserProcessId`) e aplica:

- **Suspensão nativa:** `SetIsVisible(false)` + `ICoreWebView2_3::TrySuspend` ao ocultar (e `Resume` ao reabrir).
- **Meta de memória baixa:** `ICoreWebView2_19::SetMemoryUsageTargetLevel(LOW)` quando inativo.
- **EcoQoS:** `ProcessPowerThrottling` (`EXECUTION_SPEED`) na árvore do WebView2 em segundo plano.
- **Working Set Trim:** `SetProcessWorkingSetSizeEx` após `600 ms` na bandeja, ao minimizar ou em **Limpar RAM**.
- **Limpeza seletiva de cache:** remove apenas `DISK_CACHE` e `CACHE_STORAGE` via `ICoreWebView2Profile2::ClearBrowsingData` — cookies e sessão permanecem intactos.

```text
--disable-features=msWebOOUI,msPdfOOUI,BackForwardCache,Translate,InterestFeedContentSuggestions
--disable-background-networking
--disable-component-update
--disable-sync
--media-cache-size=33554432    # 32 MiB
--disk-cache-size=67108864     # 64 MiB
```

<br />

### `04 // SEGURANÇA`

- **Sem servidor próprio:** conexão direta com `https://x.com`. Zero telemetria, analytics ou credenciais embutidas.
- **SmartScreen ativo:** a proteção nativa do WebView2 permanece ligada.
- **Isolamento Tauri:** `withGlobalTauri: false` em [`tauri.conf.json`](tauri.conf.json), sem comandos IPC expostos ao site.
- **Build auditável:** releases são geradas pelo [`.github/workflows/release.yml`](.github/workflows/release.yml) em `windows-latest` com `cargo build --release --locked` e actions pinadas por commit SHA.
- **Binário não assinado:** sem certificado Authenticode, o Windows pode exibir aviso de editor desconhecido na primeira execução — confira o `SHA256SUMS.txt` ou compile localmente.

<br />

### `05 // COMPILAR`

**Requisitos (Windows):** Rust (`stable`), Visual Studio Build Tools (C++/MSVC), Windows SDK e WebView2 Runtime.

```powershell
git clone https://github.com/igormfs/x-lite-rust.git
cd x-lite-rust
cargo build --release --locked
```

O executável sai em `target\release\x-lite.exe`.

<details>
<summary><strong>Estrutura do projeto</strong></summary>

<br />

```text
x-lite-rust/
├── .github/workflows/
│   ├── ci.yml            # cargo check --locked em push/PR
│   └── release.yml       # build release + SHA256SUMS.txt em tags v*
├── dist/index.html       # fallback mínimo de carregamento (frontendDist)
├── icons/icon.ico        # ícone da janela e da bandeja
├── src/main.rs           # janela, bandeja, script injetado e win_mem
├── build.rs
├── Cargo.toml
├── Cargo.lock
├── tauri.conf.json
├── LICENSE
└── README.md
```

</details>

<br />

### `06 // LIMITAÇÕES`

- **Windows apenas para otimizações:** fora do Windows, `win_mem` compila sem efeito.
- **Seletor do DOM:** `content-visibility: auto` depende de `article[data-testid="tweet"]` na interface web do X.
- **Múltiplas instâncias:** não há trava de *single-instance*.
- **Subcomponentes WebView2:** `--disable-component-update` evita atualizações em segundo plano de subcomponentes do WebView2 (o runtime principal continua sendo atualizado pelo Windows/Edge).
- **Não oficial:** sem vínculo com a X Corp.

---

<div align="center">
  <sub>MIT License · <a href="https://slicesec.me">slicesec.me</a> · 知性第一</sub>
</div>
