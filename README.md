# D4 Companion

Companheiro de Diablo IV para Windows. Importa a sua build do Maxroll, do
d4builds.gg ou do Mobalytics e mostra, ao lado do jogo, o que fazer com cada item: aperte **F8**
com o mouse sobre um item e o app lê o tooltip, compara com a build e desenha o
resultado no estilo do próprio jogo.

- **Itens:** o equipamento da build com afixos, greater affixes, têmpera,
  aspectos, gemas e runas, e os talismãs (selo e charms).
- **Skills, Paragon, Mercenários e War Plans:** as árvores da build, passo a
  passo, incluindo os pontos de cada árvore do War Plan e a ordem de gasto.
- **Leitura de itens (F8):** marca os afixos que a build quer, os que faltam e
  dá o veredito (equipar, guardar, descartar). O modo leveling compara com o
  que você tem equipado.
- **Guia no jogo (F7/F6):** um overlay com o paragon, as skills e os
  mercenários enquanto você joga.
- **Atualiza por dentro do app.**
- **Português e inglês:** segue o idioma do Windows (português do Brasil;
  qualquer outro idioma abre em inglês) e pode ser trocado na barra lateral.

O app só lê a tela (captura de imagem e OCR do Windows). Ele não toca na
memória do jogo nem envia teclas.

## Instalar

No PowerShell:

```powershell
irm https://ndworks.dev/d4-companion/install.ps1 | iex
```

O script baixa a última release, confere o SHA-256, instala em
`%LOCALAPPDATA%\Programs\D4 Companion`, cria um atalho no menu Iniciar,
registra o app em **Configurações > Aplicativos** e abre o D4 Companion. O
mesmo comando atualiza uma instalação existente.

Para instalar uma versão específica ou desinstalar:

```powershell
& ([scriptblock]::Create((irm https://ndworks.dev/d4-companion/install.ps1))) -Version 0.2.0
& ([scriptblock]::Create((irm https://ndworks.dev/d4-companion/install.ps1))) -Uninstall
```

A desinstalação também pode ser feita por **Configurações > Aplicativos**. Ela
mantém as configurações (`%APPDATA%\D4 Companion`) e os dados do jogo já
baixados (`%LOCALAPPDATA%\d4-companion`).

[![Baixar D4 Companion](https://img.shields.io/badge/Baixar-D4%20Companion-b02222?style=for-the-badge)](https://ndworks.dev/d4-companion/download)

Prefere sem instalar? Baixe o `D4-Companion-X.Y.Z-windows-x64.zip` da última
release, extraia e rode o `d4-companion.exe`.

## Uso

1. Cole o link de um guia ou planner do Maxroll, ou de uma build do
   d4builds.gg ou do Mobalytics, e clique em **Importar**. O Mobalytics abre
   numa janela do Edge ou do Chrome por alguns segundos; se aparecer uma
   verificação do Cloudflare, clique nela.
2. No jogo, use tela cheia sem bordas (borderless) e ative **Advanced Tooltip
   Information** nas opções, para ver as faixas de valores dos afixos.
3. Passe o mouse sobre um item e aperte **F8**. Os atalhos podem ser trocados
   na aba **Leitura de itens**.

O app procura atualizações ao abrir. Quando há uma nova versão, aparece o botão
**Atualizar** no canto inferior da barra lateral.

## Compilar

Precisa do Rust estável no Windows.

```powershell
cargo run --release -p d4c-app
```

O workspace também tem uma CLI (`cargo run -p d4c-cli -- --help`) para importar
builds e testar a leitura de tooltips a partir de prints.

## Releases

Cada push na `main` com commits `feat`, `fix` ou `perf` (Conventional Commits)
gera uma versão nova: o CI testa, compila, publica a release com o zip, o
`install.ps1` e o `SHA256SUMS.txt`, e o app instalado oferece a atualização.

## Créditos

- Dados do jogo: [Maxroll](https://maxroll.gg), [d4builds.gg](https://d4builds.gg),
  [Mobalytics](https://mobalytics.gg),
  [Diablo4Companion](https://github.com/josdemmers/Diablo4Companion) (MIT) e
  [DiabloTools/d4data](https://github.com/DiabloTools/d4data).
- Fonte da interface: IBM Plex (SIL Open Font License).

Diablo é uma marca registrada da Blizzard Entertainment. Este projeto não é
afiliado nem endossado pela Blizzard. As imagens e fontes do jogo usadas nos
tooltips são baixadas em tempo de execução e não fazem parte deste repositório.

## Licença

[MIT](LICENSE)
