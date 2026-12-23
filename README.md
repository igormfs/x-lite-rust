# X-Lite RUST

Cliente desktop não oficial e minimalista para o **X (https://x.com)**, escrito em **Rust** com **Tauri v2**, com foco em baixo consumo de memória e execução em segundo plano na bandeja do sistema (*system tray*) no Windows.

> **Transparência:** o X-Lite **não** é uma reimplementação nativa da API/interface do X. Ele é um *wrapper* leve em **WebView2** (no Windows) que carrega diretamente `https://x.com`, adicionando gerenciamento ativo de memória, suspensão de processos e integração com a bandeja do sistema.

---

## Como funciona

O projeto inteiro está concentrado em [`src/main.rs`](src/main.rs) (cerca de 400 linhas) e combina Tauri v2 com chamadas diretas às APIs nativas do Windows e do WebView2.

### 1. Janela e carregamento
- Cria uma janela `1150×820` (mínimo `420×500`), redimensionável, apontando para `https://x.com` via `WebviewUrl::External`.
- `withGlobalTauri` está configurado como `false` em [`tauri.conf.json`](tauri.conf.json), evitando expor a API global do Tauri para o site carregado.
- O arquivo [`dist/index.html`](dist/index.html) funciona apenas como página mínima de fallback (`Loading X...`) exigida pela configuração de `frontendDist` do Tauri.

### 2. Bandeja do sistema (*System Tray*)
- Ao fechar a janela (`CloseRequested`), o aplicativo **não encerra** — ele impede o fechamento e esconde a janela para a bandeja.
- Clique esquerdo no ícone da bandeja alterna entre exibir e ocultar a janela.
- Menu de contexto na bandeja:
  - **Abrir X** — restaura e foca a janela.
  - **Limpar RAM** — pausa mídia, limpa cache temporário do WebView2 e executa *working set trim*.
  - **Sair** — encerra completamente o processo (`app.exit(0)`).

### 3. Script de inicialização injetado (`INIT_SCRIPT`)
Executado no contexto da página carregada:
- Aplica CSS nos tweets (`article[data-testid="tweet"]`) com `content-visibility: auto; contain-intrinsic-size: auto 320px;` para reduzir custo de layout e renderização de itens fora da tela em timelines longas.
- Escuta o evento `visibilitychange` e pausa automaticamente elementos `<video>` e `<audio>` quando `document.hidden` fica verdadeiro.

### 4. Gerenciamento de memória no Windows (`mod win_mem`)
Ao inicializar a janela, o processo registra o PID do processo navegador do WebView2 (`CoreWebView2::BrowserProcessId`). Quando a janela é minimizada ou enviada para a bandeja, o app percorre a árvore de processos filha via `CreateToolhelp32Snapshot` e aplica:

- **Suspensão do WebView2:** `SetIsVisible(false)` e `ICoreWebView2_3::TrySuspend` (revertidos com `SetIsVisible(true)` e `Resume` ao reabrir).
- **Nível de uso de memória baixo:** `ICoreWebView2_19::SetMemoryUsageTargetLevel(LOW)` quando minimizado/oculto e `NORMAL` ao focar/restaurar.
- **EcoQoS / Power Throttling:** `SetProcessInformation(..., ProcessPowerThrottling, ...)` com `PROCESS_POWER_THROTTLING_EXECUTION_SPEED` em toda a árvore do WebView2 enquanto inativo.
- **Trim de Working Set:** `SetProcessWorkingSetSizeEx(..., usize::MAX, usize::MAX, ...)` no processo principal e nos processos filhos do WebView2 (com atraso de 600 ms após ocultar para a bandeja, e também ao minimizar ou clicar em **Limpar RAM**).
- **Limpeza de cache (ação manual *Limpar RAM*):** usa `ICoreWebView2Profile2::ClearBrowsingData` removendo apenas `DISK_CACHE` e `CACHE_STORAGE` — **não** apaga cookies nem sessão de login.

> Em outros sistemas operacionais (`#[cfg(not(target_os = "windows"))]`), o módulo `win_mem` é compilado como *stubs* vazios (sem efeito).

### 5. Argumentos do WebView2 no Windows (`WEBVIEW2_ARGS`)
```text
--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,BackForwardCache,Translate,InterestFeedContentSuggestions
--disable-background-networking
--disable-component-update
--disable-sync
--media-cache-size=33554432
--disk-cache-size=67108864
```
- Limita o cache de mídia em **32 MiB** (`33554432` bytes) e o cache de disco em **64 MiB** (`67108864` bytes).
- Desativa recursos auxiliares em segundo plano (tradução, sugestões, atualização de componentes, sincronização e `BackForwardCache`).

---

## Segurança e Privacidade

- **Sem backend próprio e sem telemetria:** não há servidor intermediário, coleta de dados, analytics ou credenciais embutidas. O app se comunica diretamente com `https://x.com` via WebView2.
- **Isolamento do Tauri:** `withGlobalTauri: false`, sem comandos Tauri expostos ao frontend remoto.
- **Aviso importante sobre SmartScreen:** a flag `--disable-features=...msSmartScreenProtection...` desativa a proteção SmartScreen do Edge/WebView2 dentro desta janela para reduzir overhead. Caso prefira manter essa camada ativa ao abrir links externos ou conteúdos não confiáveis, remova `msSmartScreenProtection` da constante `WEBVIEW2_ARGS` em [`src/main.rs`](src/main.rs) antes de compilar.
- **Sem *single-instance*:** atualmente o app não impede abrir múltiplas instâncias simultâneas.

---

## Requisitos para compilar (Windows)

- **Rust** (`stable`) e `cargo`
- **Microsoft Edge WebView2 Runtime** (pré-instalado na maioria das instalações do Windows 10/11)
- **Visual Studio Build Tools** (C++ / MSVC) para linkagem de binários Windows
- **Windows SDK**

## Build

```powershell
# Clonar o repositório
git clone https://github.com/igormfs/x-lite-rust.git
cd x-lite-rust

# Compilar em modo release (LTO + opt-level="s" + strip)
cargo build --release
```

O binário gerado ficará em `target\release\x-lite.exe`.

> **Nota sobre empacotamento:** em [`tauri.conf.json`](tauri.conf.json), `bundle.active` está definido como `false`, portanto o projeto gera apenas o executável portátil (`x-lite.exe`), sem instalador MSI/NSIS.

---

## Estrutura do repositório

```text
.
├── Cargo.toml         # Dependências (tauri 2, webview2-com 0.39, windows 0.62) e perfil release
├── Cargo.lock         # Versões exatas travadas para build reproduzível
├── build.rs           # Chama tauri_build::build()
├── tauri.conf.json    # Configuração do Tauri v2 (productName, identifier, frontendDist)
├── dist/
│   └── index.html     # Fallback mínimo de carregamento
├── icons/
│   └── icon.ico       # Ícone da janela e da bandeja
└── src/
    └── main.rs        # Código completo do app, bandeja, JS injetado e gerenciamento de memória
```

---

## Limitações conhecidas

- **Foco em Windows:** as otimizações de memória e argumentos de navegador só existem no Windows (`cfg(target_os = "windows")`).
- **Dependência da interface web do X:** alterações no DOM do X (como o atributo `data-testid="tweet"`) podem afetar a regra de `content-visibility: auto`.
- **Projeto não oficial:** sem vínculo ou endosso da X Corp.

---

## Licença

Distribuído sob a licença [MIT](LICENSE).
