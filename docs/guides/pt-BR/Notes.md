# Notas

## O que é esta página

Seu caderno: dados bancários, instruções, dicas de senha, ideias. Notas e pastas formam uma árvore de qualquer profundidade, e uma nota pode conter as próprias notas aninhadas, como no Notion. Tudo é salvo sozinho assim que você para de digitar.

## O que você pode fazer aqui

- criar pastas e notas e aninhá-las com a profundidade que quiser;
- escrever texto formatado: títulos, listas, listas de verificação, tabelas, código, links;
- adicionar fotos, áudio, vídeo e outros arquivos direto no texto, e uma capa acima do título;
- dar um ícone a uma pasta ou nota — mais de 7.000 ícones de linha, com pesquisa em ucraniano ou inglês, ou qualquer emoji;
- adicionar itens importantes aos <kbd>Favoritos</kbd> — eles ficam sempre no topo, à esquerda;
- ligar notas com `[[Título]]` e ver, embaixo, quais notas apontam para cá;
- marcar notas com `#tags` e encontrar todas as notas com uma tag;
- encontrar rapidamente uma nota por uma palavra do título ou do texto;
- criar notas a partir de modelos (ata de reunião, conciliação) com a data já preenchida;
- ver versões anteriores de uma nota e restaurar a que você precisa;
- definir um lembrete sobre uma nota — ele aparece na hora certa e abre a nota;
- trazer notas do Obsidian ou de outra pasta `.md` e salvar todas as notas como arquivos comuns;
- levar uma entrada do chat para as notas com um botão;
- mover o que não serve para a lixeira e restaurar em até 30 dias.

## Como criar uma nota

1. Clique em <kbd>Nova nota</kbd> no topo. Para criá-la dentro de uma pasta ou de outra nota, clique nela com o botão direito e escolha <kbd>Nova nota dentro</kbd>.
2. Digite um título e pressione <kbd>Enter</kbd>: o cursor vai para o texto.
3. Escreva. Os botões de formatação ficam na barra abaixo do título. Seu texto é salvo sozinho (“Salvo” no canto superior direito).

## Como organizar as notas

1. Arraste uma nota com o mouse: sobre outra linha — ela vai para dentro; sobre a borda superior ou inferior de uma linha — ela vai antes ou depois.
2. Ou clique com o botão direito (ou em <kbd>⋯</kbd> na linha) e escolha <kbd>Mover para…</kbd>.
3. O mesmo menu tem <kbd>Renomear</kbd>, <kbd>Trocar ícone</kbd>, <kbd>Adicionar aos favoritos</kbd>, <kbd>Duplicar</kbd>, <kbd>Mover para a lixeira</kbd>.

## Como encontrar uma nota

1. Pressione <kbd>Ctrl+P</kbd> em qualquer página ou clique no campo <kbd>Pesquisar notas</kbd>.
2. Comece a digitar: as notas correspondentes aparecem logo abaixo, com um trecho do texto e a pasta em que estão.
3. Escolha uma com <kbd>↑</kbd> <kbd>↓</kbd> e pressione <kbd>Enter</kbd>.

## Como adicionar foto, áudio, vídeo ou arquivo

1. Arraste um arquivo para o texto da nota — ou clique no clipe na barra acima do texto e escolha os arquivos. Você também pode copiar um arquivo no gerenciador de arquivos ou uma imagem no navegador e colar no texto (<kbd>Ctrl+V</kbd>).
2. Uma foto aparece no texto; áudio e vídeo vêm com um botão de reproduzir. Qualquer outro arquivo (PDF, planilha) vira um link: clique nele para abrir.
3. Para remover, clique na imagem ou no player e pressione <kbd>Delete</kbd>.

Arquivos de até 200 MB. No perfil, os arquivos são criptografados junto com as notas; em uma pasta comum, eles vão para a subpasta `assets` e o Obsidian os mostra.

## Como adicionar uma capa

1. No topo da nota, clique em <kbd>Capa</kbd> e escolha uma imagem.
2. A capa fica fixa, para você não a deslocar sem querer. Para escolher qual parte da imagem fica visível, passe o mouse sobre ela, clique em <kbd>Reposicionar</kbd>, arraste a imagem para cima ou para baixo e clique em <kbd>Salvar posição</kbd> (ou <kbd>Cancelar</kbd>).
3. Também ali: <kbd>Trocar</kbd> — outra imagem, <kbd>Remover</kbd> — sem capa.

## Como ligar notas

1. No texto de uma nota, digite `[[` — aparece uma lista de notas.
2. Digite parte de um título, escolha com <kbd>↑</kbd> <kbd>↓</kbd> e pressione <kbd>Enter</kbd>. Se essa nota ainda não existe, escolha <kbd>Criar a nota “…”</kbd>.
3. Clique em um link para ir até lá. Um link para uma nota inexistente oferece criá-la.
4. Embaixo de cada nota fica <kbd>Links para cá</kbd>: as notas que apontam para ela.

Renomeou uma nota — os links para ela nas outras notas se atualizam sozinhos (se só esta nota tinha o título antigo). O Obsidian entende os mesmos links `[[…]]`.

## Como marcar notas com tags

1. Escreva `#` e uma palavra sem espaços no texto: `#banco`, `#urgente`. Para um subtópico, use uma barra: `#trabalho/banco`.
2. A tag fica destacada. Clique nela — a pesquisa mostra todas as notas com essa tag.
3. Ou digite `#` no campo <kbd>Pesquisar notas</kbd>: todas as suas tags aparecem com a contagem de notas. `#trabalho` também encontra `#trabalho/banco`.

## Como criar uma nota a partir de um modelo

1. Clique em <kbd>De um modelo</kbd> no topo (ou em <kbd>De um modelo</kbd> no menu do botão direito de uma pasta — a nota vai para dentro dela).
2. Escolha um modelo. Aparece uma nova nota com o texto e o ícone dele.
3. Para transformar uma nota sua em modelo, clique nela com o botão direito e escolha <kbd>Salvar como modelo</kbd>. Os modelos são notas comuns na pasta <kbd>Modelos</kbd>: edite ou exclua-os lá.
4. Os modelos podem conter `{{date}}`, `{{time}}` e `{{title}}` — a data de hoje, a hora e o título são preenchidos. Seu próprio formato de data: `{{date:DD.MM.YYYY}}`.

![Uma nova nota a partir de um modelo](../../img/notes-templates.png)

## Como restaurar uma versão anterior

1. Abra a nota e clique em <kbd>Histórico</kbd> no canto superior direito.
2. As versões salvas, com as datas, ficam à esquerda; como a nota estava, à direita.
3. Escolha uma e clique em <kbd>Restaurar esta versão</kbd>. O texto atual não se perde — ele também vai para o histórico.

Uma versão é guardada quando você altera a nota 5 minutos ou mais depois do salvamento anterior, para que a digitação contínua não encha o histórico. As 100 versões mais recentes são mantidas.

![Histórico da nota](../../img/notes-history.png)

## Como criar um lembrete sobre uma nota

1. Abra a nota e clique em <kbd>Lembrar</kbd> no canto superior direito.
2. Escolha o dia, a hora e com quanta antecedência lembrar — como em qualquer evento. O título é o da nota; você pode alterá-lo.
3. Quando o lembrete aparecer, clique em <kbd>Nota</kbd> — abre exatamente aquela nota. Na <kbd>Agenda</kbd> e nos eventos do dia, esse evento tem um botão de folha que também abre a nota.

## Como levar uma entrada do chat para as notas

1. No chat, abaixo da entrada, clique no botão de folha — <kbd>Para notas</kbd>.
2. A nota aparece na pasta <kbd>Do chat</kbd>: o título é a primeira linha da entrada, com os arquivos incluídos. A entrada do chat em si não muda.

## Como trocar um ícone

1. Clique no ícone ao lado do título da nota (ou em <kbd>Trocar ícone</kbd> no menu do botão direito).
2. Na aba <kbd>Ícones</kbd>, comece a digitar uma palavra: “dinheiro”, “ligação”, “gato” — em ucraniano também funciona. O conjunto de destaques vem primeiro, depois os conjuntos completos Lucide e Tabler; os botões <kbd>Destaques</kbd>, <kbd>Lucide</kbd>, <kbd>Tabler</kbd> deixam só um conjunto.
3. Para um emoji, mude para a aba <kbd>Emoji</kbd>: pesquisa, grupos e os seus recentes primeiro.
4. <kbd>Sem ícone</kbd> traz de volta a pasta ou folha simples.

## Como trazer notas de outra pasta ou salvá-las como arquivos

1. Clique em <kbd>⋯</kbd> no canto superior direito.
2. <kbd>Importar de uma pasta…</kbd> — escolha uma pasta com arquivos `.md` (por exemplo, um cofre do Obsidian). As notas aparecem em uma nova pasta <kbd>Importação</kbd> com a data — com todas as subpastas, fotos e arquivos. Para colocá-las em uma pasta específica, clique nela com o botão direito e escolha <kbd>Importar aqui…</kbd>. A pasta escolhida em si não é alterada.
3. <kbd>Exportar para uma pasta…</kbd> — todas as notas são salvas como arquivos `.md`, com fotos e arquivos, em uma nova pasta “Workflowice — notas <data>” dentro da que você escolher. Esses arquivos não são criptografados: guarde-os onde outras pessoas não tenham acesso.
4. <kbd>Abrir a pasta “Entrada”</kbd> (disponível quando as notas ficam no perfil): solte ali arquivos `.md`, pastas com eles ou quaisquer outros arquivos (PDF, fotos). Assim que você abrir a aba <kbd>Notas</kbd> ou voltar à janela, o app os leva para a pasta de notas <kbd>Entrada</kbd>, criptografa e remove os originais.

![Importar, exportar e Entrada](../../img/notes-import.png)

## Onde as notas ficam guardadas

Por padrão — criptografadas no perfil, junto com todo o resto. Em <kbd>Configurações</kbd> → <kbd>Notas</kbd>, você pode escolher em vez disso uma pasta comum com arquivos `.md`: assim outros apps, como o Obsidian, conseguem abri-las. Lá elas não são criptografadas. Na mudança, as fotos e arquivos das notas vão junto, e as notas antigas ficam no local antigo como cópia de reserva.

## Se algo deu errado

- **“As notas não estão disponíveis agora”.** A pasta escolhida não foi encontrada (por exemplo, o pendrive não está conectado) ou está aberta em outro computador. Conecte o disco ou feche o app no outro PC e clique em <kbd>Tentar de novo</kbd>, ou escolha outro local nas configurações.
- **Excluí a coisa errada.** Logo em seguida, pressione <kbd>Desfazer</kbd> na mensagem embaixo, ou abra a <kbd>Lixeira</kbd> no final da árvore e clique em <kbd>Restaurar</kbd>.
- **Alterei uma nota em outro app.** Volte para a janela do Workflowice: as alterações são carregadas sozinhas. Se você tinha edições não salvas naquela nota no momento, aparece uma pergunta no topo: <kbd>Manter a minha</kbd> (seu texto substitui o alterado) ou <kbd>Usar a alterada</kbd> (suas últimas edições são descartadas).
- **O histórico está vazio.** A nota ainda não foi alterada 5 minutos depois de um salvamento anterior. O histórico se preenche sozinho com o tempo.
- **Um arquivo da Entrada não apareceu.** O app espera alguns segundos até o arquivo terminar de ser copiado. Volte à janela de novo daqui a um minuto.
- **Não há modelos.** Clique em <kbd>Criar a pasta “Modelos”</kbd> na janela <kbd>De um modelo</kbd> e coloque ali uma nota pronta, ou use <kbd>Salvar como modelo</kbd> no menu de uma nota.
- **Um link oferece criar uma nota em vez de abrir uma.** A nota para a qual ele aponta foi renomeada ou excluída. Clique no link — o app oferece criar uma nota com esse título — ou corrija o título no link.
