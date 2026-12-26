# Flow

## Qué es esta página

Aquí trabajan los agentes de IA: Claude Code, OpenCode, Gemini CLI, Codex o cualquier comando propio. Cada **canal** es un agente en un terminal real que funciona en una carpeta de proyecto. A la izquierda está la tarjeta «Canales»; en el centro, el terminal del canal elegido con su nombre y su carpeta encima. A la derecha, las métricas del agente («Tokens», «Semana», «Controles») y debajo tu carpeta «Proyectos» con su propio desplazamiento.

## Qué puedes hacer aquí

- hablar con el agente en una ventana de chat con el estilo de la app, o cambiar a su terminal (<kbd>Chat</kbd> / <kbd>Terminal</kbd> encima del agente);
- iniciar un agente en una carpeta de proyecto con ▶ y detenerlo con ■;
- tener varios canales en marcha y cambiar entre ellos con <kbd>Ctrl+1</kbd>…<kbd>Ctrl+9</kbd>;
- cerrar un canal con su cruz, con clic central o con el menú del clic derecho; cambiar el nombre de un canal;
- abrir terminales normales (el icono de terminal de la tarjeta «Canales» o clic central en un hueco vacío de la lista de canales);
- ver a la derecha cuántos tokens usó el agente hoy, en 7 o en 30 días, qué parte de su entrada salió de caché (el anillo) y cómo fue el trabajo día a día;
- ver dónde escribió algo un agente mientras estabas en otro sitio (punto azul) y dónde **te espera** (punto amarillo + notificación);
- ver el estado de git de cada proyecto: archivos sin commit y, por separado para cada servidor (GitHub, Forgejo…), si todo está enviado;
- crear carpetas y notas `.md` en la carpeta de proyectos, cambiarles el nombre o moverlas a la papelera;
- empezar una sesión nueva con el agente, reanudar cualquiera anterior o compactar una conversación larga — en el menú del canal ⋯;
- pegar en la conversación una captura de pantalla, un vídeo o cualquier archivo — <kbd>Ctrl+V</kbd> o arrastrarlo a la ventana del agente;
- llevar una conversación de un agente a otro, también desde ChatGPT, Claude.ai o Gemini;
- abrir archivos `.md` (un plan, `README.md`, `PLAN.md`) en el editor aquí mismo.

## Cómo empezar a trabajar en un proyecto

1. A la derecha, pulsa <kbd>Elegir carpeta de proyectos</kbd> y elige la carpeta con tus proyectos (una sola vez; cámbiala en Ajustes → Flow).
2. Pulsa ▶ <kbd>Iniciar</kbd> junto a un proyecto. Aparece un canal con el nombre de la carpeta y el agente se inicia en él.
3. Habla con el agente en el terminal como siempre. Si ya hablaste con Claude en esta carpeta, la conversación continúa.
4. Para detener el agente, pulsa ■ <kbd>Detener</kbd> junto al proyecto o arriba del canal. Todo lo que el agente inició (servidores de desarrollo, comandos en segundo plano) termina con él, en Linux y en Windows. La pantalla se queda hasta que vuelvas a iniciar el canal.

## Cómo cerrar un canal

1. Pasa el ratón sobre un canal de la lista de la izquierda: en lugar de su número aparece una cruz.
2. Haz clic en la cruz. O haz clic central en el canal, o clic derecho → <kbd>Cerrar</kbd>.
3. Si hay algo en marcha en el canal, la app pregunta primero: pulsa <kbd>Detener y cerrar</kbd>. El agente o el terminal se detiene y el canal desaparece de la lista.

La conversación del agente no se pierde: ▶ junto al proyecto de la derecha abre un canal nuevo y Claude continúa la misma conversación.

Con clic derecho en un canal también puedes <kbd>Cambiar nombre</kbd>, <kbd>Detener</kbd> o <kbd>Iniciar</kbd> y abrir <kbd>Ajustes del canal</kbd>.

![Menú del canal](../../img/flow-channel-menu.png)

## Cómo abrir un terminal normal

1. En la tarjeta «Canales» pulsa el icono de terminal junto a <kbd>+</kbd>. O haz clic central en un hueco vacío de la lista de canales.
2. En la lista aparece «Terminal 1» (luego 2, 3…), ya abierto en tu carpeta personal.
3. Es tu shell habitual con tu configuración: zsh lee `~/.zshrc`, bash sus propios archivos, igual que el terminal del sistema.
4. Cámbiale el nombre con clic derecho → <kbd>Cambiar nombre</kbd>. Ciérralo como cualquier canal (cruz, clic central, menú).

El terminal funciona en tmux, como los agentes: cerrar la app no lo detiene. El tiempo en un terminal no cuenta como trabajo de agentes.

![Terminal en Flow](../../img/flow-terminal.png)

## Cómo crear un canal tú mismo

1. En la tarjeta «Canales» pulsa <kbd>+</kbd> (<kbd>Nuevo canal</kbd>).
2. Escribe un nombre, pulsa <kbd>Elegir carpeta</kbd> y elige un agente.
3. Para <kbd>Comando propio</kbd>, escribe un comando (por ejemplo, `npm run dev`) o déjalo vacío para un terminal normal.
4. Pulsa <kbd>Guardar</kbd> y después <kbd>Iniciar</kbd>.

Cambia un canal con ⚙ en su parte superior o con doble clic en la lista. Arrastra los canales para reordenarlos: una línea azul muestra dónde caerá el canal.

## Cómo trabajar con los archivos del proyecto

1. Haz clic en una carpeta a la derecha para expandirla.
2. Clic derecho o <kbd>⋯</kbd>: <kbd>Nueva carpeta</kbd>, <kbd>Nueva nota .md</kbd>, <kbd>Cambiar nombre</kbd>, <kbd>Mover a la papelera</kbd>.
3. Haz clic en un archivo `.md` para abrirlo en el centro; se guarda solo. Vuelve con <kbd>Volver al terminal</kbd>.

## Cómo ver qué está enviado

Las marcas de git están bajo el nombre del canal y en la cabecera del terminal. Pasa el ratón por encima para ver los detalles.

- <kbd>✎3</kbd> — 3 archivos cambiados o añadidos sin commit;
- <kbd>origin ✓</kbd> — el servidor `origin` lo tiene todo;
- <kbd>forgejo ↑2</kbd> — 2 commits aún sin enviar a `forgejo`; «etiqueta» — una etiqueta (p. ej., una versión nueva) sin enviar;
- <kbd>origin ↓</kbd> — el servidor tiene commits más nuevos que tú;
- <kbd>forgejo ⚠</kbd> (discontinua) — el servidor no respondió en 10 segundos (apagado o sin red).

El proyecto de la derecha tiene una sola marca: la más importante de estas. Los servidores se comprueban cada 5 minutos, al volver a la ventana, cuando termina un agente y con el botón ↻ junto a las marcas. La app solo lee el estado de los servidores y nunca cambia tus repositorios.

## Cómo hablar con el agente en el chat

Los canales de Claude Code, Codex, Gemini CLI y OpenCode se abren como un chat: tus mensajes a la derecha, las respuestas del agente como texto y lo que hizo (leer, cambiar, ejecutar) como líneas cortas. Haz clic en una línea para ver el cambio en el archivo o la salida del comando.

1. Escribe un mensaje abajo y pulsa <kbd>Enter</kbd> (<kbd>Shift+Enter</kbd> para una línea nueva).
2. Un archivo: el clip, <kbd>Ctrl+V</kbd> o arrástralo al chat.
3. Mientras el agente trabaja, encima del cuadro se ve lo que está haciendo; <kbd>Detener la respuesta</kbd> lo interrumpe.
4. Cuando el agente pide permiso u ofrece elegir, aparece la tarjeta <kbd>El agente te está esperando</kbd> con su pantalla y botones de teclas (1, 2, 3, flechas, <kbd>Enter</kbd>, <kbd>Esc</kbd>). Para cualquier otra cosa, <kbd>Abrir el terminal</kbd>.
5. El selector <kbd>Chat</kbd> / <kbd>Terminal</kbd> encima del agente muestra el mismo agente y la misma conversación; la app recuerda la elección de cada canal.

![Chat con un agente](../../img/flow-chat.png)

El agente trabaja igual que en el terminal, con tu cuenta y sus propios ajustes: el chat lee el registro de la conversación que guarda el propio agente y escribe tus mensajes en su terminal.

![El agente te está esperando](../../img/flow-chat-waiting.png)

## Cuando un agente te espera

Si un agente terminó o pide permiso mientras estás en otro canal, página o ventana, el punto del canal se vuelve amarillo, suena un sonido, aparece una notificación del sistema y la app parpadea en la barra de tareas. La marca desaparece en cuanto abres el canal.

- Desactiva las notificaciones en Ajustes → Flow; elige el sonido en Ajustes → Notificaciones (<kbd>Sin sonido</kbd> para quitarlo).
- La app considera que un agente espera cuando hace sonar la campana del terminal, o cuando trabajó y luego se quedó en silencio 10 segundos.

El número de agentes que te esperan se ve también desde otras páginas: un número amarillo junto a <kbd>Flow</kbd> en el menú izquierdo. Un punto rojo ahí significa que un agente terminó con error y aún no has abierto el canal.

Los agentes funcionan en tmux (si está instalado): cierra la ventana o bloquea el perfil y el agente sigue trabajando; al volver a abrir la app, el canal se une a la misma sesión. Recargar la ventana (<kbd>F5</kbd>) tampoco interrumpe a los agentes.

Después de apagar el equipo (o de un corte de luz), o sin tmux tras cerrar la app, los canales que estaban en marcha se vuelven a iniciar solos en cuanto entras y continúan su conversación. Los canales que detuviste con <kbd>Detener</kbd>, o cuyo agente terminó solo (p. ej., `/exit`), no se restauran. Desactívalo en «Ajustes → Flow → Restaurar agentes tras reiniciar».

## Cómo trabajar con los agentes de otro ordenador

Flow en el teléfono o en otro PC muestra los canales de tu ordenador: los mismos agentes y las mismas conversaciones, no una copia. Los agentes funcionan en ese ordenador.

1. En el PC con los agentes: Ajustes → **Acceso a Flow** → activa el acceso → <kbd>Conectar un dispositivo</kbd>.
2. En el teléfono o en el otro PC: <kbd>Flow</kbd> → <kbd>Añadir ordenador</kbd>. Con el teléfono escanea el código; en un PC introduce la dirección y el código.
3. Compara las cuatro palabras en ambas pantallas. Si son iguales, elige en el PC el nivel de acceso y pulsa <kbd>Las palabras coinciden, permitir</kbd>. Si son distintas, cancela.
4. En el teléfono confirma que eres tú con la huella o el bloqueo de pantalla. Vuelve a preguntar tras 15 minutos sin actividad y al menos una vez cada 8 horas.
5. Elige un canal. En el teléfono van primero los que te esperan; <kbd>Sí</kbd>, <kbd>No</kbd>, <kbd>Esc</kbd> y <kbd>Ctrl+C</kbd> están sobre el campo, y el terminal y los archivos, arriba. En un PC los canales de otros ordenadores están debajo de los tuyos, y un marco color ciruela recuerda adónde van tus palabras.

![Un canal de otro ordenador en un PC](../../img/flow-remote.png)

![Flow en el teléfono](../../img/phone-flow.png)

Conviene saber:

- Ambos dispositivos deben estar en la misma red o en tu VPN. No hay acceso por internet sin VPN.
- Después de reiniciar ese PC, alguien tiene que abrir el perfil en él.
- Mientras el agente pregunta algo, el campo de mensaje está bloqueado para que un mensaje no se convierta en una respuesta accidental.
- Si el agente deja elegir varias opciones, los números solo las marcan. Cuando esté todo marcado, pulsa <kbd>Enviar la selección</kbd>.
- Los archivos que adjuntas se envían a ese ordenador.
- Los avisos de que un agente espera llegan solo mientras la aplicación está abierta.
- Con el nivel «Solo ver» puedes mirar, pero no escribir.

## Cómo elegir si Claude Code pide permiso

Normalmente Claude Code pregunta en el terminal antes de ejecutar un comando o cambiar un archivo (sus propios ajustes deciden cuándo). En un perfil nuevo la app lo deja así. Para que trabaje sin preguntar:

1. Abre <kbd>Ajustes</kbd> → <kbd>Agentes</kbd> y activa <kbd>Permitir que Claude Code trabaje sin pedir permiso</kbd> en la tarjeta de Claude Code.
2. Detén el canal e inícialo de nuevo.

**Cuidado:** Claude Code se inicia entonces con `--dangerously-skip-permissions`. Ejecuta cualquier comando y cambia o borra cualquier archivo al que tenga acceso tu cuenta, sin preguntar antes. El texto que lee en un proyecto o en una página web también puede influir en lo que hace.

Los demás agentes se inician sin opciones de este tipo y siguen sus propios ajustes.

## Cómo trabajar con tu agente propio

El agente propio trabaja con un modelo en tu ordenador o servidor (cómo iniciarlo: [Ajustes](Settings.md#cómo-ejecutar-tu-agente-propio-con-tu-propio-modelo)). En lugar de un terminal, el canal muestra una conversación que dibuja la propia app.

![Agente propio en Flow](../../img/flow-local.png)

1. Crea un canal (o abre ⚙ de uno existente) y elige el agente <kbd>Agente propio</kbd>.
2. Escribe la tarea y pulsa <kbd>Enter</kbd> (<kbd>Shift+Enter</kbd> empieza una línea nueva).
3. El agente lista, lee y busca por su cuenta los archivos de la carpeta del canal; cada acción aparece debajo de la respuesta: haz clic en ella para ver el resultado.
4. Antes de cambiar un archivo, el agente muestra los cambios (en rojo, lo que quita; en verde, lo que añade), y antes de ejecutar un comando, el comando. Pulsa <kbd>Permitir</kbd> o <kbd>Rechazar</kbd>, o permite esas acciones durante el resto de la conversación.
5. <kbd>Detener</kbd> interrumpe la respuesta actual. <kbd>Nueva conversación</kbd> empieza desde cero, y las anteriores quedan en la lista encima de la conversación: elige una para volver a ella. La papelera de al lado elimina la conversación abierta.

El agente no sale de la carpeta del canal. Abajo ves cuánta memoria de la conversación se usa y a qué velocidad escribe el modelo. Cuando la memoria se agota, las partes más antiguas de la conversación se acortan solas. Las conversaciones se guardan cifradas en el perfil.

Las conversaciones pertenecen al proyecto, no al canal: aparecen en todos los canales de la misma carpeta y, con la sincronización de conversaciones activada, también en el canal de este proyecto en tu otro ordenador ([cómo activarla](Settings.md#cómo-sincronizar-las-conversaciones-del-agente-propio-entre-tus-ordenadores)). El proyecto se reconoce por el repositorio git (su dirección `origin`) o, sin git, por el nombre de la carpeta. Si en el otro ordenador la carpeta se llama distinto, escribe el mismo <kbd>Proyecto de las conversaciones</kbd> en el ⚙ del canal en ambos. Una conversación que se continúa en dos ordenadores mientras no podían verse se convierte en dos: la segunda se marca como «rama de otro ordenador».

## Cómo pegar un comando listo

1. En la cabecera del canal haz clic en <kbd>Comandos</kbd>.
2. Elige un comando: el texto va al terminal del agente (y se envía enseguida si así está configurado).
3. Tus propios comandos: <kbd>Editar comandos…</kbd> en el mismo menú (abre «Ajustes → Flow»).

## Cómo empezar una sesión nueva o reanudar una anterior

Las conversaciones largas desgastan a los agentes: se confunden y se inventan cosas más a menudo. Entonces es mejor empezar una sesión nueva; la anterior no se pierde.

1. Haz clic en ⋯ junto al nombre del canal (o clic derecho en el canal).
2. Elige <kbd>Nueva sesión</kbd>: el agente se reinicia con una conversación limpia. Si está trabajando en ese momento, la app pregunta primero.
3. Para volver a una anterior: <kbd>Reanudar una sesión…</kbd>. La lista muestra de cada una el título (las primeras palabras de la conversación), cuándo fue y cuánto ocupa. Haz clic en la que necesites.
4. Si no quieres perder la conversación pero el agente ya empieza a desviarse: <kbd>Compactar la conversación</kbd>. El agente se resume a sí mismo lo que ha pasado.

Cuando una conversación se alarga, aparece sobre el terminal una barra discreta con los mismos botones; ocúltala con ✕.

![Elegir una sesión](../../img/flow-session-menu.png)

En el mismo menú están <kbd>Copiar el ID de la sesión</kbd> (para abrir esta conversación en un terminal normal), <kbd>Abrir la carpeta del proyecto</kbd> y <kbd>Duplicar el canal</kbd>: un segundo agente en la misma carpeta.

## Cómo pegar una captura de pantalla, un vídeo o cualquier archivo

1. Copia una captura de pantalla (o un archivo en el gestor de archivos).
2. Haz clic en el terminal del agente y pulsa <kbd>Ctrl+V</kbd>, o simplemente arrastra el archivo a la ventana del agente.
3. La ruta del archivo aparece en la línea de entrada del agente: añade qué hacer con él y envía.

Vale cualquier archivo: HTML, CSS, una hoja de cálculo, un PDF, un archivo comprimido. El agente lo lee por su cuenta. De un vídeo la app saca además 8 fotogramas: los agentes pueden ver imágenes, pero no vídeo. Los archivos pegados se guardan en la carpeta propia de la app y se borran solos a los 7 días.

## Cómo llevar una conversación a otro agente

1. En el menú del canal ⋯ elige <kbd>Exportar la conversación…</kbd>, haz clic en la conversación y elige una carpeta. Allí aparece una carpeta con la conversación: `conversation.md` (toda la conversación en texto), `media/` (imágenes, sonido, vídeo) y `original/` (el archivo propio del agente).
2. En el canal de otro agente: <kbd>Importar una conversación…</kbd> y elige `conversation.md` de esa carpeta. El agente recibe la conversación y sigue desde ahí.
3. Si la importas en el mismo agente (por ejemplo, en otro ordenador), la conversación se restaura tal como estaba.

**Desde ChatGPT, Claude.ai o Gemini.** Primero descarga tus datos en el propio servicio:

- ChatGPT — «Configuración → Controles de datos → Exportar datos», el archivo llega por correo;
- Claude.ai — «Configuración → Privacidad → Exportar datos»;
- Gemini — [Google Takeout](https://takeout.google.com), solo «Mi actividad» → «Aplicaciones de Gemini» (JSON es más fiable que HTML).

Después, en un canal: <kbd>Importar una conversación…</kbd>, elige el `.zip` descargado y haz clic en la conversación de la lista.

Qué se traspasa: ChatGPT — texto, imágenes y sonido; Claude.ai — texto y el contenido de los documentos adjuntos (su archivo no trae imágenes, solo sus nombres); Gemini — peticiones, respuestas y archivos adjuntos. Gemini guarda peticiones sueltas en lugar de conversaciones: la app las agrupa por el enlace de la conversación y, donde no lo hay, por la hora (una pausa de más de 30 minutos empieza una conversación nueva).

> Una exportación son archivos normales sin cifrar. Antes de pasárselos a alguien, comprueba que no contengan contraseñas ni claves.

## Cómo abrir un terminal junto al agente

1. El agente tiene que funcionar en tmux. En la cabecera del canal haz clic en el botón de dividir.
2. Elige <kbd>Terminal a la derecha</kbd> o <kbd>Terminal abajo</kbd>: se abre un shell en la carpeta del proyecto.
3. Cambia entre las partes con el ratón. Ciérralo con `exit`; el agente sigue trabajando.

## Cómo ver qué cambió el agente

1. En la cabecera del canal haz clic en <kbd>Cambios</kbd>.
2. Arriba, el commit desde el que se cuentan los cambios y cuántos commits hizo el agente; debajo, los archivos (`+` líneas añadidas, `−` quitadas, «nuevo» — aún no está en git).
3. Haz clic en un archivo para expandir o contraer sus cambios. Cierra con ✕.

![Cambios de esta sesión](../../img/flow-diff.png)

El punto de partida es el estado de la carpeta cuando el agente se inició por última vez. Es solo para ver: no se revierte nada.

## Cuánto cuesta un agente

De un vistazo, a la derecha y sin clics: la tarjeta «Tokens» muestra los tokens nuevos (lo que el agente leyó por primera vez y escribió), la salida, cuánto se releyó de caché y el importe del periodo elegido en «Controles» (<kbd>Hoy</kbd>, <kbd>7 días</kbd>, <kbd>30 días</kbd>); el anillo muestra qué parte de la entrada leyó el agente de caché (cuanto más, más barato). Lo releído de caché es la conversación entera que el agente vuelve a leer antes de cada respuesta: llega fácilmente a decenas de millones al día, pero cuesta diez veces menos, así que no se suma a los tokens. «Semana» muestra los tokens nuevos de cada uno de los últimos 7 días; la barra de hoy es la última. Las cifras se actualizan cada dos minutos.

En detalle:

1. En la tarjeta «Controles» de la derecha haz clic en <kbd>Gastos</kbd>.
2. Elige un periodo: <kbd>Hoy</kbd>, <kbd>7 días</kbd> o <kbd>30 días</kbd>.
3. Ves el total, los tokens por día y por modelo. Los precios de los modelos se cambian en «Ajustes → Flow → Precios de modelos».

![Gastos de agentes](../../img/flow-costs.png)

De momento los gastos solo se cuentan para Claude Code. Con suscripción Pro/Max los tokens no se cobran: es una estimación con precios de API.

## Cómo encontrar algo en las conversaciones con agentes

1. Haz clic en el campo <kbd>Buscar en conversaciones</kbd> de la tarjeta superior o pulsa <kbd>Ctrl+Mayús+F</kbd> (funciona también en el terminal).
2. Escribe una palabra o frase, desde 2 caracteres. Da igual mayúsculas o minúsculas.
3. La lista muestra quién lo dijo (<kbd>Tú</kbd> o <kbd>Agente</kbd>), el proyecto y la hora. Elige una fila con ↑↓ y pulsa <kbd>Enter</kbd> (o haz clic).
4. La conversación se abre en el centro en el lugar encontrado, con las coincidencias resaltadas. Cierra con ✕.

![Buscar en conversaciones](../../img/flow-search.png)

Busca en todas las conversaciones con Claude Code de este equipo, aunque los registros de conversaciones estén desactivados. La primera búsqueda puede tardar un segundo.

## Cómo se cuenta el tiempo de trabajo del agente

Mientras un agente trabaja o le escribes, el chat muestra en marcha el temporizador de la tarea «canal · agente». Si el agente y tú estáis en silencio más de 5 minutos, el temporizador se detiene en la última acción y vuelve a iniciarse cuando sigue el trabajo. Una tarea por canal y por día.

- Este tiempo no aparece en el informe, que trata de tu propio trabajo. El tiempo, los commits y el gasto de cada canal están en <kbd>Estadísticas</kbd> → <kbd>Agentes</kbd>.
- ¿No quieres contar este canal hoy? Haz clic en «Terminar» en su tarea del chat.
- Para desactivarlo del todo: «Ajustes → Flow → Medir el tiempo de trabajo de los agentes».

## Cómo copiar una respuesta larga del agente

La selección en el propio terminal no va más allá de la pantalla visible, por eso la salida larga se copiaba solo en parte. Para tomarla entera:

1. Pulse <kbd>Texto del canal</kbd> (el icono de copiar sobre el terminal).
2. Se abre una ventana con todo el historial del canal como texto plano, desplazada hasta abajo — a lo más reciente.
3. Seleccione con el ratón lo que necesite (puede desplazarse mientras selecciona) — se copia al instante; o pulse <kbd>Copiar todo</kbd>.
4. <kbd>Esc</kbd> o <kbd>Cerrar</kbd> — de vuelta al terminal.

Las líneas largas de este texto no están cortadas por el ancho de la pantalla, y las tablas del agente se convierten en tablas de verdad al pegarlas en el chat.

## Teclas en el terminal

- <kbd>Ctrl+C</kbd> funciona como en cualquier terminal: interrumpe al agente;
- <kbd>Ctrl+Mayús+C</kbd> copia la selección, <kbd>Ctrl+V</kbd> o <kbd>Ctrl+Mayús+V</kbd> pega;
- el botón central del ratón pega lo último que seleccionaste (aquí o en otra app), una vez; el botón derecho no pega nada en el terminal;
- <kbd>Ctrl+1</kbd>…<kbd>Ctrl+9</kbd> cambian de canal, <kbd>F1</kbd> abre esta ayuda.
- Desplazar la salida: rueda del ratón o <kbd>PageUp</kbd> / <kbd>Mayús+PageUp</kbd>; <kbd>PageDown</kbd> o <kbd>q</kbd> te devuelve abajo. En Claude Code y otros programas de pantalla completa que gestionan el ratón por sí mismos, desplaza el propio programa.
- Si empiezas a escribir con el historial desplazado hacia arriba, el terminal salta abajo y el texto va al programa.
- <kbd>Comandos</kbd>, <kbd>Cambios</kbd> y <kbd>Gastos</kbd> solo existen en los canales de agentes, no en un terminal normal.

## Si algo salió mal

- **Claude Code se ve oscuro en el tema claro** (tus mensajes aparecen como una barra gris oscura). La app inicia Claude Code con el mismo tema que el suyo —claro u oscuro— conservando tu variante (por ejemplo, la apta para daltónicos). El agente toma el tema al iniciarse, así que si se inició con otro tema (antes de una actualización o de un cambio de tema), sobre el terminal aparece una barra con <kbd>Reiniciar</kbd>: púlsalo; la conversación continúa.

- **En una conversación con un agente aparecieron palabras que no enviaste** (por ejemplo, nombres de botones de otra página). Un pegado llega al agente solo justo después de que pulses en el terminal: clic central, <kbd>Ctrl+V</kbd>, <kbd>Ctrl+Mayús+V</kbd> o <kbd>Mayús+Insert</kbd>. Si aun así aparecen esas palabras, cuenta qué hiciste justo antes y envía el registro (<kbd>Ajustes</kbd> → <kbd>Acerca de</kbd> → <kbd>Abrir la carpeta de registros</kbd>): muestra cuándo y de dónde vino el pegado (sin el texto en sí).

- **Git dice «Another git process seems to be running… index.lock».** Si ahora no hay ningún git en marcha, borra `.git/index.lock` en la carpeta del proyecto y vuelve a intentarlo.
- **El canal terminó enseguida (punto rojo).** Lee el terminal. Normalmente el agente no está instalado o no tiene sesión iniciada: vuelve a iniciarlo en el canal e inicia sesión como pida el agente.
- **«No se pudo iniciar…».** Falta el programa del agente. Instálalo o elige otro agente en ⚙.
- **«La carpeta de proyectos no está disponible».** El disco con tus proyectos no está conectado. Conéctalo y pulsa ↻ <kbd>Actualizar</kbd>.
- **No se ven los archivos nuevos.** La lista se actualiza al volver a la ventana de la app o con ↻.
- **El agente se cerró al instante y luego se volvió a iniciar.** Es lo esperado: en esta carpeta no había conversación que continuar, así que la app inició el agente con una nueva.
- **Falta el agente o no tiene sesión iniciada.** Mira Ajustes → Agentes: muestra el estado de cada agente y tiene un botón <kbd>Instalar</kbd>.
- **⚠ junto a un servidor que funciona.** El servidor pide una contraseña o clave que la app no puede escribir. Comprueba que `git push` funciona en un terminal sin contraseña (p. ej., con una clave SSH).
- **Llega «El agente te espera» mientras el agente aún trabaja.** El agente no imprimió nada durante un rato (p. ej., esperando a la red). Es raro; las notificaciones se pueden desactivar en los ajustes.
- **Los agentes se detuvieron solos.** Sin tmux se detienen al bloquearse el perfil o cerrarse la app; al entrar vuelven a iniciarse solos y continúan la conversación (salvo que «Restaurar agentes tras reiniciar» esté desactivado). Para mantenerlos en marcha, instala el paquete `tmux` y revisa el interruptor en «Ajustes → Flow».
- **No puedo seleccionar texto con el ratón.** En tmux el ratón desplaza y cambia de panel; mantén <kbd>Mayús</kbd> al seleccionar.
- **No hay botón de dividir.** El agente funciona sin tmux. Activa tmux en los ajustes y vuelve a iniciar el canal.
- **«La carpeta del canal no está en git» en los cambios.** Los cambios solo se muestran en carpetas con git.
- **«El modelo no está en marcha» en un canal con agente propio.** Pulsa <kbd>Iniciar</kbd> en esa franja o en «Ajustes → Agente propio».
- **El agente propio dice «No hay suficiente memoria de vídeo o RAM».** Reduce la memoria de la conversación en «Ajustes → Agente propio» o elige un modelo más pequeño (por ejemplo, Q3 en lugar de Q4).
- **El agente propio responde muy despacio.** El modelo no cabe en la tarjeta gráfica y en parte funciona en el procesador. Reduce la memoria de la conversación, cierra otros programas que usen la tarjeta gráfica o elige un modelo más pequeño.
- **La búsqueda no encuentra nada.** De momento solo se busca en las conversaciones con Claude Code. Comprueba que la palabra está escrita como en la conversación.
- **El temporizador del agente corre aunque no estoy trabajando.** El agente está imprimiendo algo (p. ej., una compilación larga): ese es su trabajo. Detén el agente ■ o desactiva la medición en los ajustes.
- **El chat dice «No se pudo leer la conversación de este agente».** El agente cambió la forma de guardar las conversaciones. Cambia a <kbd>Terminal</kbd>: allí todo funciona.
- **El chat no muestra una respuesta que sí está en el terminal.** Algunos agentes escriben la respuesta solo al final de un paso; espera unos segundos. Si varios canales con el mismo agente trabajan en una carpeta, el chat muestra la conversación más reciente; elige la que quieras en el menú ⋯ → <kbd>Reanudar una sesión…</kbd>.
- **«Reanudar una sesión…» muestra una lista vacía.** Todavía no hubo conversaciones con este agente en esta carpeta, o el agente cambió la forma de guardar las sesiones. «Nueva sesión» y «Continuar la última» funcionan igualmente.
- **Una captura de pantalla no se pega.** Haz clic primero en el terminal del agente. Si en el portapapeles hay una imagen pero no se pega nada, guarda la captura como archivo y arrástrala a la ventana.
- **Un vídeo llegó sin fotogramas.** Al sistema le falta un códec para ese formato. El agente recibió igualmente la ruta del vídeo; conviértelo a MP4 o WebM si necesitas los fotogramas.
- **«No es un archivo de exportación…».** Elige el `.zip` que envió el servicio, sin descomprimirlo. Para Gemini, el Takeout debe incluir «Mi actividad».
- **«No se pudieron leer las conversaciones del archivo…».** El servicio cambió su formato de exportación. Avísalo en Issues en GitHub; mientras tanto puedes importar la conversación como texto: guárdala como archivo `.md` y elígela en <kbd>Importar una conversación…</kbd>.
- **«sin precio» en los gastos.** El modelo no está en la tabla de precios: añádelo en «Ajustes → Flow → Precios de modelos».
- **El ordenador está apagado o fuera de la red.** Comprueba que esté encendido y con el perfil abierto, que ambos dispositivos estén en la misma red o VPN y que su cortafuegos deje pasar el puerto (UDP) indicado en Ajustes → Acceso a Flow.
- **«Sí» y «No» no funcionan.** La aplicación no reconoció las opciones y no adivina. Elige con las teclas bajo la pregunta o abre el terminal.
