//! Letras de las pistas: archivos `.lrc` junto al audio, copias descargadas y
//! búsqueda en LRCLIB.
//!
//! LRCLIB es un servicio libre de letras: <https://lrclib.net>. Se consulta por
//! artista, título, álbum y duración, y devuelve la letra sincronizada cuando la
//! tiene. La copia queda en `lyrics/` dentro de la carpeta de datos.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Una línea con su segundo de inicio.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub at: f64,
    pub text: String,
}

/// Letras de una pista: sincronizadas (`lines`), sin tiempos (`plain`) o nada.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lyrics {
    pub lines: Vec<Line>,
    pub plain: String,
}

impl Lyrics {
    /// ¿Tiene tiempos, para ir marcando la línea que suena?
    pub fn is_synced(&self) -> bool {
        !self.lines.is_empty()
    }

    /// ¿Hay algo que mostrar?
    pub fn has_text(&self) -> bool {
        self.is_synced() || !self.plain.trim().is_empty()
    }

    /// Índice de la línea que suena en el segundo `at`.
    pub fn index_at(&self, at: f64) -> Option<usize> {
        let mut found = None;
        for (index, line) in self.lines.iter().enumerate() {
            if line.at <= at + 0.15 {
                found = Some(index);
            } else {
                break;
            }
        }
        found
    }
}

/// Convierte texto LRC en letras. Las líneas sin tiempos quedan en `plain`.
pub fn parse(text: &str) -> Lyrics {
    let mut lines = Vec::new();
    let mut plain = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        let mut times: Vec<f64> = Vec::new();
        let mut rest = line;
        loop {
            let Some(body) = rest.strip_prefix('[') else {
                break;
            };
            let Some(end) = body.find(']') else {
                break;
            };
            match parse_stamp(&body[..end]) {
                Some(at) => {
                    times.push(at);
                    rest = body[end + 1..].trim_start();
                }
                // Etiqueta que no es un tiempo (`[ar:...]`, `[ti:...]`).
                None => break,
            }
        }
        if times.is_empty() {
            // La cabecera `[ar:...]` y similares no es texto de la canción.
            if !line.is_empty() && !(line.starts_with('[') && line.contains(':')) {
                plain.push(line.to_string());
            }
            continue;
        }
        for at in times {
            lines.push(Line {
                at,
                text: rest.to_string(),
            });
        }
    }
    lines.sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal));
    if lines.is_empty() {
        Lyrics {
            lines,
            plain: plain.join("\n"),
        }
    } else {
        Lyrics {
            lines,
            plain: String::new(),
        }
    }
}

/// `mm:ss`, `mm:ss.xx` o `mm:ss,xx` → segundos.
fn parse_stamp(tag: &str) -> Option<f64> {
    let (minutes, seconds) = tag.split_once(':')?;
    if minutes.is_empty() || !minutes.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let minutes: f64 = minutes.parse().ok()?;
    let seconds: f64 = seconds.trim().replace(',', ".").parse().ok()?;
    if !(0.0..60.0).contains(&seconds) {
        return None;
    }
    Some(minutes * 60.0 + seconds)
}

/// Lee el `.lrc` o `.txt` de la misma carpeta y con el mismo nombre.
pub fn load_sidecar(track: &Path) -> Option<Lyrics> {
    for extension in ["lrc", "txt"] {
        let candidate = track.with_extension(extension);
        let Ok(text) = std::fs::read_to_string(&candidate) else {
            continue;
        };
        let found = parse(&text);
        if found.has_text() {
            return Some(found);
        }
    }
    None
}

/// Carpeta donde se guardan las letras descargadas.
fn cache_dir() -> PathBuf {
    crate::data_dir().join("lyrics")
}

/// Ruta de la copia descargada de una pista.
pub fn cache_path(track: &Path) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    track.hash(&mut hasher);
    let slug: String = track
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(crate::i18n::tr("pista"))
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .take(48)
        .collect();
    cache_dir().join(format!("{slug}-{:016x}.lrc", hasher.finish()))
}

/// Letras descargadas antes, si siguen ahí.
pub fn load_cached(track: &Path) -> Option<Lyrics> {
    let text = std::fs::read_to_string(cache_path(track)).ok()?;
    let found = parse(&text);
    if found.has_text() {
        Some(found)
    } else {
        None
    }
}

/// Guarda la copia descargada junto a las demás letras de APOLO.
pub fn save_cached(track: &Path, text: &str) {
    let path = cache_path(track);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, text);
}

/// Busca la letra en LRCLIB. Devuelve el LRC (con o sin tiempos).
pub fn fetch(title: &str, artist: &str, album: &str, duration: f64) -> Result<String, String> {
    if title.trim().is_empty() || artist.trim().is_empty() {
        return Err(String::from(
            crate::i18n::tr("La pista no tiene título o artista para buscar la letra."),
        ));
    }
    let mut query = format!(
        "artist_name={}&track_name={}",
        encode(artist.trim()),
        encode(title.trim())
    );
    if !album.trim().is_empty() {
        query.push_str(&format!("&album_name={}", encode(album.trim())));
    }
    if duration > 1.0 {
        query.push_str(&format!("&duration={}", duration.round() as u64));
    }
    let mut last_error = String::from(crate::i18n::tr("No se pudo consultar LRCLIB (¿sin conexión?)"));
    for candidate in [query, format!(
        "artist_name={}&track_name={}",
        encode(artist.trim()),
        encode(title.trim())
    )] {
        let url = format!("https://lrclib.net/api/get?{candidate}");
        let Some(json) = http_get(&url) else {
            continue;
        };
        if let Some(text) = json_string(&json, "syncedLyrics") {
            return Ok(text);
        }
        if let Some(text) = json_string(&json, "plainLyrics") {
            return Ok(text);
        }
        last_error = String::from(crate::i18n::tr("LRCLIB no tiene la letra de esta pista."));
    }
    Err(last_error)
}

/// Pide una URL con curl y devuelve el cuerpo si la respuesta es buena.
fn http_get(url: &str) -> Option<String> {
    let user_agent = format!(
        "APOLO/{} (https://github.com/osiris13345/apolo)",
        crate::APP_VERSION
    );
    let output = Command::new("curl")
        .args([
            "-sS",
            "-L",
            "--fail",
            "--max-time",
            "10",
            "-A",
            &user_agent,
            url,
        ])
        .output()
        .ok()?;
    if output.status.success() {
        return Some(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    // Windows suele traer curl, pero si falta se usa PowerShell.
    #[cfg(windows)]
    {
        let script = format!(
            "(Invoke-WebRequest -UseBasicParsing -Uri '{}' -TimeoutSec 10).Content",
            url.replace('\'', "''")
        );
        let output = Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .output()
            .ok()?;
        if output.status.success() {
            return Some(String::from_utf8_lossy(&output.stdout).into_owned());
        }
    }
    None
}

/// Escapa un parámetro de consulta (`&`, espacios, tildes…).
fn encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Valor de texto de una clave JSON (`null` da `None`).
fn json_string(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let start = json.find(&needle)? + needle.len();
    let rest = json[start..].trim_start().strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    if let Ok(code) = u32::from_str_radix(&hex, 16) {
                        if let Some(ch) = char::from_u32(code) {
                            out.push(ch);
                        }
                    }
                }
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}
