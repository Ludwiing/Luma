# Niri + Luma · iPad por USB-C

Esta sesión experimental permite que Luma cree una pantalla virtual independiente a la derecha de tu escritorio en Niri. Convive con la sesión de Niri del sistema. Las dos leen tu configuración habitual.

## Instalar el complemento precompilado

1. Descarga e instala [Luma para Linux](https://github.com/Ludwiing/Luma/releases/tag/v0.3.1).
2. Si usas CachyOS x86_64 con Niri, systemd, SDDM, glibc 2.44 o posterior y libdisplay-info.so.3, descarga el [complemento Niri + Luma](https://github.com/Ludwiing/Luma/releases/download/v0.3.1/Luma-v0.3.1-Niri-CachyOS-x86_64.tar.gz). Si ya tienes esta sesión instalada y funciona, puedes seguir usándola.
3. Extrae el archivo, abre una terminal en la carpeta `Luma-Niri` y consulta `INSTALAR.md`. Ejecuta `./niri validate` y luego `bash instalar.sh` como usuario habitual. El instalador pide autorización para añadir la entrada de acceso.
4. Pasa a [Primera conexión](#primera-conexión). Si tu sistema requiere otra compilación, están disponibles las [fuentes completas del complemento con sus dependencias](https://github.com/Ludwiing/Luma/releases/download/v0.3.1/Luma-v0.3.1-Niri-fuentes.tar.zst).

## Instalación desde el código fuente

El instalador está orientado a CachyOS x86_64 con Niri, systemd de usuario y SDDM. Comprueba que el selector de sesiones lee `/usr/local/share/wayland-sessions`. Necesitas Git, Rust estable y las [dependencias de compilación de Niri](https://github.com/djmaze/niri/blob/6970ce9ac4d215921ba4383367dd819464e54f91/docs/wiki/Getting-Started.md#building).

Primero [compila e instala Luma](../README.md#primeros-pasos-en-linux). Para instalar el compositor, ejecuta estos comandos desde la raíz del proyecto. Utiliza una copia de Niri independiente de la del sistema.

```sh
mkdir -p target
git clone --no-checkout https://github.com/djmaze/niri.git target/niri-luma
git -C target/niri-luma checkout --detach 6970ce9ac4d215921ba4383367dd819464e54f91
git -C target/niri-luma apply "$PWD/Niri/luma.patch"
(
  cd target/niri-luma || exit 1
  NIRI_BUILD_COMMIT=6970ce9-modified CARGO_PROFILE_RELEASE_LTO=false \
  CARGO_PROFILE_RELEASE_DEBUG=0 CARGO_PROFILE_RELEASE_OPT_LEVEL=2 \
  CARGO_PROFILE_RELEASE_STRIP=debuginfo CARGO_TARGET_DIR="$PWD/target" \
  cargo build --release --locked --bin niri
) && install -m 755 target/niri-luma/target/release/niri Niri/niri
bash Niri/instalar.sh
```

El instalador verifica la configuración con el compositor nuevo. Instala el ejecutable para el usuario en `~/.local/lib/luma-niri` y añade el servicio `niri-luma.service`. Solicita autenticación para añadir dos archivos de acceso en `/usr/local/share/wayland-sessions`. El servicio se inicia al entrar en **Niri + Luma**. Si otro usuario carece del lanzador personal, la entrada abre la sesión habitual.

Si ya tienes un paquete de Linux con el ejecutable `Niri/niri`, puedes omitir la compilación. Ejecuta `bash instalar-linux.sh` y `bash Niri/instalar.sh` desde la carpeta Luma.

## Primera conexión

1. **Extender escritorio** es la primera opción en ambas sesiones. Si el botón dice **Cómo extender**, guarda tu trabajo y cierra la sesión de Linux. En el selector de sesiones de SDDM elige **Niri + Luma** e inicia sesión. SDDM puede recordar tu elección. Bloquear el equipo mantiene la misma sesión.
2. En el iPad, abre el atajo **Luma** o ejecuta `python3 ~/Documents/luma.py` en **a-Shell mini**. Orienta la tableta en horizontal y mantén el visor en primer plano.
3. Conecta el cable USB-C de datos y abre **Luma** en el ordenador. Elige **USB-C → Extender escritorio → Conectar**. También puedes usar la acción **Extender al iPad por USB-C** del lanzador o `luma --extender-ipad` con un solo iPad conectado.
4. La nueva pantalla aparece a la derecha. Al principio puede verse únicamente el fondo. Arrastra una ventana hacia la derecha. También puedes usar los atajos que tengas asignados a `move-column-to-monitor-right` y `move-column-to-monitor-left`.
5. Pulsa **Desconectar** para retirar la pantalla temporal. El escritorio de Linux sigue abierto. El visor puede permanecer listo para otra conexión.

Luma 0.3 inicia la extensión con un límite de 1920 píxeles en el lado mayor y 60 fps. Para el iPad Pro de 13 pulgadas son 1920 × 1440 y escala 1,5. Puedes probar la resolución automática y más frecuencia antes de conectar. La velocidad real depende del contenido, el cable, la GPU, la CPU y el visor.

## Volver al escritorio habitual

Para volver a la versión de CachyOS basta con guardar el trabajo, cerrar la sesión y elegir **Niri** en SDDM. El programa y el servicio originales permanecen instalados. Esta versión no cambia el controlador NVIDIA ni fuerza conexiones físicas. No necesita cargar VKMS para crear el monitor.

Si existe `~/.config/niri` y es la primera instalación, el instalador guarda una copia en `~/.local/state/luma/niri-antes-FECHA-HORA/niri`. El instalador no modifica la configuración original. La copia puede contener datos personales. Consérvala en privado.

## Comprobación y recuperación

- **El botón dice Cómo extender.** Ejecuta `niri-luma msg -j version`. La propiedad `compositor` debe contener `6970ce9-modified`. Si solo aparece en `cli`, comprueba la sesión elegida al entrar. Ejecutar Luma de nuevo dentro de esa sesión no sustituye al compositor. En la sesión compatible, `luma --doctor` muestra `niri-headless` y el botón cambia a **Conectar**.
- **No aparece Niri + Luma en SDDM.** Si el selector no ha actualizado su lista, reinicia el equipo después de guardar tu trabajo. Como alternativa avanzada, desde una consola de texto y sin ninguna sesión gráfica abierta, ejecuta `~/.local/bin/niri-luma-session`. No lances este programa desde el escritorio activo.
- **Hay una pantalla sobrante tras un cierre forzado.** Consulta `niri-luma msg outputs`. Si has identificado la salida creada por Luma, por ejemplo `HEADLESS-1`, puedes retirarla con `niri-luma msg remove-virtual-output HEADLESS-1`. Nunca retires otra salida sin verificar su nombre.
- **Problemas al entrar.** Elige **Niri** en el selector original. Consulta `journalctl --user -b -u niri-luma.service` y valida tu configuración con `niri-luma validate`.

## Pruebas y alcance

La sesión aislada de prueba usó el mismo binario instalado y dos salidas de Niri. Luma creó la segunda, movimos una ventana animada a ella y se transmitió a un iPad Pro M4 real por USB. El visor confirmó unos 60 cuadros por segundo durante la muestra a 1920 × 1440. Al cerrar Luma solo quedó la salida inicial. El ensayo aislado utilizó renderizado por software. Continúa pendiente la prueba de un nuevo inicio de sesión de SDDM con NVIDIA en la pantalla física. La frecuencia nativa del iPad no está garantizada.

## Origen de los cambios

El [parche de Luma](luma.patch) se aplica a la [revisión 6970ce9 de djmaze/niri](https://github.com/djmaze/niri/tree/6970ce9ac4d215921ba4383367dd819464e54f91) y mantiene la [licencia de Niri](LICENSE). Los cambios del 29 de diciembre de 2026 conservan el orden de los monitores físicos, notifican la retirada de una salida, validan la frecuencia y permiten capturar en sesiones de prueba sin monitor físico. Luma comprueba la versión del compositor activo antes de solicitar una salida.
