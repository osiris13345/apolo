# Checklist de prueba rápida en Windows — APOLO 2.0 «Deimos»

## Preparación
- [ ] Compilar/ejecutar el binario en Windows 10/11 (x86_64).
- [ ] Confirmar que la app muestra el icono y la barra de tareas con el nombre correcto.
- [ ] Verificar `AppUserModelID` = `APOLO.MusicPlayer` (notificaciones/SMTC agrupadas).

## SMTC (System Media Transport Controls)
- [ ] Reproducir una pista y comprobar que aparece en el panel multimedia de Windows (Win+A / volumen).
- [ ] Metadatos visibles: título, artista, álbum.
- [ ] Carátula visible (no distorsionada; cuadrada).
- [ ] Botón Play/Pause funciona y refleja el estado.
- [ ] Siguiente / Anterior funcionan.
- [ ] Stop detiene la reproducción.
- [ ] Línea de tiempo (seek) se actualiza y permite saltar.
- [ ] Shuffle / Repeat (si expuesto) reflejan el estado.
- [ ] Al cerrar la app, el control multimedia desaparece sin errores.

## Favoritos y ordenación
- [ ] Marcar una pista como favorita (clic derecho → "Marcar como favorito").
- [ ] Aparece en la vista "Favoritos".
- [ ] Desmarcarla la quita de la vista.
- [ ] Los favoritos persisten tras reiniciar la app.
- [ ] Ordenar por Título / Artista / Álbum / Duración cambia el orden visible.

## Letras
- [ ] Pista con `.lrc` o `.txt` junto al archivo: se muestran las letras.
- [ ] Pista con letras incrustadas (tags): se muestran.
- [ ] Pista sin letras: mensaje "Sin letras disponibles."

## Editor de etiquetas y carátula
- [ ] Abrir editor (clic derecho → "Editar etiquetas").
- [ ] Cambiar título/artista/álbum y guardar: la biblioteca se actualiza.
- [ ] Los cambios persisten en el archivo (releer con otra app).
- [ ] Cargar una carátula nueva (ruta a imagen) y guardar.
- [ ] La nueva carátula se incrusta y se muestra en la biblioteca/reproductor.
- [ ] Archivo no editable / formato no soportado: mensaje de error claro, sin bloqueo.

## Accesibilidad (manual)
- [ ] Navegación con Tab/Enter por la interfaz.
- [ ] Lector de pantalla (Narrator) anuncia controles principales.

## Reporte
Anotar SO, versión, pasos y capturas de cualquier fallo. Si SMTC devuelve 503 o error, copiar el mensaje y el log de la app.