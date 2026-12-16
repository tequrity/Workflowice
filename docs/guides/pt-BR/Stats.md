# Estatísticas

## O que é esta página

Uma visão geral do seu trabalho em um dia, semana, mês, 90 dias ou em um período personalizado. O período é contado a partir do dia selecionado no calendário à direita. A chave acima dos cartões: <kbd>Meu trabalho</kbd> — só as suas tarefas do chat e os eventos; <kbd>Agentes</kbd> — o trabalho dos agentes de IA nos canais do Flow, separadamente.

## Como escolher um período ou um dia

1. No canto superior direito — <kbd>Dia</kbd> · <kbd>Semana</kbd> · <kbd>Mês</kbd> · <kbd>90 dias</kbd> · <kbd>Personalizado</kbd>. A semana vai de segunda a domingo; o mês é o mês do calendário.
2. Escolha qualquer dia no calendário à direita — as estatísticas mostram o dia, a semana ou o mês a que ele pertence.
3. As setas ‹ › ao lado do nome do período vão para o período anterior e o próximo.
4. <kbd>Personalizado</kbd> — defina as datas nos campos “de … até …” (`01/11/2026` ou com o botão de calendário no campo), ou clique no dia inicial no calendário e depois no dia final com <kbd>Shift</kbd>. O período fica destacado no calendário.

## Como ler um único dia

1. Escolha <kbd>Dia</kbd> e um dia no calendário.
2. “Tarefas do dia” é uma escala de horas: uma linha por tarefa, as barras mostram quando ela correu, e a soma fica à direita. ✓ — a tarefa foi concluída. Passe o mouse sobre uma barra para ver o horário dela.
3. O cartão “Primeira e última tarefa” mostra quando o dia de trabalho começou e terminou.
4. A aba <kbd>Agentes</kbd> mostra a mesma escala por canal do Flow.

![Um único dia](../../img/stats-day.png)

## Como ler o gráfico de tempo

1. Barras — tempo de trabalho por dia: o tempo em que pelo menos uma tarefa estava correndo.
2. A linha na segunda cor de destaque — a mediana de 7 dias, contada só sobre os dias em que você trabalhou (dias de folga não a puxam para zero). O valor mais recente fica no final dela.
3. Passe o mouse sobre um dia (ou chegue até ele com <kbd>Tab</kbd>) — a dica mostra o tempo de trabalho, a mediana e o tempo total em tarefas naquele dia. O tempo em tarefas passa do tempo de trabalho quando as tarefas correram em paralelo: cada tarefa conta por inteiro.
4. Abaixo — “Atividade por dia”: entradas do chat, tarefas iniciadas e concluídas; passe o mouse sobre um dia para ver os números dele.

## Como ler as estatísticas dos agentes

1. Pressione <kbd>Agentes</kbd> acima dos cartões — a escolha é lembrada.
2. Cartões: tempo total dos agentes, em quantos dias eles trabalharam, commits e gastos no período (uma estimativa pelos preços em <kbd>Configurações → Flow</kbd>).
3. O gráfico — o tempo ativo dos agentes por dia; passe o mouse sobre um dia para ver quais canais trabalharam.
4. A tabela — cada canal: tempo, dias, commits, gastos.

## Se algo deu errado

- **O gráfico de tempo está vazio.** Nenhum tempo foi registrado no período — inicie um cronômetro ▶ abaixo de uma entrada do chat.
- **Um traço na coluna “Gastos”.** O canal está fechado (o registro de gastos dele não existe mais) ou o agente não é o Claude Code.
- **Um “*” ao lado do custo ou “≥” antes do total.** “*” — vários canais estão abertos na mesma pasta e compartilham o registro de gastos do Claude Code (a pasta conta uma vez no total). “≥” — nem tudo está no total: alguns canais estão fechados ou um modelo não tem preço em <kbd>Configurações → Flow</kbd>; passe o mouse sobre o cartão para ver o quê.
- **A escala do dia está vazia.** Nenhum tempo foi registrado naquele dia — escolha outro dia no calendário ou pressione ‹.
