#!/bin/bash
# Separate session. No change to niri.service, its executable or config.
set -eu
bin="$HOME/.local/lib/luma-niri/niri"
unit=niri-luma.service
if systemctl --user -q is-active niri.service niri-luma.service graphical-session.target; then
    echo 'Ya hay una sesión gráfica abierta. Guarda tu trabajo y elige Niri + Luma al iniciar sesión.' >&2
    exit 1
fi
if [[ ! -x "$bin" ]] || ! "$bin" validate; then
    echo 'No se pudo validar la configuración con Niri + Luma. Arrancando Niri del sistema.' >&2
    exec /usr/bin/niri-session
fi
export XDG_CURRENT_DESKTOP=niri XDG_SESSION_DESKTOP=niri XDG_SESSION_TYPE=wayland
unset WAYLAND_DISPLAY WAYLAND_SOCKET DISPLAY NIRI_SOCKET NIRI_BACKEND
systemctl --user reset-failed "$unit" || :
systemctl --user import-environment
if command -v dbus-update-activation-environment >/dev/null; then
    dbus-update-activation-environment --all || :
fi
status=0
systemctl --user --wait start "$unit" || status=$?
systemctl --user start --job-mode=replace-irreversibly niri-shutdown.target || :
systemctl --user unset-environment WAYLAND_DISPLAY DISPLAY XDG_SESSION_TYPE XDG_CURRENT_DESKTOP NIRI_SOCKET XDG_SESSION_DESKTOP || :
exit "$status"
