#!/usr/bin/env bash
# Compila el APK de APOLO para Android (arm64) sin exportar nada a mano.
#
#   ./android-build.sh             # APK de depuración
#   ./android-build.sh --release   # APK de release
#
# Necesita el SDK y el NDK de Android (por defecto en ~/Android/Sdk; se puede
# cambiar con ANDROID_HOME / ANDROID_NDK_HOME) y `cargo apk`
# (`cargo install cargo-apk`). El APK queda en target/debug/apk/.
set -euo pipefail
cd "$(dirname "$0")"

SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}}"
if [ ! -d "$SDK" ]; then
    echo "No encuentro el SDK de Android en $SDK (define ANDROID_HOME)." >&2
    exit 1
fi

if [ -n "${ANDROID_NDK_HOME:-}" ]; then
    NDK="$ANDROID_NDK_HOME"
else
    NDK="$(find "$SDK/ndk" -maxdepth 1 -mindepth 1 -type d 2>/dev/null | sort -V | tail -1 || true)"
fi
if [ -z "${NDK:-}" ] || [ ! -d "$NDK" ]; then
    echo "No hay NDK instalado en $SDK/ndk." >&2
    exit 1
fi

if ! command -v cargo-apk >/dev/null 2>&1 && ! cargo apk version >/dev/null 2>&1; then
    echo "Falta cargo-apk: cargo install cargo-apk" >&2
    exit 1
fi

API=24
NDK_BIN="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
SYSROOT="$NDK/toolchains/llvm/prebuilt/linux-x86_64/sysroot/usr/lib/aarch64-linux-android"

# Oboe (el backend de audio de Android) se compila con el compilador de C++,
# y su build script lo pide sin nivel de API: se le dejan alias a mano.
WRAPPERS="$SDK/ndk-wrappers"
mkdir -p "$WRAPPERS"
for tool in clang clang++; do
    ln -sf "$NDK_BIN/aarch64-linux-android$API-$tool" "$WRAPPERS/aarch64-linux-android-$tool"
done

export ANDROID_HOME="$SDK"
export ANDROID_NDK_HOME="$NDK"
export PATH="$WRAPPERS:$NDK_BIN:$SDK/platform-tools:$PATH"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$NDK_BIN/aarch64-linux-android$API-clang"
export CC_aarch64_linux_android="$NDK_BIN/aarch64-linux-android$API-clang"
export CXX_aarch64_linux_android="$NDK_BIN/aarch64-linux-android$API-clang++"
export AR_aarch64_linux_android="$NDK_BIN/llvm-ar"
export RANLIB_aarch64_linux_android="$NDK_BIN/llvm-ranlib"

# libc++ estática: enlazada como dinámica, el APK muere al cargar porque no
# encuentra __cxa_pure_virtual (Oboe es C++ y el .so no declara NEEDED).
# max-page-size=16384: exigido por Android 15 al compilar con target 35.
export RUSTFLAGS="-C link-arg=$SYSROOT/libc++_static.a -C link-arg=$SYSROOT/libc++abi.a -C link-arg=-Wl,-z,max-page-size=16384"

exec cargo apk build --lib "$@"
