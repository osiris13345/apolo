# Reproductor de música personalizable en Rust

**Versión 2.0.0 «Deimos»**.

## Enlaces

- **Repositorio**: <https://github.com/osiris13345/apolo>
- **Web**: <https://osiris13345.github.io/apolo/>
- **Descargas (release v2.0.0)**:
  <https://github.com/osiris13345/apolo/releases/tag/v2.0.0-deimos>

La web detecta tu sistema y ofrece el archivo correcto; la release trae el
instalador de Windows (recomendado), el portable, el solo-app, el AppImage y
el tar.gz de Linux.

Reproductor de escritorio en Rust basado en:

- **egui / eframe** — interfaz gráfica inmediata, fácil de restilizar.
- **rodio** — salida de audio.
- **symphonia** — decodificación de MP3, OGG/Vorbis, FLAC, WAV y AAC.
- **lofty** — metadatos y portadas incrustadas.
- **mpris-server / zbus** — integración con el escritorio por D-Bus (MPRIS,
  solo Linux/Unix).

## Compilar y ejecutar

```bash
cd reproductor-music/Rust
cargo run
```

## Windows

La forma recomendada es el instalador de la release v2.0.0
(`APOLO-2.0-windows-x86_64-setup.exe`), para **Windows 10 o posterior de 64
bits**. Descárgalo desde
<https://github.com/osiris13345/apolo/releases/tag/v2.0.0-deimos> o desde la web. Se instala por usuario (no pide administrador), crea el acceso del menú
Inicio y permite crear el del escritorio, y trae **yt-dlp**, **ffmpeg** y
**ffprobe**, así que YouTube Music funciona sin instalar nada más ni tener
Python. También deja un desinstalador en **Configuración → Aplicaciones**.

Windows puede avisar de «editor desconocido» (SmartScreen) porque el
instalador no está firmado; usa **Más información → Ejecutar de todas formas**.

### Qué archivo enviar

**Envía el instalador `dist/APOLO-2.0-windows-x86_64-setup.exe`**: un solo
archivo que instala APOLO y todo lo que necesita, sin pasos extra. Las demás
variantes son alternativas para casos concretos.

- **`dist/APOLO-2.0-windows-x86_64-setup.exe`** — **recomendado**. Instala
APOLO, **yt-dlp**, **ffmpeg** y **ffprobe**, deja los accesos del menú Inicio y
del escritorio (opcional) y añade el desinstalador en **Configuración →
Aplicaciones**. No pide administrador.
- **`dist/APOLO-2.0-windows-portable.zip`** (unos 140 MB) — alternativa sin
instalar: se extrae en una carpeta y se abre `APOLO-2.0-x86_64.exe`. Trae las
mismas dependencias junto al ejecutable.
- **`dist/APOLO-2.0-windows-x86_64-solo-app.zip`** y `dist/APOLO-2.0-x86_64.exe`
— solo el programa, para quien ya tiene `ffmpeg.exe` en el `PATH` o junto al
`.exe`. Sin ffmpeg la música local suena, pero **YouTube Music falla** al
convertir el audio. En ese caso el botón **Descargar yt-dlp** trae
`yt-dlp.exe` a `%LOCALAPPDATA%\music-player\bin`.

yt-dlp se comprueba solo una vez al día y se reintenta si YouTube da un error
de versión vieja; si el sistema no tiene `curl`, la descarga usa PowerShell.

Los datos y ajustes van a `%APPDATA%\music-player` y la caché de YouTube a
`%LOCALAPPDATA%\music-player\yt`. Al desinstalar se eliminan APOLO y las
dependencias que instaló APOLO; además pregunta si borrar también los datos de
APOLO en `%APPDATA%\music-player` y `%LOCALAPPDATA%\music-player` (ajustes,
listas, carátulas y caché). En Windows no hay MPRIS (D-Bus); los atajos globales,
Discord, el ecualizador y la cola funcionan igual.

Para compilarlo desde Linux: `rustup target add x86_64-pc-windows-gnu`, instala
`gcc-mingw-w64-x86-64` y ejecuta
`cargo build --release --target x86_64-pc-windows-gnu`. El instalador se genera
con Inno Setup 7 y `windows/installer.iss`; ejecuta `windows/fetch-deps.sh`
para descargar las dependencias empaquetadas en `dist/windows-deps`.

## Linux

Descarga `dist/APOLO-2.0-x86_64.AppImage`, dale permiso de ejecución y ábrelo:
no necesita instalar nada más. Si el sistema no tiene FUSE, arranca con
`APPIMAGE_EXTRACT_AND_RUN=1`.

La alternativa es `dist/APOLO-2.0-linux-x86_64.tar.gz`: contiene el binario, el
icono y el archivo `.desktop`. Descomprime y ejecuta `./music-player`, o instala
con los comandos de «Instalar con icono».

El AppImage y el tar traen solo APOLO: para YouTube Music necesitas `yt-dlp` y
`ffmpeg` en el sistema (el botón **Descargar yt-dlp** instala la copia propia sin
sudo).

## Uso

La ventana tiene cuatro zonas: **barra superior** con el buscador y el cambio de
tema, **panel lateral** con la navegación y las playlists, **zona central** con
la cabecera de portada y la lista de pistas, y **barra inferior** de
reproducción con portada, controles, progreso y volumen.

- **Inicio**: un tablero de tarjetas con **Continuar escuchando**, **Recién
  agregadas** (las últimas que entraron en la biblioteca), **Más escuchadas**
  (contador guardado en `stats.txt`), **Tus playlists**, **Álbumes**,
  **Artistas**, **Estadísticas**, **Cola actual** y **Búsqueda rápida** de
  YouTube Music. El botón **Personalizar** permite mostrar u ocultar tarjetas,
  reordenarlas y darles ancho medio o completo; todo se guarda en
  `settings.txt` y las versiones anteriores ignoran ese campo.
- **Historial**: las últimas reproducciones con su hora (se guardan en
  `history.txt`). Se abre desde «Ver todo» en Continuar escuchando; el tiempo
  escuchado de cada pista se acumula en `stats.txt` y aparece en Estadísticas.
- **Biblioteca**: todas las canciones guardadas, con miniatura, artista, álbum
  y duración. El buscador de arriba filtra al instante por título, artista o
  álbum, **sin distinguir tildes ni mayúsculas** («cancion» encuentra
  «Canción»), y también filtra Álbumes, Artistas, playlists y la cola. Clic en
  una fila para reproducir; **+** la añade a la playlist seleccionada.
- **Playlists**: se crean desde el campo «Nueva playlist…» del panel lateral,
  se abren con un clic y se borran con el icono de papelera. La cabecera de la
  playlist reproduce todo con el botón redondo o en aleatorio.
- **Álbumes** y **Artistas**: portadas agrupadas; al abrir una se ven sus
  pistas y el botón redondo reproduce el grupo entero.
- **Cola de reproducción**: lo que va a sonar. Las filas se **arrastran** para
  reordenarlas, y cada una tiene ↑, ↓ y ✕ (si quitas la que suena, la música se
  detiene). Desde aquí se **guarda la cola como `.m3u`** o se **añaden las
  pistas de una lista M3U** con el campo de ruta y los botones de al lado. La
  cola, la pista, el segundo y el estado de reproducción se guardan solos (al
  pausar y cada 3 s mientras suena).
- **Selección múltiple**: en Biblioteca, Álbumes y Artistas, `Ctrl+clic` marca
  pistas y `Mayús+clic` marca un rango. La barra que aparece permite
  reproducirlas, añadirlas a la playlist abierta o quitarlas de la biblioteca
  (sin borrar los archivos).
- **Temporizador de apagado**: el reloj de la barra inferior detiene la música
  a los 5, 10, 15, 30, 45, 60 o 90 minutos, con cuenta atrás.
- **YouTube Music**: buscador, importador de enlaces y resultados; al pulsar un
  resultado se descarga (con su carátula) y empieza a sonar.
- **Controles**: anterior, play/pausa, siguiente, parar, repetir (`off` →
  `todas` → `una`), aleatorio y volumen. La barra de progreso permite buscar
  dentro de la pista. El botón de ecualizador de la barra abre los ajustes de
  audio.
- **Teclas multimedia** del teclado (play/pausa, anterior, siguiente, parar)
  funcionan aunque la ventana no tenga el foco. Con la ventana activa: `Espacio`
  reproduce o pausa, `Ctrl+←`/`Ctrl+→` cambian de pista, `Ctrl+↑`/`Ctrl+↓` suben
  o bajan el volumen y `Ctrl+F` enfoca el buscador. Además `←`/`→` mueven 5 s
  (con `Shift`, 30 s), `S` activa el aleatorio, `R` cambia el modo de repetición,
  `T` alterna tema claro/oscuro, `1`–`6` abren Inicio, Biblioteca, Álbumes,
  Artistas, Cola e Historial, y `Esc` cierra el ecualizador.
- Los iconos están **dibujados con vectores** (no son emoji), con animación de
  hover; la pista que suena muestra un **ecualizador animado**.
- La **biblioteca**, las **playlists**, la **cola** y los ajustes de audio se
  guardan en `~/.local/share/music-player/` (`library.txt`, `playlists.txt`,
  `queue.txt` y `audio.txt`) y se recuperan al abrir la app.

## Retomar la sesión

Al abrir APOLO vuelve la cola guardada, en la misma pista y en el mismo segundo
en que la dejaste, pero **en pausa**: no suena nada hasta que le des al play, y
así no hay audio sorpresa ni decodificación al arrancar. La barra de progreso
ya muestra ese punto, y al pulsar play continúa desde ahí. Los archivos de cola
antiguos (solo `pos=` y rutas) se leen igual y empiezan desde el principio.

## MPRIS (control desde el escritorio)

Solo Linux/Unix: en Windows no existe D-Bus y esta sección no aplica.

APOLO se anuncia en el bus de sesión como `org.mpris.MediaPlayer2.apolo`, así
que aparece en el panel de sonido, la pantalla de bloqueo, los auriculares
Bluetooth y los controles multimedia del escritorio. Se puede controlar con
cualquier cliente MPRIS; por ejemplo, con `playerctl`:

```bash
playerctl --player=apolo status
playerctl --player=apolo play-pause
playerctl --player=apolo next
```

Publica título, artista, álbum, duración, posición, estado (reproduciendo,
pausa o parado), volumen, aleatorio y modo de repetición. Los controles
play/pausa/parar, anterior/siguiente, seek y posición, volumen, aleatorio,
repetición y salir actúan sobre la app. Si no hay bus de sesión, la app sigue
funcionando sin MPRIS.

## Ecualizador y fundido cruzado

El botón de ecualizador de la barra inferior abre la ventana **Audio**:

- **Ecualizador** de 5 bandas (60 Hz, 230 Hz, 910 Hz, 3,5 kHz y 14 kHz) con
  filtros biquad y preajustes *Plano*, *Graves*, *Voz* y *Rock*. Viene
  desactivado y, así, el sonido es exactamente el del archivo.
- **Fundido cruzado** de 0 a 12 s entre pistas; en 0 está desactivado. Durante
  el fundido se mezclan la pista que acaba y la siguiente en la cola, sin
  cortes.

## Apariencia

Arriba a la derecha están los dos botones de aspecto: el sol alterna entre tema
claro y oscuro, y la paleta abre la ventana **Apariencia**.

- **Temas base**: *Oscuro*, *Claro*, *OLED* (negro puro), *Sepia* (papel
  cálido) y *Medianoche* (azul profundo).
- **Acento**: siete colores con su pareja armónica (violeta, cian, menta,
  ámbar, coral, azul y magenta). Cada acento trae un secundario que se usa en
  degradados y detalles, y en los temas claros se oscurece lo justo para que el
  texto y los controles mantengan contraste.
- **Densidad**: *Compacto*, *Normal* o *Amplio*. Cambia el tamaño de la portada
de la cabecera, el alto de las filas y los espacios.

Todo se aplica al instante y se guarda solo en
`~/.local/share/music-player/settings.txt`:

```
theme=midnight
accent=1
density=wide
window=120,80,1100,720
```

`window` recuerda posición y tamaño (en píxeles, `x,y,ancho,alto`); se
escribe con un pequeño retardo al mover o redimensionar la ventana. Borra el
archivo para volver al aspecto por defecto.

## Instalar con icono

```bash
cd reproductor-music/Rust && cargo build --release
install -Dm755 target/release/music-player ~/.local/bin/music-player
install -Dm644 dist/apolo.png ~/.local/share/icons/hicolor/256x256/apps/apolo.png
install -Dm644 dist/apolo.desktop ~/.local/share/applications/apolo.desktop
update-desktop-database ~/.local/share/applications 2>/dev/null || true
```

El icono `assets/apolo-icon.jpeg` va incrustado en el binario y se usa también
como icono de la ventana.

## YouTube Music

La sección **YouTube Music** busca con [yt-dlp](https://github.com/yt-dlp/yt-dlp)
(usa el `yt-dlp` del sistema o una copia propia; `ffmpeg` sí debe estar
instalado) y reproduce al pulsar un resultado.
La primera vez que suena una pista se descarga a `~/.cache/music-player/yt` en
m4a (AAC); después queda en caché y funciona con seek y salto automático como
cualquier archivo local.

Con **Importar** puedes pegar la URL de una playlist, un álbum o una canción
(hasta 100 pistas): se resuelve el enlace, se descargan todas en segundo plano y
van apareciendo en la cola mientras se muestra `Importando 3/12…`.

> YouTube Music no tiene API pública: esta integración usa yt-dlp, va contra los
> Términos de Servicio de YouTube y puede dejar de funcionar si YouTube cambia
> algo. Úsala solo con contenido que tengas derecho a escuchar.

Las descargas nuevas guardan título, artista y carátula. Para las pistas que ya
estaban en el caché y muestran el identificador del vídeo, usa **Reparar
títulos de YouTube** en el panel lateral: consulta yt-dlp por cada una y guarda
el nombre y el artista en un archivo `<id>.meta` junto al audio, de forma que se
mantienen al reabrir la app.

### yt-dlp al día sin sudo

YouTube cambia a menudo y deja viejo a yt-dlp. APOLO puede usar su propia copia
en `~/.cache/music-player/bin/yt-dlp`, que se descarga con **Descargar yt-dlp**
desde la sección de YouTube (sin sudo) y, si existe, se prefiere a la del
sistema. Una vez al día comprueba si hay versión nueva con `yt-dlp -U` al
arrancar, sin bloquear la interfaz; el botón **Actualizar** permite forzarlo.
Si una descarga o búsqueda falla con un error típico de versión vieja («Sign in
to confirm you're not a bot», «unable to extract», nsig, PO token, 403…),
actualiza la copia y reintenta una vez. La copia del sistema no se toca.

## Discord (Rich Presence)

Muestra en tu perfil de Discord qué pista suena y el tiempo transcurrido.
La build oficial ya trae un client id integrado, así que al instalar APOLO no
hay que configurar nada: solo activa **Ajustes → Actividad → Mostrar actividad
actual** en Discord. Los pasos siguientes son para compilar tu propia versión o
usar tu propia app de Discord.

1. Crea una aplicación gratuita en <https://discord.com/developers/applications>
   (botón **New Application**); el nombre que le pongas es el que verán tus
   contactos en la actividad.
2. Copia su **Application ID** (pestaña *General Information*).
3. Indícalo de una de estas dos formas:

   ```bash
   DISCORD_CLIENT_ID=123456789012345678 cargo run
   ```

   o escríbelo en `~/.config/music-player/discord_client_id` (Linux) o
   `%APPDATA%\music-player\discord_client_id` (Windows).

Para que una compilación traiga la actividad **activada de fábrica**, sin
archivo ni variable en cada equipo, integra el ID al compilar:

```bash
APOLO_DISCORD_CLIENT_ID=123456789012345678 cargo build --release
```

El archivo y `DISCORD_CLIENT_ID` siguen teniendo prioridad, así que cada usuario
puede cambiarlo sin recompilar. En Windows también funciona la build de
`x86_64-pc-windows-gnu`: el cliente de Discord se busca en el named pipe
`\\.\pipe\discord-ipc-0`.

Reinicia la app y en el reproductor aparecerá «Discord: compartiendo
actividad». Discord muestra la app como *«Playing Music Player»* con el título y
el artista; la línea «Listening to…» al estilo Spotify solo la puede poner el
propio Discord, no una app de terceros. Si Discord está cerrado la app sigue
funcionando y reintenta conectarse cada 15 s. En Discord, **Ajustes → Actividad
→ Mostrar actividad actual** debe estar activado para que tus contactos la vean.

## Comprobación sin interfaz

```bash
cargo run -- --check
```

Carga `music/`, decodifica cada pista, verifica el seek y reproduce la cola de
principio a fin comprobando el salto automático de pista, el fundido cruzado,
la persistencia de la cola (incluidos el segundo y la pausa, y el formato
antiguo), la búsqueda sin tildes ni mayúsculas, del ecualizador y de la
apariencia (tema, acento, densidad y ventana), y que el filtro realza la banda
que se le pide. También registra un reproductor MPRIS de prueba en el bus de
sesión (si no hay bus, lo omite). También informa de la versión y el origen de
`yt-dlp` y comprueba que reconoce los errores de versión vieja. Si `yt-dlp` está
instalado, además busca en YouTube Music y descarga y decodifica la primera
pista. Sale con código 1 si algo falla. La carpeta incluye dos WAV de prueba
(`tone-a.wav` estéreo, `tone-b.wav` mono).

## Personalización

La paleta final sale de `CustomTheme` (`background`, `surface`,
`card_background`, `text`, `text_secondary`, `accent`, `accent_secondary`,
`cover_fallback`, `cover_size`, `row_height`, `spacing`). Los temas base están en
`ThemeKind` y sus colores en `ThemeKind::base()`, los acentos en `ACCENTS` y las
densidades en `Density::metrics()`; `theme_from(kind, accent, density)` los
combina. La distribución de los widgets está en `App::ui_custom`.

## Notas

- Los formatos se decodifican en memoria antes de reproducir: pistas muy largas
  tardan un momento en empezar y la búsqueda dentro de la pista vuelve a
  decodificar desde el principio.
- El formato WMA aparece en el escáner pero symphonia no lo decodifica.
