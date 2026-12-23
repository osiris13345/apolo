// ---------------------------------------------------------------------------
// yt-dlp: binario, copia gestionada y actualización
// ---------------------------------------------------------------------------
//
// YouTube cambia a menudo y yt-dlp lo arregla con versiones nuevas. La app
// prefiere una copia propia en su carpeta de datos (`bin/yt-dlp`), que puede
// actualizar sin sudo, y solo usa la del sistema si no existe. Una vez al día
// comprueba si hay versión nueva; si una descarga falla con un error típico de
// versión vieja, actualiza y reintenta una vez.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// YouTube Music está disponible en las plataformas soportadas.
pub const AVAILABLE: bool = true;

/// De dónde sale el yt-dlp que se está usando.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    /// Copia descargada por APOLO en su carpeta de datos (se puede actualizar sin sudo).
    Managed,
    /// El del sistema, encontrado en el PATH.
    System,
    /// No hay ninguno disponible.
    Missing,
}

/// Resultado de una actualización.
#[derive(Clone, Debug)]
pub struct Update {
    /// Versión anterior, si había alguna copia gestionada.
    pub old: Option<String>,
    /// Versión que queda instalada.
    pub new: String,
}

#[cfg(windows)]
const EXE: &str = "yt-dlp.exe";
#[cfg(not(windows))]
const EXE: &str = "yt-dlp";

/// Base de caché del usuario (`$XDG_CACHE_HOME`, `~/.cache` o, en Windows,
/// `%LOCALAPPDATA%`).
#[cfg(not(windows))]
fn cache_root() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir)
}

#[cfg(windows)]
fn cache_root() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join("AppData").join("Local")))
        .unwrap_or_else(std::env::temp_dir)
}

/// Carpeta donde vivía la copia gestionada cuando estaba en la caché.
/// En Windows es la misma de siempre (`%LOCALAPPDATA%\music-player\bin`), que
/// también usa el instalador y no es una caché que el sistema limpie.
#[cfg(not(windows))]
fn legacy_bin_dir() -> PathBuf {
    cache_root().join("music-player").join("bin")
}

/// Carpeta donde vive la copia gestionada de yt-dlp.
/// En Linux y otros Unix va a la carpeta de datos, para que los limpiadores de
/// caché no la borren; en Windows se queda junto a las dependencias del
/// instalador.
#[cfg(not(windows))]
fn bin_dir() -> PathBuf {
    crate::data_dir().join("bin")
}

#[cfg(windows)]
fn bin_dir() -> PathBuf {
    cache_root().join("music-player").join("bin")
}

/// Pasa la copia gestionada de la carpeta antigua de caché (Linux) a la de
/// datos. No pisa archivos que ya existan ni falla si no hay nada que mover.
pub fn migrate() {
    #[cfg(not(windows))]
    crate::move_files(&legacy_bin_dir(), &bin_dir());
}

/// Ruta de la copia gestionada (exista o no).
pub fn managed_path() -> PathBuf {
    bin_dir().join(EXE)
}

/// Ruta del binario que deben usar todos los comandos.
pub fn binary() -> PathBuf {
    let managed = managed_path();
    if managed.is_file() {
        managed
    } else {
        PathBuf::from(EXE)
    }
}

/// Carpeta con el ffmpeg empaquetado por el instalador de Windows, si existe.
/// Se busca junto a la copia gestionada de yt-dlp y junto a APOLO.
#[cfg(windows)]
pub(crate) fn ffmpeg_dir() -> Option<PathBuf> {
    let managed_dir = managed_path();
    if let Some(dir) = managed_dir.parent() {
        if dir.join("ffmpeg.exe").is_file() {
            return Some(dir.to_path_buf());
        }
    }
    let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    if exe_dir.join("ffmpeg.exe").is_file() {
        Some(exe_dir)
    } else {
        None
    }
}

/// Comando de yt-dlp con el ffmpeg empaquetado ya indicado.
fn command(args: &[String]) -> Command {
    let mut cmd = Command::new(binary());
    #[cfg(windows)]
    if let Some(dir) = ffmpeg_dir() {
        cmd.arg("--ffmpeg-location").arg(dir);
    }
    cmd.args(args);
    cmd
}

/// Indica qué yt-dlp se usaría ahora mismo.
pub fn source() -> Source {
    if managed_path().is_file() {
        Source::Managed
    } else if version_of(Path::new(EXE)).is_some() {
        Source::System
    } else {
        Source::Missing
    }
}

/// `true` si hay un yt-dlp que responde a `--version`.
pub fn installed() -> bool {
    version().is_some()
}

/// Versión del binario en uso, si responde.
pub fn version() -> Option<String> {
    version_of(&binary())
}

fn version_of(exe: &Path) -> Option<String> {
    let output = Command::new(exe).arg("--version").output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let version = text.lines().next()?.trim().to_string();
    if version.is_empty() {
        None
    } else {
        Some(version)
    }
}

/// URL del binario oficial que corresponde a este sistema.
#[cfg(windows)]
fn asset_url() -> &'static str {
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe"
}

#[cfg(all(not(windows), target_os = "linux"))]
fn asset_url() -> &'static str {
    // El zipapp oficial son ~3 MB y necesita Python 3; si no lo hay, se usa
    // el binario autónomo (~35 MB).
    if python3_available() {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp"
    } else {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux"
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn asset_url() -> &'static str {
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp"
}

#[cfg(all(not(windows), target_os = "linux"))]
fn python3_available() -> bool {
    Command::new("python3")
        .arg("--version")
        .output()
        .map(|out| out.status.success())
        .unwrap_or(false)
}

/// Marca de la última comprobación diaria.
fn stamp_path() -> PathBuf {
    bin_dir().join(".checked")
}

/// `true` si toca comprobar si hay versión nueva de la copia gestionada.
pub fn auto_update_due() -> bool {
    if !managed_path().is_file() {
        return false;
    }
    let Ok(modified) = std::fs::metadata(stamp_path()).and_then(|meta| meta.modified()) else {
        return true;
    };
    SystemTime::now()
        .duration_since(modified)
        .map(|age| age > Duration::from_secs(24 * 60 * 60))
        .unwrap_or(true)
}

fn mark_checked() {
    if let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) {
        let _ = std::fs::write(stamp_path(), format!("{}\n", now.as_secs()));
    }
}

/// Descarga la copia gestionada desde la release oficial de GitHub.
fn download_managed() -> Result<(), String> {
    let dir = bin_dir();
    std::fs::create_dir_all(&dir)
        .map_err(|e| crate::i18n::trf("no se pudo crear {}: {e}", &[crate::i18n::Arg::Pos(&(dir.display())), crate::i18n::Arg::Named("e", &(e))]))?;
    let target = managed_path();
    #[cfg(windows)]
    let temp = dir.join(format!("yt-dlp-nuevo-{}.exe", std::process::id()));
    #[cfg(not(windows))]
    let temp = dir.join(format!("{EXE}.nuevo"));

    if temp.exists() {
        let _ = std::fs::remove_file(&temp);
    }

    let status = Command::new("curl")
        .args(["-fL", "--retry", "2", "--connect-timeout", "20"])
        .arg("-o")
        .arg(&temp)
        .arg(asset_url())
        .status()
        .map_err(|e| crate::i18n::trf("no se pudo ejecutar curl: {e}", &[crate::i18n::Arg::Named("e", &(e))]))?;
    #[cfg(windows)]
    let mut downloaded = status.success();
    #[cfg(not(windows))]
    let downloaded = status.success();

    // Windows suele traer curl desde 2018, pero si falta se usa PowerShell.
    #[cfg(windows)]
    if !downloaded {
        downloaded = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command"])
            .arg(format!(
                "Invoke-WebRequest -UseBasicParsing -Uri '{}' -OutFile '{}'",
                asset_url(),
                temp.display()
            ))
            .status()
            .map(|status| status.success())
            .unwrap_or(false);
    }

    if !downloaded {
        let _ = std::fs::remove_file(&temp);
        return Err(String::from(
            crate::i18n::tr("la descarga de yt-dlp falló (¿sin conexión?)"),
        ));
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| crate::i18n::trf("no se pudo hacer ejecutable el yt-dlp nuevo: {e}", &[crate::i18n::Arg::Named("e", &(e))]))?;
    }

    // Antes de sustituir nada, comprobar que el archivo nuevo arranca.
    if version_of(&temp).is_none() {
        let _ = std::fs::remove_file(&temp);
        return Err(String::from(
            crate::i18n::tr("el yt-dlp descargado no arranca; no se ha sustituido el anterior"),
        ));
    }

    // En Windows no se puede reemplazar un exe en uso; el llamador evita
    // actualizar mientras hay una descarga, pero si falla se informa.
    if target.exists() {
        std::fs::remove_file(&target)
            .map_err(|e| crate::i18n::trf("no se pudo reemplazar el yt-dlp anterior: {e}", &[crate::i18n::Arg::Named("e", &(e))]))?;
    }
    std::fs::rename(&temp, &target)
        .map_err(|e| crate::i18n::trf("no se pudo instalar el yt-dlp nuevo: {e}", &[crate::i18n::Arg::Named("e", &(e))]))?;
    Ok(())
}

/// Actualiza (o instala por primera vez) la copia gestionada.
pub fn update() -> Result<Update, String> {
    let managed = managed_path();
    let old = version_of(&managed);

    if managed.is_file() {
        // `-U` solo descarga si hay versión nueva; es el método oficial.
        let output = Command::new(&managed)
            .arg("-U")
            .output()
            .map_err(|e| crate::i18n::trf("no se pudo ejecutar yt-dlp -U: {e}", &[crate::i18n::Arg::Named("e", &(e))]))?;
        if !output.status.success() {
            // Una copia instalada por pip/apt no se puede autoactualizar;
            // se reinstala desde la release oficial.
            download_managed()?;
        }
    } else {
        download_managed()?;
    }

    let new = version_of(&managed).ok_or_else(|| {
        String::from(crate::i18n::tr("la copia nueva de yt-dlp no responde a --version"))
    })?;
    mark_checked();
    Ok(Update { old, new })
}

/// Errores típicos de un yt-dlp demasiado viejo (YouTube cambió algo).
pub fn looks_outdated(stderr: &str) -> bool {
    let text = stderr.to_ascii_lowercase();
    [
        "sign in to confirm",
        "not a bot",
        "unable to extract",
        "failed to extract",
        "nsig",
        "po token",
        "po_token",
        "requested format is not available",
        "unable to download video data",
        "http error 403",
    ]
    .iter()
    .any(|needle| text.contains(needle))
}

fn last_error_line(stderr: &str) -> String {
    stderr
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or(crate::i18n::tr("error desconocido"))
        .trim()
        .to_string()
}

/// Ejecuta yt-dlp y, si falla por un error de versión vieja, actualiza la
/// copia gestionada y reintenta una sola vez.
pub fn run(args: &[String]) -> Result<Output, String> {
    let output = command(args)
        .output()
        .map_err(|e| crate::i18n::trf("no se pudo ejecutar yt-dlp: {e}", &[crate::i18n::Arg::Named("e", &(e))]))?;
    if output.status.success() {
        return Ok(output);
    }

    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    if managed_path().is_file() && looks_outdated(&stderr) && update().is_ok() {
        let retry = command(args)
            .output()
            .map_err(|e| crate::i18n::trf("no se pudo ejecutar yt-dlp: {e}", &[crate::i18n::Arg::Named("e", &(e))]))?;
        if retry.status.success() {
            return Ok(retry);
        }
        return Err(last_error_line(&String::from_utf8_lossy(&retry.stderr)));
    }
    Err(last_error_line(&stderr))
}

/// Ejecuta sin reintento ni mensaje de error (miniaturas, tareas opcionales).
pub fn run_quiet(args: &[String]) {
    let _ = command(args).output();
}
