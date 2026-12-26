# Flow

## O que é esta página

É aqui que os agentes de IA trabalham: Claude Code, OpenCode, Gemini CLI, Codex ou qualquer comando seu. Cada **canal** é um agente em um terminal de verdade, rodando em uma pasta de projeto. À esquerda fica o cartão “Canais”; no meio, o terminal do canal selecionado, com o nome e a pasta acima dele. À direita ficam as métricas do agente (“Tokens”, “Semana”, “Controles”) e, abaixo delas, sua pasta “Projetos”, com rolagem própria.

## O que você pode fazer aqui

- conversar com o agente em uma janela de chat no estilo do app, ou alternar para o terminal dele (<kbd>Chat</kbd> / <kbd>Terminal</kbd> acima do agente);
- iniciar um agente em uma pasta de projeto com ▶ e pará-lo com ■;
- manter vários canais rodando e alternar entre eles com <kbd>Ctrl+1</kbd>…<kbd>Ctrl+9</kbd>;
- fechar um canal pelo X dele, com um clique do botão do meio ou pelo menu do botão direito; renomear um canal;
- abrir terminais comuns (o ícone de terminal no cartão “Canais” ou um clique do botão do meio em um espaço vazio da lista de canais);
- ver à direita quantos tokens o agente usou hoje, em 7 ou 30 dias, quanto da entrada dele veio do cache (o anel) e como o trabalho foi dia a dia;
- ver onde um agente escreveu algo enquanto você estava em outro lugar (ponto azul) e onde ele está **esperando você** (ponto amarelo + notificação);
- ver o estado do git de cada projeto: arquivos sem commit e, separadamente para cada servidor (GitHub, Forgejo…), se tudo foi enviado;
- criar pastas e notas `.md` na pasta de projetos, renomeá-las ou movê-las para a lixeira;
- começar uma nova sessão com o agente, retomar qualquer sessão anterior ou compactar uma conversa longa — no menu do canal ⋯;
- colar na conversa uma captura de tela, um vídeo ou qualquer arquivo — <kbd>Ctrl+V</kbd> ou arrastando para a janela do agente;
- levar uma conversa de um agente para outro, inclusive do ChatGPT, Claude.ai ou Gemini;
- abrir arquivos `.md` (um plano, `README.md`, `PLAN.md`) no editor aqui mesmo.

## Como começar a trabalhar em um projeto

1. À direita, pressione <kbd>Escolher pasta de projetos</kbd> e escolha a pasta com seus projetos (uma vez só; altere em Configurações → Flow).
2. Pressione ▶ <kbd>Iniciar</kbd> ao lado de um projeto. Aparece um canal com o nome da pasta, e o agente inicia nele.
3. Converse com o agente no terminal como de costume. Se você já conversou com o Claude nesta pasta, a conversa continua.
4. Para parar o agente, pressione ■ <kbd>Parar</kbd> ao lado do projeto ou no topo do canal. Tudo o que o agente iniciou (servidores de desenvolvimento, comandos em segundo plano) termina junto com ele — no Linux e no Windows. A tela permanece até você iniciar o canal de novo.

## Como fechar um canal

1. Passe o mouse sobre um canal na lista à esquerda — um X aparece no lugar do número dele.
2. Clique no X. Ou clique com o botão do meio no canal, ou botão direito → <kbd>Fechar</kbd>.
3. Se houver algo rodando no canal, o app pergunta antes — pressione <kbd>Parar e fechar</kbd>. O agente ou o terminal para e o canal some da lista.

A conversa do agente não se perde: ▶ ao lado do projeto à direita abre um novo canal e o Claude continua a mesma conversa.

Com o botão direito em um canal, você também pode <kbd>Renomear</kbd>, <kbd>Parar</kbd> ou <kbd>Iniciar</kbd> o canal e abrir <kbd>Configurações do canal</kbd>.

![Menu do canal](../../img/flow-channel-menu.png)

## Como abrir um terminal comum

1. No cartão “Canais”, pressione o ícone de terminal ao lado de <kbd>+</kbd>. Ou clique com o botão do meio em um espaço vazio da lista de canais.
2. “Terminal 1” (depois 2, 3…) aparece na lista, já aberto na sua pasta pessoal.
3. É o seu shell de sempre, com as suas configurações: o zsh lê `~/.zshrc`, o bash os arquivos dele, igual ao terminal do sistema.
4. Renomeie com botão direito → <kbd>Renomear</kbd>. Feche como qualquer canal (X, botão do meio, menu).

O terminal roda no tmux como os agentes: fechar o app não o interrompe. O tempo em um terminal não conta como trabalho dos agentes.

![Terminal no Flow](../../img/flow-terminal.png)

## Como criar um canal você mesmo

1. No cartão “Canais”, pressione <kbd>+</kbd> (<kbd>Novo canal</kbd>).
2. Digite um nome, pressione <kbd>Escolher pasta</kbd> e escolha um agente.
3. Em <kbd>Comando personalizado</kbd>, digite um comando (por exemplo, `npm run dev`) ou deixe vazio para um terminal comum.
4. Pressione <kbd>Salvar</kbd> e depois <kbd>Iniciar</kbd>.

Altere um canal com ⚙ no topo dele ou com um clique duplo nele na lista. Arraste os canais para reordená-los: uma linha azul mostra onde o canal vai ficar.

## Como trabalhar com os arquivos do projeto

1. Clique em uma pasta à direita para expandi-la.
2. Botão direito ou <kbd>⋯</kbd>: <kbd>Nova pasta</kbd>, <kbd>Nova nota .md</kbd>, <kbd>Renomear</kbd>, <kbd>Mover para a lixeira</kbd>.
3. Clique em um arquivo `.md` para abri-lo no meio; ele salva sozinho. Volte com <kbd>Voltar ao terminal</kbd>.

## Como ver o que foi enviado

As marcas do git ficam abaixo do nome do canal e no cabeçalho do terminal. Passe o mouse para ver os detalhes.

- <kbd>✎3</kbd> — 3 arquivos alterados ou adicionados e sem commit;
- <kbd>origin ✓</kbd> — o servidor `origin` tem tudo;
- <kbd>forgejo ↑2</kbd> — 2 commits ainda não enviados para o `forgejo`; “tag” — uma tag (por exemplo, uma nova versão) não foi enviada;
- <kbd>origin ↓</kbd> — o servidor tem commits mais novos que os seus;
- <kbd>forgejo ⚠</kbd> (tracejado) — o servidor não respondeu em 10 segundos (desligado ou sem rede).

O projeto à direita tem uma única marca: a mais importante delas. Os servidores são verificados a cada 5 minutos, quando você volta à janela, depois que um agente termina e com o botão ↻ ao lado das marcas. O app só lê o estado dos servidores e nunca altera seus repositórios.

## Como conversar com o agente no chat

Os canais do Claude Code, Codex, Gemini CLI e OpenCode abrem como um chat: suas mensagens à direita, as respostas do agente como texto e o que ele fez (leu, alterou, executou) como linhas curtas. Clique em uma linha para ver a alteração no arquivo ou a saída do comando.

1. Escreva uma mensagem embaixo e pressione <kbd>Enter</kbd> (<kbd>Shift+Enter</kbd> para uma nova linha).
2. Um arquivo: o clipe, <kbd>Ctrl+V</kbd> ou arraste-o para o chat.
3. Enquanto o agente trabalha, o que ele está fazendo aparece acima da caixa; <kbd>Parar a resposta</kbd> o interrompe.
4. Quando o agente pede permissão ou oferece uma escolha, aparece o cartão <kbd>O agente está esperando por você</kbd> com a tela dele e botões de teclas (1, 2, 3, setas, <kbd>Enter</kbd>, <kbd>Esc</kbd>). Para qualquer outra coisa, <kbd>Abrir o terminal</kbd>.
5. O seletor <kbd>Chat</kbd> / <kbd>Terminal</kbd> acima do agente mostra o mesmo agente e a mesma conversa; o app lembra a escolha de cada canal.

![Chat com um agente](../../img/flow-chat.png)

O agente trabalha exatamente como no terminal, com o seu login e as configurações dele: o chat lê o registro da conversa que o próprio agente guarda e digita suas mensagens no terminal dele.

![O agente está esperando por você](../../img/flow-chat-waiting.png)

## Quando um agente está esperando você

Se um agente terminou ou está pedindo permissão enquanto você está em outro canal, página ou janela, o ponto do canal fica amarelo, um som toca, aparece uma notificação do sistema e o app pisca na barra de tarefas. A marca some assim que você abre o canal.

- Desative as notificações em Configurações → Flow; escolha o som em Configurações → Notificações (<kbd>Silencioso</kbd> para desativá-lo).
- O app considera que um agente está esperando quando ele toca a campainha do terminal, ou trabalhou e depois ficou em silêncio por 10 segundos.

O número de agentes esperando você também aparece nas outras páginas: um número amarelo ao lado de <kbd>Flow</kbd> no menu à esquerda. Um ponto vermelho ali significa que um agente terminou com erro e você ainda não abriu o canal.

Os agentes rodam no tmux (se ele estiver instalado): feche a janela ou bloqueie o perfil e o agente continua trabalhando; quando você abre o app de novo, o canal se conecta à mesma sessão. Recarregar a janela (<kbd>F5</kbd>) também não interrompe os agentes.

Depois que o computador desliga (ou a energia cai), ou sem tmux depois que o app fecha, os canais que estavam rodando iniciam de novo sozinhos assim que você entra e continuam a conversa. Canais que você parou com <kbd>Parar</kbd>, ou cujo agente terminou sozinho (por exemplo, `/exit`), não são restaurados. Desative em “Configurações → Flow → Restaurar agentes depois de reiniciar”.

## Como trabalhar com os agentes de outro computador

O Flow no celular ou em outro PC mostra os canais do seu computador: os mesmos agentes e as mesmas conversas, não uma cópia. Os agentes rodam naquele computador.

1. No PC com os agentes: Configurações → **Acesso ao Flow** → ative o acesso → <kbd>Conectar dispositivo</kbd>.
2. No celular ou no outro PC: <kbd>Flow</kbd> → <kbd>Adicionar computador</kbd>. Com o celular, escaneie o código; em um PC, digite o endereço e o código.
3. Compare as quatro palavras nas duas telas. Se forem iguais, escolha no PC o nível de acesso e pressione <kbd>As palavras coincidem, permitir</kbd>. Se forem diferentes, cancele.
4. No celular, confirme que é você com a digital ou o bloqueio de tela. Ele pergunta de novo após 15 minutos sem atividade e pelo menos uma vez a cada 8 horas.
5. Escolha um canal. No celular, os que esperam você vêm primeiro; <kbd>Sim</kbd>, <kbd>Não</kbd>, <kbd>Esc</kbd> e <kbd>Ctrl+C</kbd> ficam acima do campo, e o terminal e os arquivos, no topo. Em um PC, os canais de outros computadores ficam abaixo dos seus, e uma moldura cor de ameixa lembra para onde vão suas palavras.

![Um canal de outro computador em um PC](../../img/flow-remote.png)

![Flow no celular](../../img/phone-flow.png)

Bom saber:

- Os dois dispositivos precisam estar na mesma rede ou na sua VPN. Não há acesso pela internet sem VPN.
- Depois que aquele PC reinicia, alguém precisa abrir o perfil nele.
- Enquanto o agente faz uma pergunta, o campo de mensagem fica bloqueado, para que uma mensagem não vire uma resposta acidental.
- Se o agente permite escolher várias opções, os números só as marcam. Quando tudo estiver marcado, toque em <kbd>Enviar a escolha</kbd>.
- Os arquivos anexados são enviados para aquele computador.
- Os avisos de que um agente está esperando chegam só com o app aberto.
- Com o nível “Somente ver” você pode observar, mas não escrever.

## Como escolher se o Claude Code pede permissão

Normalmente o Claude Code pergunta no terminal antes de executar um comando ou alterar um arquivo (as configurações dele decidem quando). Em um perfil novo, o app deixa assim. Para que ele trabalhe sem perguntar:

1. Abra <kbd>Configurações</kbd> → <kbd>Agentes</kbd> e ative <kbd>Deixar o Claude Code trabalhar sem pedir permissão</kbd> no cartão do Claude Code.
2. Pare o canal e inicie-o de novo.

**Cuidado:** o Claude Code passa a ser iniciado com `--dangerously-skip-permissions`. Ele executa qualquer comando e altera ou exclui qualquer arquivo que sua conta possa acessar, sem perguntar antes. O texto que ele lê em um projeto ou em uma página da web também pode influenciar o que ele faz.

Os outros agentes são iniciados sem opções desse tipo e seguem as próprias configurações.

## Como trabalhar com seu agente próprio

O agente próprio trabalha com um modelo no seu computador ou servidor (como iniciá-lo: [Configurações](Settings.md#como-rodar-seu-agente-próprio-com-seu-próprio-modelo)). Em vez de um terminal, o canal mostra uma conversa desenhada pelo próprio app.

![Agente próprio no Flow](../../img/flow-local.png)

1. Crie um canal (ou abra o ⚙ de um existente) e escolha o agente <kbd>Agente próprio</kbd>.
2. Escreva a tarefa e pressione <kbd>Enter</kbd> (<kbd>Shift+Enter</kbd> começa uma nova linha).
3. O agente lista, lê e pesquisa sozinho os arquivos da pasta do canal; cada ação aparece abaixo da resposta, clique nela para ver o resultado.
4. Antes de alterar um arquivo, o agente mostra as alterações (vermelho: o que ele remove, verde: o que ele adiciona), e antes de executar um comando, o comando. Pressione <kbd>Permitir</kbd> ou <kbd>Recusar</kbd>, ou permita essas ações pelo resto da conversa.
5. <kbd>Parar</kbd> interrompe a resposta atual. <kbd>Nova conversa</kbd> começa do zero, e as anteriores ficam na lista acima da conversa: escolha uma para voltar a ela. A lixeira ao lado exclui a conversa aberta.

O agente fica dentro da pasta do canal. Embaixo você vê quanto da memória da conversa está em uso e com que velocidade o modelo escreve. Quando a memória acaba, as partes mais antigas da conversa são encurtadas sozinhas. As conversas ficam guardadas criptografadas no perfil.

As conversas pertencem ao projeto, não ao canal: elas aparecem em todos os canais da mesma pasta e, com a sincronização de conversas ativada, também no canal deste projeto no seu outro computador ([como ativar](Settings.md#como-sincronizar-as-conversas-do-agente-próprio-entre-seus-computadores)). O projeto é identificado pelo repositório git (o endereço `origin` dele) ou, sem git, pelo nome da pasta. Se a pasta tiver outro nome no outro computador, informe o mesmo <kbd>Projeto das conversas</kbd> no ⚙ do canal nos dois. Uma conversa continuada em dois computadores enquanto eles não se viam vira duas: a segunda é marcada como "ramo de outro computador".

## Como colar um comando pronto

1. No cabeçalho do canal, clique em <kbd>Comandos</kbd>.
2. Escolha um comando — o texto vai para o terminal do agente (e é enviado na hora, se estiver configurado assim).
3. Seus próprios comandos — <kbd>Editar comandos…</kbd> no mesmo menu (abre “Configurações → Flow”).

## Como começar uma nova sessão ou retomar uma anterior

Conversas longas cansam os agentes: eles se confundem e inventam coisas com mais frequência. Aí é melhor começar uma nova sessão — a antiga não se perde.

1. Clique em ⋯ ao lado do nome do canal (ou clique com o botão direito no canal).
2. Escolha <kbd>Nova sessão</kbd> — o agente reinicia com uma conversa limpa. Se ele estiver trabalhando nesse momento, o app pergunta antes.
3. Para voltar a uma anterior — <kbd>Retomar uma sessão…</kbd>: a lista mostra o título de cada uma (as primeiras palavras da conversa), quando foi e o tamanho. Clique na que você precisa.
4. Não quer perder a conversa, mas o agente já está se perdendo — <kbd>Compactar a conversa</kbd>: o agente resume para si mesmo o que aconteceu.

Quando uma conversa fica longa, aparece acima do terminal uma barra discreta com os mesmos botões; esconda-a com ✕.

![Escolher uma sessão](../../img/flow-session-menu.png)

No mesmo menu há <kbd>Copiar o ID da sessão</kbd> (para abrir esta conversa em um terminal comum), <kbd>Abrir a pasta do projeto</kbd> e <kbd>Duplicar o canal</kbd> — um segundo agente na mesma pasta.

## Como colar uma captura de tela, um vídeo ou qualquer arquivo

1. Copie uma captura de tela (ou um arquivo no gerenciador de arquivos).
2. Clique no terminal do agente e pressione <kbd>Ctrl+V</kbd> — ou simplesmente arraste o arquivo para a janela do agente.
3. O caminho do arquivo aparece na linha de entrada do agente — escreva o que fazer com ele e envie.

Qualquer arquivo serve: HTML, CSS, uma planilha, um PDF, um arquivo compactado. O agente lê sozinho. De um vídeo o app também tira 8 quadros — os agentes conseguem ver imagens, mas não vídeo. Os arquivos colados ficam na pasta própria do app e são apagados sozinhos depois de 7 dias.

## Como levar uma conversa para outro agente

1. No menu do canal ⋯ escolha <kbd>Exportar a conversa…</kbd>, clique na conversa e escolha uma pasta. Lá aparece uma pasta com a conversa: `conversation.md` (a conversa inteira em texto), `media/` (imagens, som, vídeo) e `original/` (o arquivo do próprio agente).
2. No canal de outro agente — <kbd>Importar uma conversa…</kbd> e escolha `conversation.md` dessa pasta. O agente recebe a conversa e continua dali.
3. Importada no mesmo agente (por exemplo, em outro computador), a conversa é restaurada exatamente como estava.

**Do ChatGPT, Claude.ai ou Gemini.** Primeiro baixe seus dados no próprio serviço:

- ChatGPT — “Configurações → Controles de dados → Exportar dados”, o arquivo chega por e-mail;
- Claude.ai — “Configurações → Privacidade → Exportar dados”;
- Gemini — [Google Takeout](https://takeout.google.com), só “Minha atividade” → “Apps do Gemini” (JSON é mais confiável que HTML).

Depois, em um canal — <kbd>Importar uma conversa…</kbd>, escolha o `.zip` baixado e clique na conversa na lista.

O que vem junto: ChatGPT — texto, imagens e som; Claude.ai — texto e o conteúdo dos documentos anexados (o arquivo dele não tem imagens, só os nomes delas); Gemini — pedidos, respostas e arquivos anexados. O Gemini guarda pedidos soltos em vez de conversas: o app junta-os pelo link da conversa e, onde não houver link, pelo horário (uma pausa de mais de 30 minutos começa uma nova conversa).

> Uma exportação são arquivos comuns, sem criptografia. Antes de repassá-los, confira se não há senhas ou chaves neles.

## Como abrir um terminal ao lado do agente

1. O agente precisa estar rodando no tmux. No cabeçalho do canal, clique no botão de dividir.
2. Escolha <kbd>Terminal à direita</kbd> ou <kbd>Terminal abaixo</kbd> — um shell abre na pasta do projeto.
3. Alterne entre as partes com o mouse. Feche com `exit`; o agente continua trabalhando.

## Como ver o que o agente alterou

1. No cabeçalho do canal, clique em <kbd>Alterações</kbd>.
2. No topo — o commit a partir do qual as alterações são contadas e quantos commits o agente fez; abaixo — os arquivos (`+` linhas adicionadas, `−` removidas, “novo” — ainda não está no git).
3. Clique em um arquivo para expandir ou recolher as alterações dele. Feche com ✕.

![Alterações desta sessão](../../img/flow-diff.png)

O ponto de partida é o estado da pasta quando o agente foi iniciado pela última vez. É só para visualizar: nada é revertido.

## Quanto custa um agente

De relance — à direita, sem cliques: o cartão “Tokens” mostra os tokens novos (o que o agente leu pela primeira vez e escreveu), a saída, quanto foi relido do cache e o valor do período escolhido em “Controles” (<kbd>Hoje</kbd>, <kbd>7 dias</kbd>, <kbd>30 dias</kbd>), e o anel mostra quanto da entrada o agente leu do cache (quanto mais, mais barato). Relido do cache é a conversa inteira que o agente lê de novo antes de cada resposta: chega fácil a dezenas de milhões por dia, mas custa dez vezes menos, por isso não é somado aos tokens. “Semana” mostra os tokens novos de cada um dos últimos 7 dias; a barra de hoje é a última. Os números são atualizados a cada dois minutos.

Em detalhes:

1. No cartão “Controles” à direita, clique em <kbd>Custos</kbd>.
2. Escolha um período: <kbd>Hoje</kbd>, <kbd>7 dias</kbd> ou <kbd>30 dias</kbd>.
3. Você vê o total, os tokens por dia e por modelo. Os preços dos modelos são alterados em “Configurações → Flow → Preços dos modelos”.

![Custos dos agentes](../../img/flow-costs.png)

Por enquanto, os custos são contados só para o Claude Code. Com uma assinatura Pro/Max, os tokens não são cobrados — isto é uma estimativa pelos preços da API.

## Como encontrar algo nas conversas com agentes

1. Clique no campo <kbd>Pesquisar conversas</kbd> no cartão superior ou pressione <kbd>Ctrl+Shift+F</kbd> (funciona no terminal também).
2. Digite uma palavra ou frase — a partir de 2 caracteres. Maiúsculas e minúsculas não importam.
3. A lista mostra quem disse (<kbd>Você</kbd> ou <kbd>Agente</kbd>), o projeto e a hora. Escolha uma linha com ↑↓ e pressione <kbd>Enter</kbd> (ou clique).
4. A conversa abre no centro, no ponto encontrado, com as correspondências destacadas. Feche com ✕.

![Pesquisar conversas](../../img/flow-search.png)

A pesquisa cobre todas as conversas com o Claude Code neste computador, mesmo com os registros de conversas desativados. A primeira pesquisa pode levar um segundo.

## Como o tempo de trabalho do agente é contado

Enquanto um agente trabalha ou você escreve para ele, o chat mostra um cronômetro correndo na tarefa “canal · agente”. Se tanto o agente quanto você ficarem em silêncio por mais de 5 minutos, o cronômetro para na última ação e volta a correr quando o trabalho continua. Uma tarefa por canal por dia.

- Esse tempo não entra no relatório, que trata do seu próprio trabalho. O tempo, os commits e o gasto de cada canal estão em <kbd>Estatísticas</kbd> → <kbd>Agentes</kbd>.
- Não quer contar este canal hoje — clique em “Concluir” na tarefa dele no chat.
- Para desativar totalmente — “Configurações → Flow → Registrar o tempo de trabalho dos agentes”.

## Como copiar uma resposta longa do agente

A seleção no próprio terminal não passa da tela visível, por isso uma saída longa era copiada só em parte. Para pegar tudo:

1. Clique em <kbd>Texto do canal</kbd> (o ícone de copiar acima do terminal).
2. Abre-se uma janela com todo o histórico do canal como texto simples, rolada até o fim — no mais recente.
3. Selecione com o mouse o que precisa (dá para rolar enquanto seleciona) — é copiado na hora; ou clique em <kbd>Copiar tudo</kbd>.
4. <kbd>Esc</kbd> ou <kbd>Fechar</kbd> — de volta ao terminal.

Linhas longas nesse texto não ficam quebradas pela largura da tela, e as tabelas do agente viram tabelas de verdade ao colar no chat.

## Teclas no terminal

- <kbd>Ctrl+C</kbd> funciona como em qualquer terminal: interrompe o agente;
- <kbd>Ctrl+Shift+C</kbd> copia a seleção, <kbd>Ctrl+V</kbd> ou <kbd>Ctrl+Shift+V</kbd> cola;
- o botão do meio do mouse cola o que você selecionou por último (aqui ou em outro app) — uma vez; o botão direito não cola nada no terminal;
- <kbd>Ctrl+1</kbd>…<kbd>Ctrl+9</kbd> alternam entre canais, <kbd>F1</kbd> abre esta ajuda.
- Role a saída: roda do mouse ou <kbd>PageUp</kbd> / <kbd>Shift+PageUp</kbd>; <kbd>PageDown</kbd> ou <kbd>q</kbd> leva de volta ao final. No Claude Code e em outros programas de tela cheia que tratam o mouse por conta própria, quem rola é o programa.
- Comece a digitar com o histórico rolado para cima — o terminal volta ao final e o texto vai para o programa.
- <kbd>Comandos</kbd>, <kbd>Alterações</kbd> e <kbd>Custos</kbd> existem só nos canais de agentes, não em um terminal comum.

## Se algo deu errado

- **O Claude Code fica escuro no tema claro** (suas mensagens aparecem como uma barra cinza-escura). O app inicia o Claude Code com o mesmo tema que o seu — claro ou escuro — mantendo a sua variante (por exemplo, a adequada para daltonismo). O agente pega o tema ao iniciar, então, quando ele foi iniciado com outro tema (antes de uma atualização ou de uma troca de tema), aparece uma barra com <kbd>Reiniciar</kbd> acima do terminal — pressione; a conversa continua.

- **Apareceram na conversa com o agente palavras que você não enviou** (por exemplo, nomes de botões de outra página). Uma colagem chega ao agente só logo depois de você pressionar no terminal — clique do botão do meio, <kbd>Ctrl+V</kbd>, <kbd>Ctrl+Shift+V</kbd> ou <kbd>Shift+Insert</kbd>. Se essas palavras ainda aparecerem, conte o que você fez logo antes e envie o log (<kbd>Configurações</kbd> → <kbd>Sobre</kbd> → <kbd>Abrir a pasta de logs</kbd>): ele mostra quando e de onde veio a colagem (sem o texto em si).

- **O git diz “Another git process seems to be running… index.lock”.** Se nenhum git estiver rodando agora, exclua `.git/index.lock` na pasta do projeto e tente de novo.
- **O canal terminou na hora (ponto vermelho).** Leia o terminal. Normalmente o agente não está instalado ou não está conectado: inicie-o no canal de novo e entre como o agente pedir.
- **“Não foi possível iniciar…”.** O programa do agente não existe. Instale-o ou escolha outro agente em ⚙.
- **“A pasta de projetos não está disponível”.** O disco com seus projetos não está conectado. Conecte-o e pressione ↻ <kbd>Atualizar</kbd>.
- **Arquivos novos não aparecem.** A lista é atualizada quando você volta à janela do app, ou com ↻.
- **O agente fechou na hora e depois iniciou de novo.** É o esperado: não havia conversa para continuar nesta pasta, então o app iniciou o agente com uma nova.
- **O agente não existe ou não está conectado.** Veja Configurações → Agentes: lá aparece o estado de cada agente e há um botão <kbd>Instalar</kbd>.
- **⚠ ao lado de um servidor que funciona.** O servidor pede uma senha ou chave que o app não consegue digitar. Verifique se `git push` funciona em um terminal sem senha (por exemplo, com uma chave SSH).
- **“O agente está esperando” chega enquanto o agente ainda trabalha.** O agente não imprimiu nada por um tempo (por exemplo, esperando a rede). Isso é raro; as notificações podem ser desativadas nas configurações.
- **Os agentes pararam sozinhos.** Sem tmux, eles param quando o perfil é bloqueado ou o app fecha; depois que você entra, iniciam de novo sozinhos e continuam a conversa (a menos que “Restaurar agentes depois de reiniciar” esteja desativado). Para manter os agentes rodando, instale o pacote `tmux` e confira a chave em “Configurações → Flow”.
- **Não dá para selecionar texto com o mouse.** No tmux, o mouse rola e alterna painéis; segure <kbd>Shift</kbd> ao selecionar.
- **Não há botão de dividir.** O agente roda sem tmux. Ative o tmux nas configurações e inicie o canal de novo.
- **“A pasta do canal não está no git” nas alterações.** As alterações só aparecem para pastas com git.
- **“O modelo não está em execução” em um canal com agente próprio.** Pressione <kbd>Iniciar</kbd> nessa faixa ou em “Configurações → Agente próprio”.
- **O agente próprio diz “Não há memória de vídeo ou RAM suficiente”.** Diminua a memória da conversa em “Configurações → Agente próprio” ou escolha um modelo menor (Q3 em vez de Q4, por exemplo).
- **O agente próprio responde muito devagar.** O modelo não cabe na placa de vídeo e roda em parte no processador. Diminua a memória da conversa, feche outros programas que usam a placa de vídeo ou escolha um modelo menor.
- **A pesquisa não encontra nada.** Por enquanto, só as conversas com o Claude Code são pesquisadas. Confira se a palavra está escrita como na conversa.
- **O cronômetro do agente corre, embora eu não esteja trabalhando.** O agente está imprimindo algo (por exemplo, uma compilação longa) — esse é o trabalho dele. Pare o agente com ■ ou desative o registro nas configurações.
- **O chat diz “Não foi possível ler a conversa deste agente”.** O agente mudou a forma de guardar as conversas. Mude para <kbd>Terminal</kbd>: lá tudo funciona.
- **O chat não mostra uma resposta que está no terminal.** Alguns agentes só escrevem a resposta no fim de uma etapa; espere alguns segundos. Se vários canais com o mesmo agente trabalham em uma pasta, o chat mostra a conversa mais recente; escolha a que você quer no menu ⋯ → <kbd>Retomar uma sessão…</kbd>.
- **“Retomar uma sessão…” mostra uma lista vazia.** Ainda não houve conversas com este agente nesta pasta, ou o agente mudou a forma de guardar as sessões. “Nova sessão” e “Continuar a última” funcionam de qualquer forma.
- **Uma captura de tela não é colada.** Clique primeiro no terminal do agente. Se há uma imagem na área de transferência, mas nada é colado, salve a captura como arquivo e arraste-a para a janela.
- **Um vídeo chegou sem quadros.** Falta ao sistema um codec para esse formato. O agente recebeu mesmo assim o caminho do vídeo; converta-o para MP4 ou WebM se precisar dos quadros.
- **“Isto não é um arquivo de exportação…”.** Escolha o `.zip` que o serviço enviou, sem descompactá-lo. Para o Gemini, o Takeout precisa incluir “Minha atividade”.
- **“Não foi possível ler as conversas do arquivo…”.** O serviço mudou o formato de exportação. Avise em Issues no GitHub; enquanto isso, você pode importar a conversa como texto: salve-a como arquivo `.md` e escolha-o em <kbd>Importar uma conversa…</kbd>.
- **“sem preço” nos custos.** O modelo não está na tabela de preços — adicione-o em “Configurações → Flow → Preços dos modelos”.
- **O computador está desligado ou fora da rede.** Verifique se ele está ligado e com o perfil aberto, se os dois dispositivos estão na mesma rede ou VPN e se o firewall dele libera a porta (UDP) mostrada em Configurações → Acesso ao Flow.
- **“Sim” e “Não” não funcionam.** O app não reconheceu as opções e não adivinha. Escolha com as teclas abaixo da pergunta ou abra o terminal.
