//! Puente mínimo con la actividad de Android por JNI.
//!
//! winit entrega el `AndroidApp` una sola vez, en `android_main`; aquí se
//! guardan sus punteros para que los demás módulos puedan preguntarle cosas al
//! sistema (insets, permisos) sin dependencias nuevas.

use jni::objects::JObject;
use jni::JavaVM;
use std::sync::OnceLock;
use winit::platform::android::activity::AndroidApp;

/// `(JavaVM, Activity)` del proceso.
static APP: OnceLock<(usize, usize)> = OnceLock::new();

pub fn init(app: &AndroidApp) {
    let _ = APP.set((app.vm_as_ptr() as usize, app.activity_as_ptr() as usize));
}

/// Ejecuta `f` con un `JNIEnv` enganchado a este hilo y la actividad.
pub fn with_env<T>(
    f: impl FnOnce(&mut jni::JNIEnv, &JObject) -> jni::errors::Result<T>,
) -> Option<T> {
    let &(vm, activity) = APP.get()?;
    // El `JavaVM` y la actividad los cede winit y viven todo el proceso: solo se
    // envuelven para poder llamarlos, no se destruyen aquí.
    let vm = unsafe { JavaVM::from_raw(vm as *mut jni::sys::JavaVM) }.ok()?;
    let mut env = vm.attach_current_thread().ok()?;
    let activity = unsafe { JObject::from_raw(activity as jni::sys::jobject) };
    f(&mut env, &activity).ok()
}

/// Nivel de API de Android (0 si aún no se puede leer).
pub fn sdk_version() -> i32 {
    with_env(|env, _| {
        env.get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?
            .i()
    })
    .unwrap_or(0)
}
