//! Márgenes que ocupan la barra de estado y la barra de gestos.
//!
//! Android 15 (target 35) dibuja las apps a pantalla completa y deja en manos
//! de la aplicación dejar libre la zona de las barras del sistema. winit no
//! expone esos márgenes, así que se piden a la actividad por JNI.

use jni::objects::JValue;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

/// Márgenes ya leídos `(arriba, abajo)`, en píxeles físicos.
static CACHE: OnceLock<(i32, i32)> = OnceLock::new();

/// Intentos de lectura mientras la ventana aún no ha repartido sus insets.
static TRIES: AtomicU8 = AtomicU8::new(0);

/// Márgenes en píxeles físicos. `None` si todavía no se conocen y conviene
/// volver a preguntar en el siguiente frame.
pub fn insets() -> Option<(i32, i32)> {
    if let Some(&value) = CACHE.get() {
        return Some(value);
    }
    if TRIES.load(Ordering::Relaxed) >= 5 {
        return Some((0, 0));
    }
    TRIES.fetch_add(1, Ordering::Relaxed);

    let Some(value) = crate::android_sys::with_env(query) else {
        return Some((0, 0));
    };
    if value.0 > 0 || value.1 > 0 {
        let _ = CACHE.set(value);
    }
    Some(value)
}

fn query(
    env: &mut jni::JNIEnv,
    activity: &jni::objects::JObject,
) -> jni::errors::Result<(i32, i32)> {
    let window = env
        .call_method(activity, "getWindow", "()Landroid/view/Window;", &[])?
        .l()?;
    let decor = env
        .call_method(&window, "getDecorView", "()Landroid/view/View;", &[])?
        .l()?;
    let insets = env
        .call_method(
            &decor,
            "getRootWindowInsets",
            "()Landroid/view/WindowInsets;",
            &[],
        )?
        .l()?;
    if insets.is_null() {
        return Ok((0, 0));
    }

    if crate::android_sys::sdk_version() >= 30 {
        // `WindowInsets.Type.systemBars()` = barra de estado + navegación.
        let mask = env
            .call_static_method("android/view/WindowInsets$Type", "systemBars", "()I", &[])?
            .i()?;
        let values = env
            .call_method(
                &insets,
                "getInsets",
                "(I)Landroid/graphics/Insets;",
                &[JValue::Int(mask)],
            )?
            .l()?;
        if values.is_null() {
            return Ok((0, 0));
        }
        Ok((
            env.get_field(&values, "top", "I")?.i()?,
            env.get_field(&values, "bottom", "I")?.i()?,
        ))
    } else {
        // Antes de Android 11 solo existen estos (obsoletos pero válidos).
        Ok((
            env.call_method(&insets, "getSystemWindowInsetTop", "()I", &[])?
                .i()?,
            env.call_method(&insets, "getSystemWindowInsetBottom", "()I", &[])?
                .i()?,
        ))
    }
}
