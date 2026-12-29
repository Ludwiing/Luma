#!/bin/bash
# Desde un checkout de Luma v0.3.1 en un runner macOS con Xcode y rustup:
#   bash /ruta/pack-macos.sh
# Se puede cambiar el directorio de salida con OUTPUT_DIR. No publica ni sube nada.
set -euo pipefail
umask 022

die() { printf 'Error. %s\n' "$*" >&2; exit 1; }
[[ "$(uname -s)" == Darwin ]] ||
    die 'Ejecuta este script en macOS con las herramientas de Xcode.'

version=0.3.1
revision=f005108bf12e60e80452fd20bd4ad4e6b9c8294e
name="Luma-v$version-macOS-universal"
output=${OUTPUT_DIR:-"$PWD/dist"}
git cat-file -e "$revision^{commit}" 2>/dev/null ||
    die 'No está disponible el commit de v0.3.1. Usa actions/checkout con ref v0.3.1.'
for tool in rustup xcrun plutil sips iconutil codesign ditto zip shasum; do
    command -v "$tool" >/dev/null || die "Falta $tool."
done

# Se construye el objeto de Git exacto, incluso si el checkout incluye archivos locales.
temp=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/luma-mac.XXXXXXXX")
trap 'rm -rf -- "$temp"' EXIT
src="$temp/source"
package="$temp/$name"
app="$package/Luma.app"
bin="$app/Contents/MacOS/Luma"
resources="$app/Contents/Resources"
icons="$temp/Luma.iconset"
mkdir -p "$src" "$resources" "$app/Contents/MacOS" "$icons"
git archive --format=tar "$revision" | tar -xf - -C "$src"
grep -Fxq "version = \"$version\"" "$src/Cargo.toml" || die 'Versión de Cargo inesperada.'

export MACOSX_DEPLOYMENT_TARGET=13.0
SDKROOT=$(xcrun --sdk macosx --show-sdk-path)
export SDKROOT
xcrun --sdk macosx --show-sdk-version
xcrun --sdk macosx clang --version
for arch in arm64 x86_64; do
    xcrun --sdk macosx clang -target "$arch-apple-macos$MACOSX_DEPLOYMENT_TARGET" \
        -isysroot "$SDKROOT" -fsyntax-only -fobjc-arc -fobjc-arc-exceptions \
        -fobjc-exceptions -Wall -Wextra "$src/src/mac_display.m"
done

arm=aarch64-apple-darwin
intel=x86_64-apple-darwin
case "$(uname -m)" in
    arm64) native="$arm" ;;
    x86_64) native="$intel" ;;
    *) die 'Arquitectura de compilación desconocida.' ;;
esac
rustup toolchain install stable --profile minimal --no-self-update
rustup target add --toolchain stable "$arm" "$intel"
rustup run stable rustc --version
export CARGO_TARGET_DIR="$temp/target"
# Cargo utiliza un separador ASCII para preservar espacios en rutas. El último
# prefijo coincidente tiene prioridad. Ocultamos también las rutas de dependencias.
flags="--remap-path-prefix=$HOME=/builder"
flags+=$'\x1f'"--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo"
flags+=$'\x1f'"--remap-path-prefix=$(cd "$temp" && pwd -P)=/build"
flags+=$'\x1f'"--remap-path-prefix=$temp=/build"
export CARGO_ENCODED_RUSTFLAGS="$flags"
(
    cd "$src"
    rustup run stable cargo build --locked --release --bin luma --target "$arm" --target "$intel"
    rustup run stable cargo test --locked --release --bin luma --target "$native"
)

xcrun lipo -create "$CARGO_TARGET_DIR/$arm/release/luma" \
    "$CARGO_TARGET_DIR/$intel/release/luma" -output "$bin"
chmod 755 "$bin"
xcrun lipo -archs "$bin"
xcrun lipo "$bin" -verify_arch arm64 x86_64
xcrun otool -arch all -L "$bin" > "$temp/libraries.txt"
if grep -E '^[[:space:]]+(/opt/homebrew/|/usr/local/|/Users/|/private/|@rpath/)' "$temp/libraries.txt" >/dev/null; then
    die 'El ejecutable enlaza una biblioteca externa que requiere revisión.'
fi
for path in "$HOME/" "$temp/" "$(cd "$temp" && pwd -P)/"; do
    if LC_ALL=C grep -aFq "$path" "$bin"; then
        die 'El ejecutable aún contiene una ruta del entorno de compilación.'
    fi
done

icon="$src/ios/Luma/Assets.xcassets/AppIcon.appiconset/AppIcon.png"
for points in 16 32 128 256 512; do
    retina=$((points * 2))
    sips -z "$points" "$points" "$icon" --out "$icons/icon_${points}x${points}.png" >/dev/null
    sips -z "$retina" "$retina" "$icon" --out "$icons/icon_${points}x${points}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$resources/Luma.icns"

# El Finder usa Launch Services y no importa el PATH de la terminal.
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>es</string>
  <key>CFBundleDisplayName</key><string>Luma</string>
  <key>CFBundleExecutable</key><string>Luma</string>
  <key>CFBundleIconFile</key><string>Luma.icns</string>
  <key>CFBundleIdentifier</key><string>dev.luma.desktop</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>Luma</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>301</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
  <key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
  <key>LSEnvironment</key>
  <dict><key>PATH</key><string>/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin:/usr/local/bin</string></dict>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSLocalNetworkUsageDescription</key>
  <string>Luma usa la red local para compartir la pantalla con tu tableta o teléfono y transferir el visor por Wi-Fi.</string>
</dict>
</plist>
PLIST
plutil -lint "$app/Contents/Info.plist"

mkdir -p "$package/assets" "$package/tools"
cp "$src/Mac.md" "$src/Avisos.txt" "$package/"
cp "$src/assets/"*.txt "$package/assets/"
cp -R "$src/tools/licencias" "$package/tools/"
cp -R "$src/ios" "$src/iPad" "$package/"
cat > "$package/LEEME.md" <<'GUIDE'
# Luma 0.3.1 para Mac

El ZIP contiene la aplicación universal para Apple Silicon e Intel. El mínimo configurado es macOS 13. Las herramientas externas pueden exigir una versión más reciente. Para ejecutar Luma en el Mac puedes omitir la compilación de [Mac.md](Mac.md).

## Antes de abrir

1. Comprueba la procedencia del ZIP y su suma SHA-256. La firma local ad hoc permite comprobar la integridad del paquete, pero no acredita la identidad del autor. Esta versión carece de Developer ID y de notarización de Apple. Si macOS la bloquea, consulta la [guía de seguridad de Apple](https://support.apple.com/es-es/102445). Si tienes dudas sobre el origen del archivo, no lo abras.
2. Arrastra **Luma.app** a **Aplicaciones**. Instala FFmpeg con entrada AVFoundation y codificador MJPEG. Si usas [Homebrew](https://brew.sh/es/), ejecuta `brew install ffmpeg` en Terminal. Comprueba el dispositivo con `ffmpeg -hide_banner -devices | grep avfoundation`.
3. Elige la conexión. Las herramientas indicadas se instalan por separado.

| Conexión | Preparación |
| --- | --- |
| iPad o iPhone por USB | Ejecuta `brew install libimobiledevice libusbmuxd`. Conecta un cable de datos y autoriza tu Mac en el dispositivo. Para iPad instala a-Shell mini y usa **Preparar iPad → Copiar por USB**. Abre a-Shell mini, ejecuta `python3 ~/Documents/luma.py` y deja el visor en primer plano. Si falta `afcclient` puedes copiar [luma.py](iPad/luma.py) a Documentos de a-Shell mini desde Archivos. Para iPhone o una app independiente consulta el [proyecto de Xcode](ios/README.md). |
| Android por USB | Ejecuta `brew install --cask android-platform-tools`. Habilita la depuración USB y autoriza la clave solo en tu propio ordenador. Desactiva la depuración cuando dejes de usarla. |
| Wi-Fi | Abre el QR de Luma en el navegador de la tableta. Usa una red privada de confianza. El tráfico HTTP y WebSocket viaja sin cifrar. |

## Primera conexión

Abre **Luma**, selecciona el dispositivo o la red, elige **Patrón de prueba** y pulsa **Conectar**. Después prueba una pantalla real. Si macOS lo solicita, concede acceso a la [grabación de pantalla](https://support.apple.com/es-es/guide/mac-help/mchld6aa7d23/mac) al programa indicado y reinícialo. Para Wi-Fi también puede solicitar permiso de red local.

**Extender escritorio** usa una interfaz no pública de CoreGraphics. Su disponibilidad depende del Mac y de la versión de macOS. Empieza con 1920 píxeles y 60 fps. Comprueba en Ajustes del Sistema → Pantallas que aparece **Luma** y arrastra una ventana al nuevo monitor. Si la extensión falla, prueba a compartir una pantalla existente. Pulsa **Desconectar** antes de conectar o retirar monitores.

El Finder busca FFmpeg en las rutas habituales de Homebrew. Si usas otra instalación, abre Terminal en un entorno que encuentre `ffmpeg` y ejecuta `/Applications/Luma.app/Contents/MacOS/Luma`. Añade `--doctor` para ver el diagnóstico local sin iniciar una sesión.

## Alcance de esta compilación

El empaquetado comprueba el enlace de las dos arquitecturas, ejecuta las pruebas unitarias predeterminadas en la arquitectura del equipo de compilación y verifica la firma tras extraer el ZIP. La captura, los permisos, el monitor virtual, el receptor de iOS y el funcionamiento de la aplicación necesitan pruebas en equipos reales.

Se conservan las notas originales de [Mac.md](Mac.md) y [Avisos.txt](Avisos.txt) de la etiqueta v0.3.1. El ZIP incluye las licencias de terceros y los fuentes opcionales del visor para iPad y iPhone. Las instrucciones de Niri en la guía del iPad solo se aplican a Linux.
GUIDE

codesign --force --sign - --timestamp=none "$app"
codesign --verify --strict --all-architectures --verbose=2 "$app"

# -X elimina la identificación de usuario y grupo. El ZIP conserva el bit ejecutable.
archive="$temp/$name.zip"
(cd "$temp" && COPYFILE_DISABLE=1 zip -Xqr "$archive" "$name")
ditto -x -k "$archive" "$temp/check"
unpacked="$temp/check/$name/Luma.app"
[[ -x "$unpacked/Contents/MacOS/Luma" && -s "$unpacked/Contents/Resources/Luma.icns" ]] ||
    die 'Falta el ejecutable o el icono al descomprimir.'
xcrun lipo "$unpacked/Contents/MacOS/Luma" -verify_arch arm64 x86_64
codesign --verify --strict --all-architectures --verbose=2 "$unpacked"
mkdir -p "$output"
mv "$archive" "$output/$name.zip"
(cd "$output" && shasum -a 256 "$name.zip")
