//! IPC de Discord para el Rich Presence.
//!
//! Se habla directamente con el socket (Linux/macOS) o nombrado (Windows) que
//! abre el cliente de Discord. A diferencia de una librería genérica, aquí sí
//! hay timeouts y se leen las respuestas: si Discord rechaza la actividad se
//! sabe el motivo, y si el cliente se reinicia se vuelve a conectar.
//!
//! En Linux, Discord puede estar instalado como Flatpak o Snap: en ese caso el
//! socket vive en `$XDG_RUNTIME_DIR/app/com.discordapp.Discord/` y no en la
//! raíz del runtime, así que se prueban todas las variantes.

use std::io::{Read, Write};
#[cfg(unix)]
use std::time::Duration;

/// Opcode del handshake inicial.
const OP_HANDSHAKE: u32 = 0;
/// Opcode de comandos (SET_ACTIVITY).
const OP_FRAME: u32 = 1;

/// Solo los sockets Unix admiten timeouts; en Windows el pipe se abre con
/// `std::fs` y el hilo de presencia es quien absorbe cualquier bloqueo.
#[cfg(unix)]
const TIMEOUT: Duration = Duration::from_secs(3);

/// Actividad que se publica en el perfil.
pub struct Activity {
    pub details: String,
    pub state: String,
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
}

#[cfg(unix)]
type Stream = std::os::unix::net::UnixStream;
#[cfg(windows)]
type Stream = std::fs::File;

/// Conexión con el cliente de Discord.
pub struct Client {
    client_id: String,
    stream: Option<Stream>,
    nonce: u64,
}

impl Client {
    pub fn new(client_id: &str) -> Self {
        Self {
            client_id: client_id.to_string(),
            stream: None,
            nonce: 0,
        }
    }

    pub fn is_connected(&self) -> bool {
        self.stream.is_some()
    }

    /// Cierra la conexión actual; el siguiente envío intenta reconectar.
    pub fn disconnect(&mut self) {
        self.stream = None;
    }

    /// Busca el socket de Discord y hace el handshake.
    pub fn connect(&mut self) -> Result<(), String> {
        for path in candidates() {
            let stream = match open(&path) {
                Ok(stream) => stream,
                Err(_) => continue,
            };
            self.stream = Some(stream);
            match self.handshake() {
                Ok(()) => return Ok(()),
                Err(err) => {
                    self.stream = None;
                    return Err(err);
                }
            }
        }
        Err(String::from(
            crate::i18n::tr("no se encontró Discord abierto (socket discord-ipc-0)"),
        ))
    }

    fn handshake(&mut self) -> Result<(), String> {
        let payload = format!(
            "{{\"v\":1,\"client_id\":{}}}",
            json_string(&self.client_id)
        );
        self.send(OP_HANDSHAKE, &payload)?;
        let reply = self.recv()?;
        let compact = compact(&reply);
        if compact.contains("\"evt\":\"READY\"") {
            Ok(())
        } else if let Some(message) = error_message(&compact) {
            Err(message)
        } else {
            Err(String::from(crate::i18n::tr("Discord no aceptó el handshake")))
        }
    }

    /// Publica (o actualiza) la actividad y espera la respuesta de Discord.
    pub fn set_activity(&mut self, activity: &Activity) -> Result<(), String> {
        let mut fields = Vec::new();
        if !activity.details.trim().is_empty() {
            fields.push(format!("\"details\":{}", json_string(&activity.details)));
        }
        if !activity.state.trim().is_empty() {
            fields.push(format!("\"state\":{}", json_string(&activity.state)));
        }
        if let Some(start) = activity.start_ms {
            match activity.end_ms {
                Some(end) => fields.push(format!("\"timestamps\":{{\"start\":{start},\"end\":{end}}}")),
                None => fields.push(format!("\"timestamps\":{{\"start\":{start}}}")),
            }
        }
        let body = fields.join(",");
        self.command(&format!("{{\"pid\":{},\"activity\":{{{body}}}}}", std::process::id()))
    }

    /// Quita la actividad del perfil.
    pub fn clear(&mut self) -> Result<(), String> {
        self.command(&format!("{{\"pid\":{},\"activity\":null}}", std::process::id()))
    }

    fn command(&mut self, args: &str) -> Result<(), String> {
        if self.stream.is_none() {
            return Err(String::from(crate::i18n::tr("sin conexión con Discord")));
        }
        self.nonce += 1;
        let nonce = format!("{}-{}", now_ms(), self.nonce);
        let payload = format!(
            "{{\"cmd\":\"SET_ACTIVITY\",\"args\":{args},\"nonce\":{}}}",
            json_string(&nonce)
        );
        self.send(OP_FRAME, &payload)?;
        let reply = self.recv()?;
        match error_message(&compact(&reply)) {
            Some(message) => Err(message),
            None => Ok(()),
        }
    }

    fn send(&mut self, opcode: u32, payload: &str) -> Result<(), String> {
        let stream = self
            .stream
            .as_mut()
            .ok_or_else(|| String::from(crate::i18n::tr("sin conexión con Discord")))?;
        let mut frame = Vec::with_capacity(8 + payload.len());
        frame.extend_from_slice(&opcode.to_le_bytes());
        frame.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        frame.extend_from_slice(payload.as_bytes());
        stream
            .write_all(&frame)
            .map_err(|err| crate::i18n::trf("no se pudo escribir a Discord: {err}", &[crate::i18n::Arg::Named("err", &(err))]))?;
        stream
            .flush()
            .map_err(|err| crate::i18n::trf("no se pudo escribir a Discord: {err}", &[crate::i18n::Arg::Named("err", &(err))]))
    }

    fn recv(&mut self) -> Result<String, String> {
        let stream = self
            .stream
            .as_mut()
            .ok_or_else(|| String::from(crate::i18n::tr("sin conexión con Discord")))?;
        let mut header = [0u8; 8];
        stream
            .read_exact(&mut header)
            .map_err(|err| crate::i18n::trf("Discord no respondió: {err}", &[crate::i18n::Arg::Named("err", &(err))]))?;
        let opcode = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
        let length = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
        if length > 1024 * 1024 {
            return Err(String::from(crate::i18n::tr("respuesta de Discord demasiado grande")));
        }
        let mut data = vec![0u8; length];
        stream
            .read_exact(&mut data)
            .map_err(|err| crate::i18n::trf("Discord no respondió: {err}", &[crate::i18n::Arg::Named("err", &(err))]))?;
        let _ = opcode;
        Ok(String::from_utf8_lossy(&data).into_owned())
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Abre el socket con timeouts para que la interfaz nunca se quede colgada.
#[cfg(unix)]
fn open(path: &std::path::Path) -> Result<Stream, ()> {
    let stream = Stream::connect(path).map_err(|_| ())?;
    let _ = stream.set_read_timeout(Some(TIMEOUT));
    let _ = stream.set_write_timeout(Some(TIMEOUT));
    Ok(stream)
}

#[cfg(windows)]
fn open(path: &std::path::Path) -> Result<Stream, ()> {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map_err(|_| ())
}

/// Posibles rutas del socket, de la más habitual a la menos.
#[cfg(unix)]
fn candidates() -> Vec<std::path::PathBuf> {
    use std::path::PathBuf;

    if let Ok(explicit) = std::env::var("DISCORD_IPC_PATH") {
        let explicit = explicit.trim().to_string();
        if !explicit.is_empty() {
            return vec![PathBuf::from(explicit)];
        }
    }

    let mut bases: Vec<PathBuf> = Vec::new();
    for key in ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"] {
        if let Some(value) = std::env::var_os(key) {
            if !value.is_empty() {
                bases.push(PathBuf::from(value));
            }
        }
    }
    bases.push(PathBuf::from("/tmp"));

    // Discord nativo y las instalaciones empaquetadas (Flatpak, Snap, Vencord).
    let subpaths = [
        "",
        "app/com.discordapp.Discord/",
        "app/com.discordapp.DiscordCanary/",
        "app/dev.vencord.Vesktop/",
        "app/io.github.spicetify.Spicetify/",
        "snap.discord/",
        "snap.discord-canary/",
    ];

    let mut paths = Vec::new();
    for base in &bases {
        for subpath in &subpaths {
            for index in 0..10 {
                paths.push(base.join(subpath).join(format!("discord-ipc-{index}")));
            }
        }
    }
    paths
}

#[cfg(windows)]
fn candidates() -> Vec<std::path::PathBuf> {
    use std::path::PathBuf;

    if let Ok(explicit) = std::env::var("DISCORD_IPC_PATH") {
        let explicit = explicit.trim().to_string();
        if !explicit.is_empty() {
            return vec![PathBuf::from(explicit)];
        }
    }
    (0..10)
        .map(|index| PathBuf::from(format!(r"\\.\pipe\discord-ipc-{index}")))
        .collect()
}

/// Escapa un texto como cadena JSON.
fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// JSON sin espacios, para comparar respuestas sin depender del formato.
fn compact(reply: &str) -> String {
    reply.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Extrae el mensaje si Discord respondió con un error.
fn error_message(reply: &str) -> Option<String> {
    if !reply.contains("\"evt\":\"ERROR\"") && !reply.contains("\"code\":") {
        return None;
    }
    let start = reply.find("\"message\":").map(|i| i + 10)?;
    let rest = &reply[start..];
    let rest = rest.trim_start_matches('"');
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}
