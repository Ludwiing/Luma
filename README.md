# Luma · Segunda pantalla

Luma convierte una tableta o un teléfono en un monitor auxiliar. La aplicación de escritorio está escrita en Rust. El visor funciona en el navegador, con un receptor nativo opcional para el cable de iPad y iPhone. El ratón y el teclado del ordenador siguen controlando las ventanas.

## [Descargar Luma 0.3.1](https://github.com/Ludwiing/Luma/releases/tag/v0.3.1)

| Sistema | Descarga directa | Cómo instalar |
| --- | --- | --- |
| Windows x64 | [Instalador MSI](https://github.com/Ludwiing/Luma/releases/download/v0.3.1/Luma-v0.3.1-Windows-x64.msi) · [ZIP portátil](https://github.com/Ludwiing/Luma/releases/download/v0.3.1/Luma-v0.3.1-Windows-x64-portable.zip) | Abre el MSI o extrae el ZIP y ejecuta `Luma.exe`. |
| Debian y Ubuntu x86_64 | [Paquete .deb](https://github.com/Ludwiing/Luma/releases/download/v0.3.1/Luma-v0.3.1-Linux-amd64.deb) | Abre el archivo con el instalador de paquetes. |
| Linux x86_64, incluido CachyOS | [Archivo .tar.gz](https://github.com/Ludwiing/Luma/releases/download/v0.3.1/Luma-v0.3.1-Linux-x86_64.tar.gz) | Extrae la carpeta y ejecuta `bash instalar-linux.sh` dentro de ella. |
| macOS 13 o posterior, Intel y Apple Silicon | [Aplicación universal](https://github.com/Ludwiing/Luma/releases/download/v0.3.1/Luma-v0.3.1-macOS-universal.zip) | Extrae el ZIP y arrastra **Luma.app** a Aplicaciones. [Guía de Mac](Mac.md). |
| iPad con a-Shell mini | [Visor USB](https://github.com/Ludwiing/Luma/releases/download/v0.3.1/luma.py) | También puedes usar **Preparar iPad → Copiar por USB**. [Guía del iPad](iPad/README.md). |

Necesitas FFmpeg para transmitir vídeo. El paquete Debian lo incluye como dependencia. Los paquetes de Linux requieren glibc 2.35 o posterior. Los binarios de Windows no tienen firma Authenticode. La app de Mac tiene firma local ad hoc y carece de notarización de Apple. [Ver requisitos, notas de versión y sumas SHA-256](https://github.com/Ludwiing/Luma/releases/tag/v0.3.1).

**Niri y CachyOS.** Para extender el escritorio, consulta la [guía de Niri + Luma](Niri/README.md). El [complemento opcional](https://github.com/Ludwiing/Luma/releases/download/v0.3.1/Luma-v0.3.1-Niri-CachyOS-x86_64.tar.gz) necesita glibc 2.44 o posterior y libdisplay-info.so.3. Instala la aplicación principal primero. Si ya tienes la sesión Niri + Luma disponible, puedes conservarla.

![Ventana de Luma](Vista.png)

## Primeros pasos en Linux

Si descargaste un ejecutable, ya puedes pasar a [conectar el iPad](#ipad-por-usb-c-en-cachyos) o [elegir otra conexión](#conexiones). Si prefieres compilar, necesitas Rust estable con Cargo, un compilador de C y las bibliotecas de desarrollo de tu escritorio. El [visor de iPad por USB-C](iPad/README.md) funciona con a-Shell mini sin necesidad de un Mac.

```sh
git clone https://github.com/Ludwiing/Luma.git
cd Luma
cargo build --release --locked
./target/release/luma --doctor
./target/release/luma
```

Para añadir Luma al menú de aplicaciones, ejecuta `bash instalar-linux.sh` después de compilar. El instalador usa `target/release/luma` y crea un acceso en `~/.local/bin/luma`. La sesión virtual de Niri se instala por separado.

- [Preparar el iPad](iPad/README.md) · [Extender el escritorio en Niri](Niri/README.md)
- [Windows](Windows.md) · [macOS](Mac.md) · [Receptor para iOS con Xcode](ios/README.md)

## iPad por USB-C en CachyOS

Si usas Niri, instala primero la [sesión experimental Niri + Luma](Niri/README.md) para crear un monitor virtual. Para compartir una ventana puedes conservar la sesión estándar.

1. **Extender escritorio** aparece seleccionado al abrir Luma. Si ves **Cómo extender**, guarda tu trabajo y cierra la sesión de Linux. En el selector de sesión de la pantalla de acceso elige **Niri + Luma** y entra. En la sesión original puedes seguir eligiendo **Compartir una ventana**.
2. En el iPad abre el visor en [a-Shell mini](iPad/README.md) con `python3 ~/Documents/luma.py` o con tu atajo. Deja el visor abierto.
3. Conecta el cable de datos. En el ordenador abre **Luma** y pulsa **USB-C → Extender escritorio → Conectar**. La aplicación crea un monitor a la derecha solo cuando el visor responde.
4. Arrastra una ventana a la derecha. Al pulsar **Desconectar**, Luma retira su pantalla. El modo **Patrón de prueba** transmite colores y movimiento sin capturar tu escritorio.
5. Para compartir una aplicación concreta, elige **Compartir una ventana** y selecciónala en el diálogo de Linux. Evita «Dynamic Cast» si quieres empezar directamente con una ventana concreta.

Las acciones `luma --extender-ipad` y `luma --ventana-ipad` permiten solicitar cada modo con un solo iPad conectado. En otros sistemas abre Luma y selecciona un origen compatible con el escritorio. Para Android y Wi-Fi consulta las secciones siguientes.

## Conexiones

### Android con cable

- Usa un cable que transporte **datos**. Algunos cargadores USB-C solo suministran energía.
- En Android activa **Opciones de desarrollador → Depuración USB**. Desbloquea el equipo y autoriza la clave únicamente en un ordenador propio y de confianza. La [documentación de Android](https://developer.android.com/tools/adb) explica el acceso que concede ADB. Puedes revocarlo y apagar la depuración al terminar.
- Luma consulta los equipos USB y muestra el modelo cuando Android lo informa. Pulsa **Conectar**. La app reserva un puerto de bucle local con `adb reverse` y solicita a Android que abra el navegador. Si aparece un selector de navegador, elige uno. El tráfico de esta sesión pasa por el cable.
- Instala Android Platform Tools y comprueba que `adb` está en el PATH. El ejecutable del sistema tiene prioridad. La detección puede iniciar el servicio local de ADB. Al cerrar, Luma elimina su redirección y deja el servicio disponible para otras herramientas.

### iPad o iPhone con cable

En **iPad** puedes abrir [el visor USB con a-Shell mini](iPad/README.md), sin ordenador Apple. Pulsa **Preparar iPad → Copiar por USB** en el PC para copiar y verificar `luma.py`. En el iPad ejecuta `python3 ~/Documents/luma.py` y deja la ventana abierta. El vídeo por USB funciona sin Wi-Fi. También hay una variante experimental para Swift Playground, que puede fallar en iPadOS 27.

En Linux necesitas `usbmuxd`, `libimobiledevice` e `iproxy` de libusbmuxd. La copia requiere `afcclient`. Desbloquea el dispositivo y acepta **Confiar** si aparece. Si ya está emparejado, es normal que no veas el aviso. Espera a **Listo para conectar** en el visor y pulsa **Conectar** en el ordenador. El receptor escucha solo en el bucle local del dispositivo.

Para **iPhone** o para instalar una app independiente en iPad, usa el [proyecto de Xcode](ios/README.md) en un Mac. Con la app independiente puedes configurar una automatización personal en [Atajos](https://support.apple.com/es-es/guide/shortcuts/-apd602971e63/ios) con **Cargador → Al conectarse → Abrir app → Luma**. Puede requerir desbloqueo y se activará con otros cargadores. En Swift Playground debes iniciar el visor manualmente.

### Wi-Fi en Safari, Chrome u otro navegador moderno

La imagen se transmite por HTTP y WebSocket **sin cifrado**. Usa una red privada de confianza. Cualquiera con acceso al enlace válido podría ocupar la sesión. La app acepta un solo visor, genera un secreto nuevo de 192 bits por sesión y cierra el puerto de escucha al emparejar. El QR caduca a los tres minutos si no se usa. Volver a cargar la página requiere conectar de nuevo.

Si tienes varias interfaces, pulsa **Elegir red** y selecciona la dirección IPv4 accesible desde la tableta. Luma utiliza redes privadas o de enlace local. Comprueba que el punto de acceso permita la comunicación entre dispositivos y que el cortafuegos admita la conexión de la red local. La app no modifica el cortafuegos ni publica la pantalla en Internet.

## Compatibilidad del ordenador

| Sistema | Cómo se obtiene la pantalla auxiliar |
| --- | --- |
| Linux con Niri | Niri + Luma crea un monitor temporal por software. En Niri estándar, el portal permite seleccionar una ventana. VKMS solo se ofrece en equipos compatibles sin el módulo NVIDIA. |
| Sway o Hyprland | Salida temporal creada con `swaymsg` o `hyprctl` y captura Wayland con cursor. |
| Otros escritorios Wayland | El portal de captura debe ofrecer el tipo de fuente virtual. Si solo permite monitor, se comparte una salida disponible. Requiere PipeWire, el portal del escritorio y GStreamer con `pipewiresrc`, `jpegenc` y `multipartmux`. |
| X11 | Captura de un monitor activo con XRandR y FFmpeg. Para extender, habilita antes una salida adicional. |
| [Windows x64](Windows.md) | Requiere FFmpeg con gdigrab y, para la creación automática, un controlador virtual compatible ya instalado y su herramienta de control. |
| [macOS](Mac.md) | Aplicación universal con captura AVFoundation. Creación experimental de un monitor mediante una interfaz no pública de CoreGraphics. |

Si tu sistema no puede crear una salida virtual, puedes usar una pantalla auxiliar habilitada por un controlador externo o un adaptador de pantalla virtual y seleccionar esa salida en Luma.

## Calidad y fluidez

Luma toma el tamaño del visor y la frecuencia que comunica el dispositivo. En el navegador estima la frecuencia de presentación antes de conectar. El máximo es 120 fps, 3840 píxeles en el lado mayor y unos 8,3 megapíxeles. La resolución se ajusta sin deformar la imagen. Se pueden ver bandas negras si las proporciones no coinciden. Para cambiar de orientación, gira el equipo y vuelve a conectar.

La ruta habitual usa JPEG de rango completo con color 4:4:4 para conservar el detalle de texto y gráficos en SDR. El receptor iOS sincroniza la imagen con la pantalla. El emisor limita los cuadros en tránsito y descarta imágenes antiguas cuando el dispositivo va más lento. En Wayland, mientras no cambie la imagen, la captura puede permanecer en reposo.

**Si notas retraso**, empieza por 1920 px, 60 fps y calidad Alta. Prueba Fluida para reducir los datos, o 30 fps si el enlace sigue saturado. Los FPS de la ventana corresponden a cuadros confirmados por el visor. La tasa real depende de la captura, la CPU, la compresión, el enlace y el navegador. Esta versión transmite imagen SDR. No incluye HDR, calibración ICC, audio ni control táctil remoto.

## Diagnóstico y recuperación

- **El cable solo carga.** Prueba otro cable de datos y comprueba permisos. En Linux consulta `adb devices -l` para Android o `idevice_id -l` para iOS. El modelo exacto depende de la información que exponga el equipo.
- **Aparece Cómo extender.** El monitor adicional necesita la sesión **Niri + Luma**. Consulta la [guía de acceso](Niri/README.md). Este botón muestra los pasos sin cerrar el escritorio ni iniciar una transmisión.
- **Tras un cierre forzado queda una pantalla virtual.** La guía explica cómo identificar la salida temporal de Luma y retirarla manualmente.
- **Prueba sin capturar el escritorio.** Ejecuta `./target/release/luma --demo` y abre la URL que muestra la terminal en un navegador de ese mismo equipo. Solo comparte un patrón de color y movimiento por 127.0.0.1. Para enumerar fuentes y herramientas, ejecuta `./target/release/luma --doctor`.

## Compilación y validación

Con Rust estable reciente y FFmpeg 5.1 o posterior en PATH, desde esta carpeta puedes ejecutar

```sh
cargo build --release --locked
cargo test --release --locked
cargo clippy --release --locked --all-targets -- -D warnings
```

En Linux con FFmpeg y GStreamer disponibles, ejecuta `cargo test --release --locked -- --include-ignored` para incluir las pruebas de vídeo. Para Android, instala ADB en el PATH. El archivo `iPad/Luma-iPad.zip` contiene el código de `iPad/Luma.swiftpm` y se incorpora al ejecutable durante la compilación.

### Estado de las pruebas

- **Linux**. Pasaron 29 pruebas. Se comprobó la creación y retirada de una salida temporal en sesiones aisladas de Sway y Niri + Luma. En Niri estándar se verificó compartir una ventana mediante el portal.
- **iPad por USB-C**. Un iPad Pro de 13 pulgadas recibió una ventana animada a unos 60 fps con una resolución de 1920 × 1440 desde una sesión aislada de Niri + Luma con renderizado por software. Falta validar el inicio de sesión con NVIDIA en la pantalla física. El resultado depende del hardware y del contenido.
- **Otras plataformas**. El instalador de Windows pasó las pruebas de instalación, diagnóstico y desinstalación. En macOS se verificaron las dos arquitecturas y la firma local de la app tras extraerla del ZIP. Quedan pendientes las pruebas de vídeo en Android, Windows, macOS, Hyprland y los portales de GNOME y KDE. El visor de Swift Playground falló al abrir en iPadOS 27.2. Para ese caso usa a-Shell mini.

## Componentes de terceros

Los avisos de las dependencias están en [Avisos.txt](Avisos.txt). La tabla de modelos se basa en [apple-device-identifiers](https://github.com/kyle-seongwoo-jun/apple-device-identifiers).
