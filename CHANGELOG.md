# Cambios de APOLO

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
