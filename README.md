# Mostrador

Painel flutuante para Windows que mostra o consumo da conta do Claude Code:

- sessão de 5 horas;
- consumo semanal;
- previsão de renovação de cada janela;
- atualização automática a cada 90 segundos (configurável), e ao clicar nos medidores;
- ícone na bandeja do sistema, com ações para mostrar, ocultar, atualizar e sair.

A interface usa Rust, eframe/egui e uma thread separada para as chamadas de rede.

![Mostrador: janela de configurações, painel flutuante e medidores na barra de tarefas](docs/screenshot.png)

## Requisitos

- Windows 10 ou 11;
- Rust estável com Cargo;
- Claude Code com login local, ou autorização pelo fluxo do próprio Mostrador;
- fonte Segoe UI, já incluída no Windows.

## Compilar e executar

```powershell
cargo build
.\target\debug\mostrador.exe
```

Para gerar o executável otimizado:

```powershell
cargo build --release
.\target\release\mostrador.exe
```

O botão `X` apenas oculta o painel. Para encerrar o processo, use `Sair` no menu do ícone da bandeja.

## Origem dos dados

O app lê inicialmente:

```text
%USERPROFILE%\.claude\.credentials.json
```

A consulta é feita em:

```text
GET https://api.anthropic.com/api/oauth/usage
```

São usados os campos `five_hour` e `seven_day`. Se a credencial do Claude Code estiver expirada, o app tenta renová-la. O token obtido pelo login do próprio Mostrador fica em `%APPDATA%\Mostrador\config.json` e funciona como alternativa.

## Login pelo navegador

Quando a sessão não for mais válida, selecione `entrar com o navegador`:

1. Autorize na página da Anthropic.
   O login pede só a permissão `user:profile` (leitura do perfil e da cota). Ele não dá acesso a inferência, arquivos, MCP nem plugins.
2. Copie o código exibido na página final.
3. Cole o código no Mostrador e selecione `conectar`.

O fluxo usa PKCE e o redirecionamento manual `https://platform.claude.com/oauth/code/callback`, o mesmo formato aceito atualmente pelo Claude Code. O retorno automático por `localhost` não é utilizado porque o claude.ai o recusou nos testes.

## Configuração

Arquivo:

```text
%APPDATA%\Mostrador\config.json
```

Opções principais:

```json
{
  "refresh_secs": 90,
  "write_back": true,
  "position": [100.0, 100.0]
}
```

- `refresh_secs`: intervalo de atualização. O app limita o valor entre 60 e 3600 segundos.
- `write_back`: permite gravar tokens renovados no arquivo do Claude Code.
- `position`: posição do painel em pontos lógicos. Coordenadas negativas são válidas em monitores à esquerda ou acima do principal.
- `own_token`: credencial do login feito pelo Mostrador. Não é necessário editar esse campo manualmente.

Os tokens ficam em texto puro no arquivo de configuração. Não compartilhe esse arquivo.

## Gravação no arquivo do Claude Code

Com `write_back: true`, o Mostrador grava em `.claude/.credentials.json` apenas a renovação da própria credencial do Claude Code (o refresh token antigo deixa de valer). O token do login do Mostrador nunca é gravado lá.

Cuidados implementados:

- gravação por arquivo temporário e renomeação;
- antes de uma renovação, confirmação de que o `refreshToken` salvo ainda é o mesmo lido no início do ciclo;
- se o Claude Code renovar a credencial nesse intervalo, o Mostrador não sobrescreve a versão mais nova;
- cópia de segurança única em `.credentials.json.mostrador.bak` antes da primeira gravação.

Se não quiser que o app altere a credencial do Claude Code, defina `"write_back": false`.

## Diagnóstico

```text
%APPDATA%\Mostrador\log.txt
%APPDATA%\Mostrador\crash.log
```

O log guarda erros de rede e autenticação. O arquivo é reiniciado quando passa de 512 KiB. Tokens de acesso e refresh tokens não são incluídos intencionalmente nas mensagens.

## Limites e riscos

- Os endpoints de cota e OAuth usados pelo Claude Code podem mudar sem aviso.
- O app usa o mesmo client ID e user-agent do Claude Code porque o endpoint rejeita clientes desconhecidos.
- Uso simultâneo de várias ferramentas com a mesma credencial exige cuidado porque refresh tokens podem ser rotacionados.
- O consumo exibido é o percentual informado pela API, não uma estimativa local.

## A fazer

### Suporte a outros agentes e IAs

- Suporte ao Google Antigravity: reutilizar a sessão local dele, sem pedir outra senha. Depende de APIs internas do Google Cloud Code, que podem mudar ou restringir clientes externos. Esse risco deve ser apresentado antes de habilitar a integração.
- Avaliar o monitoramento do OpenCode e do OpenRouter.
- Seletor de agente/IA: ao entrar, o usuário escolhe qual agente/IA quer autenticar.

### Depois

- Lidar com 2 ou mais agentes ao mesmo tempo.
- Expandir os componentes (painel flutuante, faixa da barra de tarefas e ícone da bandeja) para mostrar cada agente com uma cor diferente.
- Expandir as configurações por agente/IA.
