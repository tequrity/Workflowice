# Estadísticas

## Qué es esta página

Un resumen de tu trabajo de un día, una semana, un mes, 90 días o un periodo personalizado. El periodo se cuenta desde el día elegido en el calendario de la derecha. El selector sobre las tarjetas: <kbd>Mi trabajo</kbd> — solo tus tareas del chat y los eventos; <kbd>Agentes</kbd> — el trabajo de los agentes de IA en los canales de Flow, por separado.

## Cómo elegir un periodo o un día

1. Arriba a la derecha: <kbd>Día</kbd> · <kbd>Semana</kbd> · <kbd>Mes</kbd> · <kbd>90 días</kbd> · <kbd>Personalizado</kbd>. Una semana va de lunes a domingo; un mes es un mes natural.
2. Elige cualquier día en el calendario de la derecha: las estadísticas muestran el día, la semana o el mes al que pertenece.
3. Las flechas ‹ › junto al nombre del periodo llevan al periodo anterior y al siguiente.
4. <kbd>Personalizado</kbd>: indica las fechas en los campos «desde … hasta …» (`01/11/2026` o con el botón de calendario del campo), o haz clic en el día de inicio en el calendario y después en el día final con <kbd>Mayús</kbd>. El periodo se resalta en el calendario.

## Cómo leer un solo día

1. Elige <kbd>Día</kbd> y un día en el calendario.
2. «Tareas del día» es una escala de horas: una fila por tarea, las barras muestran cuándo estuvo en marcha y la suma está a la derecha. ✓ — la tarea está terminada. Pasa el ratón por una barra para ver su hora.
3. La tarjeta «Primera y última tarea» muestra cuándo empezó y terminó la jornada.
4. La pestaña <kbd>Agentes</kbd> muestra la misma escala por canal de Flow.

![Un solo día](../../img/stats-day.png)

## Cómo leer el gráfico de tiempo

1. Barras: tiempo de trabajo por día, es decir, el tiempo en que había al menos una tarea en marcha.
2. La línea del segundo color de acento: la mediana de 7 días, calculada solo sobre los días que trabajaste (los días libres no la arrastran a cero). Su último valor está en su extremo.
3. Pasa el ratón por un día (o llega a él con <kbd>Tab</kbd>): la etiqueta muestra el tiempo de trabajo, la mediana y el tiempo total en tareas de ese día. El tiempo en tareas supera al de trabajo cuando las tareas corrían en paralelo: cada tarea cuenta entera.
4. Debajo, «Actividad por día»: entradas del chat, tareas iniciadas y terminadas; pasa el ratón por un día para ver sus cifras.

## Cómo leer las estadísticas de agentes

1. Pulsa <kbd>Agentes</kbd> sobre las tarjetas: la elección se recuerda.
2. Tarjetas: tiempo total de agentes, cuántos días trabajaron, commits y gasto del periodo (una estimación según los precios de <kbd>Ajustes → Flow</kbd>).
3. El gráfico: tiempo activo de agentes por día; pasa el ratón por un día para ver qué canales trabajaron.
4. La tabla: cada canal con su tiempo, días, commits y gasto.

## Si algo salió mal

- **El gráfico de tiempo está vacío.** En el periodo no se midió tiempo: inicia un temporizador ▶ bajo una entrada del chat.
- **Un guion en la columna «Gasto».** El canal está cerrado (su registro de gasto ya no existe) o el agente no es Claude Code.
- **Un «*» junto al coste o «≥» delante del total.** «*»: hay varios canales abiertos en una misma carpeta y comparten el registro de gasto de Claude Code (la carpeta cuenta una sola vez en el total). «≥»: no todo está en el total: algunos canales están cerrados o un modelo no tiene precio en <kbd>Ajustes → Flow</kbd>; pasa el ratón por la tarjeta para ver qué.
- **La escala del día está vacía.** Ese día no se midió tiempo: elige otro día en el calendario o pulsa ‹.
