# Cambios de APOLO

## 2.3.0 «Deimos»

### Interfaz

- **Interfaz en inglés y español**: todos los textos de la ventana, los avisos, la bandeja y los diálogos tienen traducción al inglés. El idioma se elige en **Apariencia → Idioma / Language** y se guarda en `settings.txt` (`lang=es|en`). Sin elección, sigue el idioma del sistema (español si la configuración regional es `es`, `ca`, `eu` o `gl`; inglés en el resto).

### Todo lo demás

- Igual que la 2.2.3.
- Archivos nuevos para escritorios: `io.github.osiris13345.Apolo.metainfo.xml` (metadatos AppStream), `io.github.osiris13345.Apolo.desktop` con el id de la aplicación y su icono de 512 px.
- README principal en inglés; el texto en español pasa a `README.es.md`.

## 2.2.3 «Deimos»

### Interfaz

- Ventana «Audio» (ecualizador): «Nombre del preajuste…» y «Guardar preajuste» pasan a una fila propia a todo el ancho; el campo ya no se corta.
- El botón ✕ para borrar un preajuste propio usa el mismo estilo rojo que otras acciones destructivas.
- Rieles de los deslizadores visibles también en temas claros, y separadores entre ecualizador, fundido y normalización.

### Todo lo demás

- Igual que la 2.2.2.

## 2.2.2 «Deimos»

### Interfaz

- El velo sobre la foto o vídeo de fondo es más fuerte: los textos sueltos se leen en temas oscuros y claros.
- «Ordenar» en Biblioteca, el estado de yt-dlp y el aviso de resultados en YouTube, y el mensaje de Favoritos vacío van sobre tarjetas.
- El menú «⋯» (temporizador y ecualizador), los preajustes del ecualizador y «Guardar preajuste» usan el mismo estilo de cápsula que el resto de la app.
- La ventana Apariencia tiene desplazamiento vertical: ya no se corta en pantallas bajas.

### Todo lo demás

- Igual que la 2.2.1.

## 2.2.1 «Deimos»

### Interfaz

- «Buscar carátulas que faltan» y «COPIA DE SEGURIDAD» pasan dentro de «Más». La barra lateral queda con «Escanear carpetas» y «Más».
- La barra lateral ya no repite la marca «APOLO» de la barra superior; así cabe completa en pantallas bajas.
- La ayuda de la cola («Guardar M3U», «Añadir M3U», atajos de las filas) y la de Inicio («Redescubre una canción…») van sobre tarjetas para leerse bien aunque el fondo sea una imagen clara o con detalle.
- La foto o vídeo de fondo lleva un velo suave del color del tema, y «Tu inicio» va en tarjeta: así los textos sueltos se leen sobre fondos claros o con mucho detalle.

### Linux

- AppImage de la 2.2: `APOLO-2.2.1-x86_64.AppImage`, junto al tar.gz. La web lo vuelve a ofrecer como opción preferida.

### Todo lo demás

- Igual que la 2.2.0.

## 2.2.0 «Deimos»

### Mini-reproductor en la bandeja del sistema

- Icono en la bandeja con menú: **Mostrar APOLO**, **Anterior**, **Reproducir** / **Pausa** (la etiqueta cambia según el estado), **Siguiente** y **Salir**. Un clic en el icono abre y enfoca la ventana.
- Los clics del menú usan las mismas acciones que la interfaz (`Prev`, `PlayPause`, `Next`, `Quit`). Si el escritorio no tiene bandeja, la app sigue igual.
- En Linux usa el backend `ksni` de `tray-icon` (StatusNotifierItem por D-Bus, sin GTK); en Windows, la bandeja normal. `src/tray.rs` y `src/tray_stub.rs`.
- El menú de la bandeja no se puede probar en `--check`; se comprueba al abrir la app en el escritorio.

### Copia de seguridad

- En «Más» hay un campo de ruta y los botones **Exportar copia** e **Importar copia**. El zip lleva `library.txt`, `playlists.txt`, `queue.txt`, `settings.txt`, `audio.txt`, `favorites.txt`, `stats.txt`, `history.txt` y las letras de `lyrics/`. Con la ruta vacía se usa `apolo-copia.zip` en la carpeta de datos.
- Al importar se pide confirmación («Sí, importar») antes de sustituir los datos; después APOLO vuelve a leer ajustes, audio, biblioteca, cola, favoritos, playlists y estadísticas. El zip solo acepta los archivos de datos y letras de `lyrics/`, sin rutas que salgan de la carpeta.
- `--check` lo comprueba: exporta 9 archivos a un zip temporal, borra los datos y los importa igual; además rechaza rutas como `../fuera.txt`.
- Dependencia nueva: `zip` (solo descompresión deflate).

### Carátula automática (iTunes)

- Botón **Buscar carátula** en el editor de etiquetas (usa el título y el artista escritos allí) y **Buscar carátulas que faltan** en «Más», con aviso de progreso «Buscando carátulas 3/10…».
- Busca en la API pública de iTunes Search (sin clave) y guarda la imagen en `<pista>.jpg`, junto al archivo. Pide la carátula a 600 px en vez de la miniatura.
- Solo rellena pistas sin carátula; nunca sustituye una que ya existe.
- `--check` lo comprueba: una respuesta falsa de iTunes da la URL grande, la búsqueda codifica tildes y espacios, la portada se guarda junto a la pista y se detecta al leerla, y solo entran en la búsqueda las pistas sin carátula.

### Ecualizador de 10 bandas y preajustes propios

- El ecualizador pasa de 5 a 10 bandas (31 Hz a 16 kHz: 31, 62, 125, 250, 500, 1k, 2k, 4k, 8k y 16k). Los ajustes guardados de 5 bandas se convierten al abrir, interpolando por frecuencia.
- En la ventana **Audio** hay campo de nombre y botón **Guardar preajuste**; los preajustes propios aparecen bajo **PROPIOS** y se borran con **✕**. Se guardan en `audio.txt` como `preset=Nombre|x,x,…` y los preajustes fijos (*Plano*, *Graves*, *Voz*, *Rock*) siguen.
- `--check` lo comprueba: el filtro de 62 Hz realza 60 Hz como antes, un `audio.txt` de 5 bandas se convierte al de 10, y un preajuste propio se guarda, se sustituye y se recupera.

### Carpetas vigiladas: aviso y subcarpetas

- Al terminar un escaneo con pistas nuevas, el aviso dice «3 pistas nuevas en Carpetas vigiladas» (en singular, «1 pista nueva en Carpetas vigiladas»).
- Casilla **Incluir subcarpetas** en «Más», activada por defecto, guardada como `watch_subfolders=0|1` en `settings.txt`. Al cambiarla se vuelve a escanear en seguida.
- `--check` lo comprueba con una carpeta y una subcarpeta: con la casilla activa entran las dos pistas y con la casilla apagada solo la de arriba, y el aviso sale con el texto correcto.

### Más «Ahora suena»

- **Cola lateral** a la derecha con las pistas que vienen después de la actual; un clic salta a esa pista. El botón **Cola** / **Ocultar cola** la muestra u oculta y se guarda en `settings.txt` (`now_queue=0|1`). En ventanas estrechas (menos de 720 px de ancho) se oculta sola.
- `F11` alterna la pantalla completa. `Esc` sale primero de pantalla completa y después cierra la vista.
- Botón **♡ Favorito** junto al título para marcar o quitar de favoritos la pista que suena.
- `--check` lo comprueba: `now_queue` se guarda y recupera, `Esc` respeta el orden pantalla completa → vista, y la pista que suena se encuentra en la biblioteca para marcarla como favorita.

### Cancelar importación de YouTube

- Durante una importación aparece un botón **Cancelar** junto al contador «Importando 3/12…».
- Al cancelar no empiezan descargas nuevas y las pistas ya añadidas siguen en la cola. Las pistas ya descargadas se quedan en la carpeta de YouTube.
- `--check` lo comprueba: con la señal puesta no empieza ninguna descarga nueva, y al cancelar a mitad se conservan las ya descargadas.

### Cola: reproducir a continuación y añadir al final

- El menú de cada pista (botón derecho, en Biblioteca y playlists) tiene **Reproducir a continuación** (la pone justo detrás de la que suena; si ya estaba en la cola, la mueve) y **Añadir al final de la cola** (no la repite si ya está).
- En la cola, cada fila tiene un botón nuevo para **fijar la pista como siguiente**. La pista que suena no cambia, y la cola se guarda sola como antes.
- `--check` lo comprueba con una cola de 4 pistas: «a continuación» queda detrás de la actual, también si la pista ya estaba en la cola; «al final» queda última y no se duplica; «fijar la siguiente» la mueve y no toca la que suena.

### Vista «Ahora suena»

- Un clic en la portada de la barra inferior abre una vista con la carátula grande en el centro, título, artista, álbum y la letra sincronizada, que se resalta y se desplaza sola.
- El fondo es un degradado vertical con el color dominante de la portada: arriba con el tono de la carátula y abajo oscuro, con un halo suave del acento detrás de la carátula. Si la portada es gris, el fondo también.
- Se cierra con «← Volver», con `Esc` o al cambiar de sección. La barra inferior sigue visible con los controles, el progreso y el volumen.

### Carpetas vigiladas

- En «Más», en la barra lateral, se pueden marcar carpetas como vigiladas. APOLO las escanea al abrirse y cada 30 s, y añade a la biblioteca las canciones nuevas sin repetir las que ya están.
- La lista se guarda en `settings.txt` (`folders=carpeta1|carpeta2`). **Quitar** deja de vigilar la carpeta, pero las canciones ya añadidas siguen en la biblioteca. Se entiende `~/` como la carpeta personal.

### Temporizador con fundido

- Al llegar al final del temporizador de apagado, el volumen baja poco a poco durante los últimos 8 segundos en vez de cortar de golpe.
- Si se cambia o se desactiva el temporizador, o se detiene la música, el volumen vuelve al normal.

### Descargas de YouTube en paralelo

- Al importar una playlist o un álbum se descargan hasta 3 pistas a la vez, con el contador «Importando 3/12…».
- Las pistas se añaden a la cola en el orden de la lista, aunque terminen en otro orden.
- Si una descarga falla, espera 2 s y se reintenta una vez. Los errores de versión vieja de yt-dlp siguen reintentándose tras actualizar yt-dlp.

### yt-dlp fuera de la caché (Linux)

- En Linux, la copia gestionada de yt-dlp pasa a `~/.local/share/music-player/bin/yt-dlp`; la de `~/.cache/music-player/bin` se mueve sola al abrir APOLO. En Windows ya estaba en `%LOCALAPPDATA%\music-player\bin`.

### Letras sincronizadas

- La ventana **Letras** resalta la línea que suena y la mantiene centrada, con desplazamiento automático.
- Las letras con tiempos se leen de un archivo `.lrc` o `.txt` junto a la pista, de las etiquetas del archivo o de la copia descargada.
- Si no hay letras, APOLO las busca en [LRCLIB](https://lrclib.net) sin bloquear la interfaz y guarda la copia en `lyrics/` dentro de la carpeta de datos. El botón **Buscar en LRCLIB** reintenta.
- El texto sin tiempos también se muestra, sin resaltado.

### Normalización de volumen

- Nuevo ajuste **Igualar el volumen entre pistas** en la ventana **Audio**.
- Usa la etiqueta ReplayGain de cada archivo y se aplica al audio en curso sin redecodificar. Las pistas sin etiqueta suenan igual que antes.
- Se guarda como `normalize=on` en `audio.txt`; viene desactivado.

### Registro de errores

- Los avisos que aparecen en la interfaz se guardan en `errores.log`, dentro de la carpeta de datos (`~/.local/share/music-player` o `%APPDATA%\music-player`).
- El registro lleva fecha y hora en UTC y rota a `errores.log.1` al llegar a 512 KB.
- Los pánicos también quedan anotados, con su mensaje y ubicación.
- Al pasar el ratón por un aviso se muestra la ruta del archivo.

### Pistas descargadas a salvo

- Las pistas de YouTube se guardan en la carpeta de datos (`~/.local/share/music-player/yt` o `%APPDATA%\music-player\yt`), no en la caché del sistema. Los limpiadores de caché ya no las borran.
- Al abrir APOLO, las pistas que estaban en `~/.cache/music-player/yt` se mueven solas a la carpeta nueva, y la biblioteca y la cola siguen apuntando a ellas.

### Comprobaciones

- `--check` prueba el análisis de un LRC con tiempos, la línea activa, la ganancia ReplayGain, la escritura del registro, que las pistas se guarden fuera de la caché y que la copia gestionada de `yt-dlp` viva en la carpeta de datos.
- También prueba «reproducir a continuación», «añadir al final» y «fijar la siguiente», cancelar una importación, la cola lateral y el favorito de «Ahora suena», la casilla de subcarpetas y el aviso de pistas nuevas, el ecualizador de 10 bandas con preajustes propios y conversión de 5 bandas, la carátula de iTunes, y exportar e importar la copia de seguridad. El menú de la bandeja se comprueba a mano en el escritorio.
- Comprueba que el fondo de «Ahora suena» sale del color de la portada, se oscurece hacia abajo y queda gris con una portada gris.
- También comprueba el fundido del temporizador (1,00 → 0,50 → 0,00 y vuelta al volumen normal al parar), que las descargas en paralelo usen como mucho 3 hilos y no pierdan ni mezclen resultados, que el orden de importación entregue las pistas como `id0, id1, error, id3, id4` aunque lleguen desordenadas y con un error en medio, y que las carpetas vigiladas se guarden y recuperen en `settings.txt`.

## 2.0.0 «Deimos»

### Identidad

- Versión 2.0.0; la ventana y el panel lateral muestran «APOLO 2.0.0 · Deimos».

### Plataformas

- APOLO Mobile se descontinúa: se retira todo el código Android (interfaz móvil, puente JNI, almacenamiento del teléfono, empaquetado e iconos) y la app queda solo para Windows y Linux.

## 1.5.0 «Prometeo»

### Identidad

- Versión 1.5.0; la ventana y el panel lateral muestran «APOLO 1.5.0 · Prometeo».
- `--check` imprime la versión al empezar, para saber qué build se está probando.
- Instalador y paquetes renombrados a `APOLO-1.5-*`.

### Iconos

- Familia redibujada con rejilla de 24 y trazo uniforme: casa con puerta, biblioteca como estantería de tres lomos (ya no se confunde con la cola), disco, persona, cola y YouTube Music.
- Repetir una canción: el «1» va dentro de un círculo para que se lea a tamaño pequeño.
- Volumen con el altavoz más grueso y las ondas más separadas.

### Cabecera rediseñada

- El banner de cada sección es más rico: degradado con halos, filo superior, onda decorativa que sale del color de acento, portada con halo, sombra y borde suave.
- El rótulo de sección va en una cápsula con punto de acento, los datos (canciones, artistas, reproducciones…) en cápsulas separadas y las acciones en píldoras «Reproducir» y «Aleatorio».

### Inicio configurable

- Inicio es ahora un tablero de tarjetas: Continuar escuchando, Recién agregadas, Más escuchadas, Tus playlists, Álbumes, Artistas, Estadísticas, Cola actual y Búsqueda rápida de YouTube Music.
- Botón «Personalizar»: mostrar u ocultar cada tarjeta, reordenarla con flechas y elegir ancho medio o completo. Todo se guarda al instante en `settings.txt` (`home=...`) y las instalaciones anteriores lo ignoran sin romperse.
- En ventanas estrechas el tablero pasa a una sola columna.
- Animaciones: entrada escalonada de las tarjetas, tarjeta que se ilumina al pasar el ratón, contadores de estadísticas que suben desde cero y destello al reordenar.
- La tarjeta de búsqueda abre YouTube Music con la consulta ya lanzada.

### Historial y estadísticas

- `history.txt` guarda las últimas 500 reproducciones con su hora; repetir la misma pista solo actualiza la hora y no llena la lista.
- «Continuar escuchando» muestra lo que suena y, en pausa o al abrir APOLO, la última canción del historial con «hace X»; su botón la vuelve a poner.
- Nueva vista **Historial**, accesible desde «Ver todo» en Continuar: una fila por pista en orden de última escucha.
- `stats.txt` pasa a `veces|segundos|ruta` y sigue leyendo el formato antiguo. El tiempo escuchado se acumula mientras suena y se guarda cada 15 s, al pausar y al cambiar de pista.
- La tarjeta de Estadísticas muestra cuatro cifras en 2×2: canciones, artistas, reproducciones y tiempo escuchado.

### Atajos de teclado

- Dentro de la ventana: `Espacio` reproduce o pausa; `Ctrl+←`/`Ctrl+→` cambian de pista; `Ctrl+↑`/`Ctrl+↓` suben o bajan el volumen; `Ctrl+F` enfoca el buscador.
- `←`/`→` retroceden o avanzan 5 segundos y, con `Shift`, 30.
- `S` aleatorio, `R` repetir, `T` cambia entre tema claro y oscuro, `1`–`6` abren Inicio, Biblioteca, Álbumes, Artistas, Cola e Historial, y `Esc` cierra el ecualizador.
- Los atajos se ignoran mientras escribes en un campo de texto.

### Listas, temporizador y cola

- La vista **Cola** exporta la reproducción actual a una lista `.m3u` (con duración y «artista - título» en `#EXTINF`) y añade a la cola las pistas de cualquier `.m3u`/`.m3u8`, resolviendo las rutas relativas desde la carpeta de la lista.
- **Temporizador de apagado** con el icono de reloj de la barra inferior: 5, 10, 15, 30, 45, 60 o 90 minutos, cuenta atrás visible al pasar el ratón y parada automática.
- La cola se puede **reordenar arrastrando** una fila; una línea de acento marca el punto de inserción. Las flechas de cada fila siguen ahí para mover con precisión.
- **Selección múltiple** en Biblioteca, Álbumes y Artistas: `Ctrl+clic` marca pistas, `Mayús+clic` marca un rango y la barra superior permite reproducirlas, añadirlas a la playlist abierta o quitarlas de la biblioteca (los archivos no se borran).

### Discord

- El client id se puede integrar al compilar con `APOLO_DISCORD_CLIENT_ID=123… cargo build --release`, de modo que la actividad funcione de fábrica en Windows y Linux sin crear ningún archivo; el archivo de configuración y la variable `DISCORD_CLIENT_ID` siguen teniendo prioridad.
- Documentada la ruta de Windows `%APPDATA%\music-player\discord_client_id` y el aviso de privacidad de actividad de Discord.

### Paquetes

- Windows: instalador `APOLO-1.5-windows-x86_64-setup.exe` (con yt-dlp, ffmpeg y ffprobe), `APOLO-1.5-windows-portable.zip`, `APOLO-1.5-windows-x86_64-solo-app.zip` y `APOLO-1.5-x86_64.exe`.
- Linux: `APOLO-1.5-x86_64.AppImage` y `APOLO-1.5-linux-x86_64.tar.gz`.
- Verificado con `--check` en Linux, dentro del AppImage y en el `.exe` bajo Wine, incluida la instalación y desinstalación silenciosas del instalador.

## 1.0.0

- Primera versión publicada: biblioteca local, playlists, cola, YouTube Music con yt-dlp/ffmpeg, temas con foto, Discord, MPRIS e instalador de Windows.
