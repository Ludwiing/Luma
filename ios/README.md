# Luma para iPad y iPhone

**En iPad sin Mac** usa el [visor para a-Shell mini o el proyecto de Swift Playground](../iPad/README.md).

La variante independiente de esta carpeta funciona en iOS y iPadOS 16 o posteriores. Para instalarla necesitas un Mac con Xcode. Después, el ordenador que transmite la imagen puede usar otro sistema operativo que disponga de Luma, `iproxy` y `libimobiledevice`. La alternativa web permite probar el visor desde Safari sin Xcode.

## Instalar el visor

1. Abre [Luma.xcodeproj](Luma.xcodeproj) con Xcode 15 o posterior, compatible con la versión de tu dispositivo. Inicia sesión en Xcode con tu cuenta de Apple.
2. Selecciona el proyecto y el destino **Luma**. En **Signing & Capabilities** elige tu equipo, deja la firma automática y sustituye `dev.luma.visor` por un identificador único.
3. Conecta el iPad o iPhone desbloqueado al Mac con un cable que transporte datos. Acepta **Confiar** en tus propios equipos. Si Xcode lo pide, activa el [modo de desarrollador](https://developer.apple.com/documentation/xcode/enabling-developer-mode-on-a-device/) en **Ajustes → Privacidad y seguridad** y sigue las indicaciones de reinicio.
4. Elige el dispositivo como destino y ejecuta **Product → Run**. Si usas un [equipo personal gratuito](https://developer.apple.com/help/account/basics/about-your-developer-account/), el perfil caduca a los siete días y deberás volver a instalar el visor.

## Conectar por cable

Abre **Luma** en el iPad o iPhone y oriéntalo como quieras usarlo. Conecta el cable al ordenador, selecciona el dispositivo detectado en Luma y pulsa **Conectar**. El escritorio ocupa la pantalla en cuanto llega la primera imagen. Toca la pantalla para ver los FPS medidos y el botón **Desconectar**. El visor recibe imagen y se controla con el teclado y el ratón del ordenador.

El visor conserva las proporciones al girar. Para cambiar el tamaño que solicita al ordenador, vuelve a conectar en la orientación deseada. Al pasar la app a segundo plano se cierra la sesión. Vuelve a abrirla y pulsa **Conectar**. Si se desconecta el cable, el visor vuelve a la pantalla de espera.

**Apertura opcional con Atajos.** En el dispositivo crea una [automatización personal](https://support.apple.com/es-es/guide/shortcuts/-apd602971e63/ios). Elige **Cargador → Al conectarse**, añade la acción **Abrir app** y selecciona **Luma**. Usa **Ejecutar inmediatamente** si está disponible. Puede requerir desbloqueo y también se activará al usar otros cargadores. El ordenador no puede configurar este atajo por USB.

## Comprobar en un Mac

Este proyecto se preparó en Linux. Se revisaron la sintaxis de Swift, las referencias del proyecto, el esquema, las propiedades y los recursos. En una prueba del emisor Rust con el túnel y el receptor simulados se recibieron 240 imágenes JPEG de 1280 × 960 con acuse por cuadro. Falta comprobar la compilación con el SDK de Apple y probar un dispositivo físico.

Para compilar sin firma en el simulador, desde esta carpeta usa

```sh
xcodebuild -project Luma.xcodeproj -scheme Luma -sdk iphonesimulator -destination 'generic/platform=iOS Simulator' CODE_SIGNING_ALLOWED=NO build
```

Abre el visor en un simulador con Xcode. Con Python 3 y FFmpeg disponibles, ejecuta `python3 probar_visor.py`. Deberás ver una carta de ajuste durante unos cuatro segundos, recibir 120 acuses y volver al inicio. Repite la prueba después de girar el simulador.

Para probar directamente con un dispositivo físico, cierra la sesión del ordenador, abre el visor y ejecuta `iproxy -l -s 127.0.0.1 39392:39391`. En otra terminal ejecuta `python3 probar_visor.py --puerto 39392`. Finaliza el primer comando con Ctrl+C. El [manual de iproxy](https://github.com/libimobiledevice/libusbmuxd/blob/master/docs/iproxy.1) documenta cómo elegir el dispositivo mediante su identificador si hay varios.

## Transporte y calidad

El receptor escucha únicamente en `127.0.0.1:39391`. Envía el saludo ASCII `LUMA/1 ANCHO ALTO HZ\n` y lee cuadros JPEG SDR sRGB precedidos por su longitud en cuatro bytes de mayor a menor peso. Por cada cuadro presentado envía `0x01`. Hay un máximo de dos cuadros pendientes y se rechazan imágenes mayores de 16 MiB o 16 777 216 píxeles. Este protocolo confía en el equipo conectado y en los procesos locales. No expongas el puerto en la red.

El visor comunica la frecuencia máxima del panel y sincroniza la presentación con [CADisplayLink](https://developer.apple.com/documentation/quartzcore/cadisplaylink). Los FPS reales dependen de la captura, la compresión, el cable, la carga del dispositivo y las políticas de energía del sistema. No hay garantía de 120 FPS, color HDR ni transmisión sin pérdidas.
