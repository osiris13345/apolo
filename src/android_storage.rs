//! Acceso a la música del teléfono.
//!
//! Android moderno no deja leer `/sdcard/Music` ni con el permiso de audio
//! `READ_MEDIA_AUDIO` (probado en el ZY22C4897V: `ls` y `cat` dan «Permission
//! denied»), así que para escanear por ruta hace falta el acceso a todos los
//! archivos, que se concede en Ajustes del sistema. En versiones anteriores a
//! Android 11 basta con `READ_EXTERNAL_STORAGE`, que sí se pide con un diálogo.

use jni::objects::{JObject, JValue};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Para no abrir Ajustes dos veces seguidas si se pulsa el botón repetido.
static ULTIMA_PETICION: Mutex<Option<Instant>> = Mutex::new(None);

fn sdk() -> i32 {
    crate::android_sys::sdk_version()
}

/// `true` si la app ya puede leer la música del teléfono.
pub fn concedido() -> bool {
    if sdk() >= 30 {
        // `Environment.isExternalStorageManager()`
        crate::android_sys::with_env(|env, _| {
            env.call_static_method(
                "android/os/Environment",
                "isExternalStorageManager",
                "()Z",
                &[],
            )?
            .z()
        })
        .unwrap_or(false)
    } else {
        crate::android_sys::with_env(|env, activity| {
            let name = env.new_string("android.permission.READ_EXTERNAL_STORAGE")?;
            let code = env
                .call_method(
                    activity,
                    "checkSelfPermission",
                    "(Ljava/lang/String;)I",
                    &[JValue::Object(&name)],
                )?
                .i()?;
            Ok(code == 0)
        })
        .unwrap_or(false)
    }
}

/// Pide el acceso: abre los Ajustes de la app (Android 11+) o el diálogo del
/// permiso (antes). Como mucho una vez cada 15 s.
pub fn solicitar() {
    if concedido() {
        return;
    }
    let Ok(mut ultima) = ULTIMA_PETICION.lock() else {
        return;
    };
    if ultima.is_some_and(|at| at.elapsed() < Duration::from_secs(15)) {
        return;
    }
    *ultima = Some(Instant::now());
    drop(ultima);

    if sdk() >= 30 {
        crate::android_sys::with_env(|env, activity| {
            let package = env
                .call_method(activity, "getPackageName", "()Ljava/lang/String;", &[])?
                .l()?;
            let package: String = env.get_string(&package.into())?.into();
            let uri = env.new_string(format!("package:{package}"))?;
            let uri = env
                .call_static_method(
                    "android/net/Uri",
                    "parse",
                    "(Ljava/lang/String;)Landroid/net/Uri;",
                    &[JValue::Object(&uri)],
                )?
                .l()?;
            let action = env.new_string("android.settings.MANAGE_APP_ALL_FILES_ACCESS_PERMISSION")?;
            let intent = env.new_object(
                "android/content/Intent",
                "(Ljava/lang/String;Landroid/net/Uri;)V",
                &[JValue::Object(&action), JValue::Object(&uri)],
            )?;
            let opened = env.call_method(
                activity,
                "startActivity",
                "(Landroid/content/Intent;)V",
                &[JValue::Object(&intent)],
            );
            match opened {
                Ok(_) => Ok(()),
                Err(_) => {
                    // Algún sistema no tiene esa pantalla: la lista general.
                    if env.exception_check().unwrap_or(false) {
                        let _ = env.exception_clear();
                    }
                    let action = env.new_string("android.settings.MANAGE_ALL_FILES_ACCESS_PERMISSION")?;
                    let intent = env.new_object(
                        "android/content/Intent",
                        "(Ljava/lang/String;)V",
                        &[JValue::Object(&action)],
                    )?;
                    env.call_method(
                        activity,
                        "startActivity",
                        "(Landroid/content/Intent;)V",
                        &[JValue::Object(&intent)],
                    )?;
                    Ok(())
                }
            }
        });
    } else {
        crate::android_sys::with_env(|env, activity| {
            let array = env.new_object_array(1, "java/lang/String", JObject::null())?;
            let name = env.new_string("android.permission.READ_EXTERNAL_STORAGE")?;
            env.set_object_array_element(&array, 0, &name)?;
            let array = JObject::from(array);
            env.call_method(
                activity,
                "requestPermissions",
                "([Ljava/lang/String;I)V",
                &[JValue::Object(&array), JValue::Int(1)],
            )?;
            Ok(())
        });
    }
}

/// Se consume una sola vez, cuando ya hay acceso: sirve para escanear solo, sin
/// que el usuario tenga que pulsar nada.
pub fn pedir_escaneo_inicial() -> bool {
    static HECHO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !concedido() {
        return false;
    }
    !HECHO.swap(true, std::sync::atomic::Ordering::Relaxed)
}

/// Carpetas donde suele estar la música del teléfono, solo las que existen.
pub fn music_dirs() -> Vec<PathBuf> {
    [
        "/sdcard/Music",
        "/storage/emulated/0/Music",
        "/sdcard/Download",
        "/storage/emulated/0/Download",
    ]
    .into_iter()
    .map(PathBuf::from)
    .filter(|path| path.is_dir())
    .collect()
}
