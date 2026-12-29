#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
root="$data/luma"
binary=./target/release/luma
if [[ ! -x "$binary" ]]; then binary=./luma; fi
if [[ ! -x "$binary" ]]; then
    echo 'Compila Luma primero con cargo build --release --locked.' >&2
    exit 1
fi
if [[ -e "$HOME/.local/bin/luma" && "$(readlink "$HOME/.local/bin/luma" || true)" != "$root/luma" ]]; then echo 'Existe un ejecutable con ese nombre'; exit 1; fi
install -d "$root/tools" "$HOME/.local/bin" "$data/applications" "$data/icons/hicolor/128x128/apps"
install -m 755 "$binary" "$root/luma.next"
mv "$root/luma.next" "$root/luma"
if [[ -x ./tools/adb ]]; then
    install -m 755 ./tools/adb "$root/tools/adb.next"
    mv "$root/tools/adb.next" "$root/tools/adb"
fi
install -m 644 ./{README.md,Avisos.txt,Vista.png} "$root"
if [[ -d ./tools/licencias ]]; then cp -R ./tools/licencias "$root/tools/"; fi
cp -R ./iPad ./ios "$root/"
install -m 644 ./Mac.md ./Windows.md "$root/"
if [[ -d ./Niri ]];then
    install -d "$root/Niri"
    install -m 644 ./Niri/{README.md,LICENSE,luma.patch} "$root/Niri/"
    if [[ -f ./Niri/niri-6970ce9.tar.gz ]]; then
        install -m 644 ./Niri/niri-6970ce9.tar.gz "$root/Niri/"
    fi
fi
install -m 644 ./assets/icon.png "$data/icons/hicolor/128x128/apps/com.luma.display.png"
if [[ ! -e "$HOME/.local/bin/luma" ]];then ln -s "$root/luma" "$HOME/.local/bin/luma";fi
cat > "$data/applications/com.luma.display.desktop" <<DESK
[Desktop Entry]
Type=Application
Version=1.0
Name=Luma
GenericName=Segunda pantalla
Comment=Extiende el escritorio al iPad, una tableta o un teléfono
Exec="$root/luma"
Icon=com.luma.display
Terminal=false
Categories=Utility;
Keywords=iPad;pantalla;monitor;USB;tableta;
StartupWMClass=com.luma.display
Actions=ExtendIPad;ShareWindow;

[Desktop Action ExtendIPad]
Name=Extender al iPad por USB-C
Exec="$root/luma" --extender-ipad

[Desktop Action ShareWindow]
Name=Compartir una ventana con el iPad
Exec="$root/luma" --ventana-ipad
DESK
if command -v desktop-file-validate >/dev/null; then desktop-file-validate "$data/applications/com.luma.display.desktop"; fi
if command -v update-desktop-database >/dev/null; then update-desktop-database "$data/applications"; fi
printf 'Luma se instaló para este usuario. Ábrela desde el menú de aplicaciones.\n'
