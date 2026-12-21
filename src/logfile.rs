//! Registro de avisos y errores en `errores.log`.
//!
//! Guarda lo mismo que se ve en la interfaz, más los pánicos, para poder
//! revisar qué pasó cuando algo falla. Al llegar a 512 KB, el archivo anterior
//! pasa a `errores.log.1`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_BYTES: u64 = 512 * 1024;

/// Ruta del registro dentro de la carpeta de datos de APOLO.
pub fn path() -> PathBuf {
    crate::data_dir().join("errores.log")
}

/// Escribe una línea con la hora actual.
pub fn write(message: &str) {
    write_at(&path(), message);
}

/// Igual que `write`, en la ruta indicada (útil para las pruebas).
pub fn write_at(path: &Path, message: &str) {
    let message = message.trim();
    if message.is_empty() {
        return;
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    rotate_if_big(path);
    let line = format!("[{}] {message}\n", stamp());
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = file.write_all(line.as_bytes());
    }
}

fn rotate_if_big(path: &Path) {
    let big = std::fs::metadata(path)
        .map(|meta| meta.len() > MAX_BYTES)
        .unwrap_or(false);
    if big {
        let old = PathBuf::from(format!("{}.1", path.display()));
        let _ = std::fs::remove_file(&old);
        let _ = std::fs::rename(path, old);
    }
}

/// Guarda los pánicos en el registro antes de cerrar.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        write(&format!("PÁNICO: {info}"));
        previous(info);
    }));
}

/// Fecha y hora en UTC, sin dependencias externas.
fn stamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rest = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC",
        rest / 3600,
        (rest % 3600) / 60,
        rest % 60
    )
}

/// Días desde 1970 → año, mes y día (algoritmo de Howard Hinnant).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}
