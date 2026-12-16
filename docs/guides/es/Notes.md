# Notas

## Qué es esta página

Tu cuaderno: datos bancarios, instrucciones, pistas de contraseñas, ideas. Las notas y carpetas forman un árbol de cualquier profundidad, y una nota puede contener sus propias notas anidadas, como en Notion. Todo se guarda solo en cuanto dejas de escribir.

## Qué puedes hacer aquí

- crear carpetas y notas y anidarlas tanto como quieras;
- escribir texto con formato: encabezados, listas, listas de tareas, tablas, código, enlaces;
- añadir fotos, audio, vídeo y otros archivos directamente en el texto, y una portada sobre el título;
- dar un icono a una carpeta o nota: más de 7000 iconos de línea con búsqueda en ucraniano o inglés, o cualquier emoji;
- añadir lo importante a <kbd>Favoritos</kbd>: siempre se queda arriba a la izquierda;
- enlazar notas con `[[Título]]` y ver abajo qué notas enlazan aquí;
- marcar notas con `#etiquetas` y encontrar todas las notas con una etiqueta;
- encontrar rápido una nota por una palabra de su título o texto;
- crear notas a partir de plantillas (actas de reunión, conciliación) con la fecha ya rellenada;
- revisar versiones anteriores de una nota y restaurar la que necesites;
- poner un recordatorio sobre una nota: salta a su hora y abre la nota;
- traer notas desde Obsidian u otra carpeta `.md`, y guardar todas las notas como archivos normales;
- llevar una entrada del chat a las notas con un botón;
- mover a la papelera lo que no necesites y restaurarlo durante 30 días.

## Cómo crear una nota

1. Haz clic en <kbd>Nueva nota</kbd> arriba. Para crearla dentro de una carpeta u otra nota, haz clic derecho en ella y elige <kbd>Nueva nota dentro</kbd>.
2. Escribe un título y pulsa <kbd>Enter</kbd>: el cursor pasa al texto.
3. Escribe. Los botones de formato están en la barra bajo el título. El texto se guarda solo («Guardado» arriba a la derecha).

## Cómo organizar las notas

1. Arrastra una nota con el ratón: sobre otra fila, entra dentro; sobre el borde superior o inferior de una fila, va antes o después.
2. O haz clic derecho (o <kbd>⋯</kbd> en la fila) y elige <kbd>Mover a…</kbd>.
3. El mismo menú tiene <kbd>Cambiar nombre</kbd>, <kbd>Cambiar icono</kbd>, <kbd>Añadir a favoritos</kbd>, <kbd>Duplicar</kbd>, <kbd>Mover a la papelera</kbd>.

## Cómo encontrar una nota

1. Pulsa <kbd>Ctrl+P</kbd> en cualquier página o haz clic en el campo <kbd>Buscar notas</kbd>.
2. Empieza a escribir: las notas que coinciden aparecen justo debajo con un trozo de texto y la carpeta en la que están.
3. Elige una con <kbd>↑</kbd> <kbd>↓</kbd> y pulsa <kbd>Enter</kbd>.

## Cómo añadir una foto, audio, vídeo o archivo

1. Arrastra un archivo al texto de la nota, o haz clic en el clip de la barra sobre el texto y elige archivos. También puedes copiar un archivo en el gestor de archivos o una imagen en el navegador y pegarlo en el texto (<kbd>Ctrl+V</kbd>).
2. Una foto aparece en el texto; el audio y el vídeo llevan un botón de reproducir. Cualquier otro archivo (PDF, hoja de cálculo) se convierte en un enlace: haz clic para abrirlo.
3. Para quitar uno, haz clic en la imagen o el reproductor y pulsa <kbd>Supr</kbd>.

Archivos de hasta 200 MB. En el perfil, los archivos se cifran junto con las notas; en una carpeta normal van a la subcarpeta `assets` y Obsidian los muestra.

## Cómo añadir una portada

1. Arriba de la nota haz clic en <kbd>Portada</kbd> y elige una imagen.
2. La portada se queda fija, así que no puedes moverla sin querer. Para elegir qué parte de la imagen se ve, pasa el ratón por encima, haz clic en <kbd>Reubicar</kbd>, arrastra la imagen arriba o abajo y haz clic en <kbd>Guardar posición</kbd> (o <kbd>Cancelar</kbd>).
3. Ahí también: <kbd>Cambiar</kbd> — otra imagen, <kbd>Quitar</kbd> — sin portada.

## Cómo enlazar notas

1. En el texto de una nota escribe `[[`: aparece una lista de notas.
2. Escribe parte de un título, elige con <kbd>↑</kbd> <kbd>↓</kbd> y pulsa <kbd>Enter</kbd>. Si esa nota aún no existe, elige <kbd>Crear la nota «…»</kbd>.
3. Haz clic en un enlace para ir allí. Un enlace a una nota que no existe ofrece crearla.
4. Abajo de cada nota está <kbd>Enlazan aquí</kbd>: las notas que enlazan a ella.

¿Cambiaste el nombre de una nota? Los enlaces a ella en otras notas se actualizan solos (si solo esta nota tenía el título anterior). Obsidian entiende los mismos enlaces `[[…]]`.

## Cómo etiquetar notas

1. Escribe en el texto `#` y una palabra sin espacios: `#banco`, `#urgente`. Para un subtema usa una barra: `#trabajo/banco`.
2. La etiqueta se resalta. Haz clic en ella: la búsqueda muestra todas las notas con esa etiqueta.
3. O escribe `#` en el campo <kbd>Buscar notas</kbd>: aparecen todas tus etiquetas con el número de notas. `#trabajo` también encuentra `#trabajo/banco`.

## Cómo crear una nota desde una plantilla

1. Haz clic en <kbd>Desde plantilla</kbd> arriba (o en <kbd>Desde plantilla</kbd> del menú de clic derecho de una carpeta: la nota va dentro).
2. Elige una plantilla. Aparece una nota nueva con su texto y su icono.
3. Para convertir una nota tuya en plantilla, haz clic derecho en ella y elige <kbd>Guardar como plantilla</kbd>. Las plantillas son notas normales de la carpeta <kbd>Plantillas</kbd>: edítalas o elimínalas allí.
4. Las plantillas pueden contener `{{date}}`, `{{time}}` y `{{title}}`: se rellenan con la fecha de hoy, la hora y el título. Tu propio formato de fecha: `{{date:DD.MM.YYYY}}`.

![Una nota nueva desde una plantilla](../../img/notes-templates.png)

## Cómo restaurar una versión anterior

1. Abre la nota y haz clic en <kbd>Historial</kbd> arriba a la derecha.
2. A la izquierda están las versiones guardadas con sus fechas; a la derecha, cómo era la nota.
3. Elige una y haz clic en <kbd>Restaurar esta versión</kbd>. El texto actual no se pierde: también va al historial.

Una versión se guarda cuando cambias la nota 5 minutos o más después del guardado anterior, para que escribir sin parar no llene el historial. Se conservan las 100 últimas versiones.

![Historial de la nota](../../img/notes-history.png)

## Cómo ponerte un recordatorio sobre una nota

1. Abre la nota y haz clic en <kbd>Recordar</kbd> arriba a la derecha.
2. Elige el día, la hora y con cuánta antelación avisar, como en cualquier evento. El título es el de la nota; puedes cambiarlo.
3. Cuando salte el recordatorio, haz clic en <kbd>Nota</kbd>: se abre esa misma nota. En el <kbd>Planificador</kbd> y en los eventos del día, un evento así tiene un botón de hoja que también abre la nota.

## Cómo llevar una entrada del chat a las notas

1. En el chat, bajo la entrada, haz clic en el botón de hoja: <kbd>A notas</kbd>.
2. La nota aparece en la carpeta <kbd>Desde el chat</kbd>: su título es la primera línea de la entrada, con los archivos incluidos. La entrada del chat no cambia.

## Cómo cambiar un icono

1. Haz clic en el icono junto al título de la nota (o en <kbd>Cambiar icono</kbd> del menú de clic derecho).
2. En la pestaña <kbd>Iconos</kbd> empieza a escribir una palabra: «dinero», «llamada», «gato»; también funciona en ucraniano. Primero va el conjunto destacado y luego los conjuntos completos Lucide y Tabler; los botones <kbd>Destacados</kbd>, <kbd>Lucide</kbd>, <kbd>Tabler</kbd> dejan solo un conjunto.
3. Para un emoji cambia a la pestaña <kbd>Emoji</kbd>: búsqueda, grupos y tus recientes primero.
4. <kbd>Sin icono</kbd> devuelve la carpeta u hoja simple.

## Cómo traer notas de otra carpeta o guardarlas como archivos

1. Haz clic en <kbd>⋯</kbd> arriba a la derecha.
2. <kbd>Importar desde carpeta…</kbd>: elige una carpeta con archivos `.md` (por ejemplo, una bóveda de Obsidian). Las notas aparecen en una carpeta nueva <kbd>Importación</kbd> con la fecha, con todas las subcarpetas, fotos y archivos. Para ponerlas en una carpeta concreta, haz clic derecho en ella y elige <kbd>Importar aquí…</kbd>. La carpeta elegida no se modifica.
3. <kbd>Exportar a carpeta…</kbd>: todas las notas se guardan como archivos `.md` con fotos y archivos en una carpeta nueva «Workflowice — notas <fecha>» dentro de la que elijas. Estos archivos no están cifrados: guárdalos donde nadie más tenga acceso.
4. <kbd>Abrir la carpeta «Entrada»</kbd> (disponible cuando las notas se guardan en el perfil): deja ahí archivos `.md`, carpetas con ellos o cualquier otro archivo (PDF, fotos). En cuanto abras la pestaña <kbd>Notas</kbd> o vuelvas a la ventana, la app los lleva a la carpeta de notas <kbd>Entrada</kbd>, los cifra y borra los originales.

![Importar, exportar y Entrada](../../img/notes-import.png)

## Dónde se guardan las notas

Por defecto, cifradas en el perfil junto con todo lo demás. En <kbd>Ajustes</kbd> → <kbd>Notas</kbd> puedes elegir en su lugar una carpeta normal con archivos `.md`: así otras apps, como Obsidian, pueden abrirlas. Ahí no están cifradas. Al mover, las fotos y archivos de las notas se mueven con ellas, y las notas antiguas se quedan en el lugar anterior como copia de reserva.

## Si algo salió mal

- **«Las notas no están disponibles ahora».** No se encontró la carpeta elegida (por ejemplo, la memoria USB no está conectada) o está abierta en otro equipo. Conecta el disco o cierra la app en el otro PC y haz clic en <kbd>Reintentar</kbd>, o elige otro lugar en los ajustes.
- **Eliminé lo que no era.** Justo después pulsa <kbd>Deshacer</kbd> en el mensaje de abajo, o abre la <kbd>Papelera</kbd> al final del árbol y haz clic en <kbd>Restaurar</kbd>.
- **Cambié una nota en otra app.** Vuelve a la ventana de Workflowice: los cambios se toman solos. Si en ese momento tenías ediciones sin guardar en esa nota, aparece una pregunta arriba: <kbd>Conservar la mía</kbd> (tu texto sustituye al cambiado) o <kbd>Usar la cambiada</kbd> (se descartan tus últimas ediciones).
- **El historial está vacío.** La nota aún no se ha cambiado 5 minutos después de un guardado anterior. El historial se llena solo con el tiempo.
- **Un archivo de Entrada no apareció.** La app espera unos segundos a que el archivo termine de copiarse. Vuelve a la ventana dentro de un minuto.
- **No hay plantillas.** Haz clic en <kbd>Crear la carpeta «Plantillas»</kbd> en la ventana <kbd>Desde plantilla</kbd> y pon allí una nota ya hecha, o usa <kbd>Guardar como plantilla</kbd> en el menú de una nota.
- **Un enlace ofrece crear una nota en lugar de abrirla.** La nota a la que apunta cambió de nombre o se eliminó. Haz clic en el enlace: la app ofrece crear una nota con ese título; o corrige el título en el enlace.
