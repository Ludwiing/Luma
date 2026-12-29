#!/bin/bash
# Install per-user compositor and launcher. Leave the stock service untouched.
set -euo pipefail
cd -- "$(dirname -- "$0")"
dir="$HOME/.local/lib/luma-niri"
entry=/usr/local/share/wayland-sessions
units="$HOME/.config/systemd/user"
if [[ $(id -u) = 0 ]];then echo 'Ejecuta este instalador con tu usuario de escritorio.' >&2; exit 1;fi
if [[ ! -x ./niri ]]; then
    echo 'Primero compila el ejecutable Niri/niri según Niri/README.md.' >&2
    exit 1
fi
if ! [[ -x /usr/bin/niri-session && -f /usr/lib/systemd/user/niri-shutdown.target ]];then
  echo 'Este instalador necesita Niri con systemd y SDDM en CachyOS.' >&2;exit 1
fi
check_file() {
  if [[ -e "$2" || -L "$2" ]] && ! cmp -s "$1" "$2"; then
    printf 'Se ha conservado el archivo existente %s. Confirma su origen antes de actualizar.\n' "$2" >&2
    exit 1
  fi
}
check_file niri "$dir/niri"
check_file niri "$HOME/.local/bin/niri-luma"
check_file sesion/usuario.sh "$HOME/.local/bin/niri-luma-session"
check_file sesion/niri-luma.service "$units/niri-luma.service"
check_file sesion/niri-luma.desktop "$entry/niri-luma.desktop"
check_file sesion/niri-luma-session "$entry/niri-luma-session"
./niri validate
if [[ ! -e "$dir/niri" && -d "$HOME/.config/niri" ]];then
  backup="$HOME/.local/state/luma/niri-antes-$(date +%Y%m%d-%H%M%S)"
  install -d -m 700 "$backup"
  cp -a "$HOME/.config/niri" "$backup/niri"
  diff -qr "$HOME/.config/niri" "$backup/niri"
  printf 'Copia de seguridad en %s\n' "$backup"
fi
install -d "$dir" "$HOME/.local/bin" "$units"
if [[ ! -e "$dir/niri" ]];then install -m755 niri "$dir/niri";fi
install -m644 LICENSE luma.patch "$dir/"
if [[ ! -e "$HOME/.local/bin/niri-luma" ]];then ln -s "$dir/niri" "$HOME/.local/bin/niri-luma";fi
install -m755 sesion/usuario.sh "$HOME/.local/bin/niri-luma-session"
install -m644 sesion/niri-luma.service "$units/niri-luma.service"
systemd-analyze --user verify niri-luma.service
systemctl --user daemon-reload
if ! [[ -x "$entry/niri-luma-session" && -f "$entry/niri-luma.desktop" ]];then
  pkexec /usr/bin/install -D -m 0755 -t "$entry" "$PWD/sesion/niri-luma-session" "$PWD/sesion/niri-luma.desktop"
fi
cmp sesion/niri-luma-session "$entry/niri-luma-session"
cmp sesion/niri-luma.desktop "$entry/niri-luma.desktop"
printf 'Listo. Guarda tu trabajo y selecciona Niri + Luma en la próxima pantalla de acceso.\n'
