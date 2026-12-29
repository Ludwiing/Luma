# Luma en macOS

El programa de escritorio se compila en el Mac. Puede compartir un monitor existente o, si el sistema lo permite, crear una pantalla extendida temporal llamada **Luma**.

La extensión es experimental y está pensada para uso local. Utiliza las clases no públicas `CGVirtualDisplay` de CoreGraphics mediante un puente Objective-C con gestión automática de memoria. Apple puede modificarlas o retirarlas. Esta versión no está preparada para distribuirse por la Mac App Store. La [implementación de pruebas de Chromium](https://chromium.googlesource.com/chromium/src/+/1b72286560637710932b4ef43908d0d6a121a432/ui/display/mac/test/virtual_display_util_mac.mm) ilustra la técnica de creación de una pantalla temporal.

## Preparar y compilar

Necesitas las herramientas de desarrollo de Xcode, Rust con Cargo y FFmpeg con el dispositivo de entrada AVFoundation. Para USB con iPhone o iPad instala también `libimobiledevice` y `libusbmuxd`. Para Android usa las herramientas de plataforma de Android que incluyen `adb`. Con Homebrew puedes instalar solo lo que vayas a utilizar.

```sh
brew install ffmpeg
brew install libimobiledevice libusbmuxd
brew install --cask android-platform-tools
```

En la carpeta de Luma ejecuta

```sh
xcrun --show-sdk-path
ffmpeg -hide_banner -devices | grep avfoundation
cargo build --release --locked
./target/release/luma --doctor
./target/release/luma
```

Si macOS solicita acceso, permite la [grabación de pantalla](https://support.apple.com/es-es/guide/mac-help/mchld6aa7d23/mac) al programa que muestra el sistema para esta ejecución. Al lanzarlo desde una terminal, el permiso puede corresponder a esa terminal. Reinicia el programa si el sistema lo pide.

## Verificar el escritorio extendido

1. Abre **Ajustes del Sistema → Pantallas**. En Luma selecciona **Extender escritorio** y un visor. Si usas el iPad o iPhone por cable, instala y abre [el visor iOS](ios/README.md).
2. Pulsa **Conectar**. Con un visor web abre el enlace de sesión. La pantalla se crea cuando el visor informa de su tamaño y frecuencia.
3. Comprueba que aparece una nueva pantalla **Luma**. Arrastra una ventana a esa pantalla y confirma que el monitor principal conserva un contenido distinto.
4. Pulsa **Desconectar**. La pantalla adicional debe desaparecer y las ventanas deben regresar a las pantallas restantes. Repite desconectando el cable durante una sesión.

Si la opción no aparece, significa que la detección de las clases necesarias ha fallado. Si la creación falla, prueba con 60 Hz y una resolución menor. Luma interrumpe la sesión si macOS pone la pantalla nueva en modo espejo, la convierte en principal o no activa el tamaño solicitado. Al crear o retirar un monitor, macOS puede reorganizar las ventanas. El programa no instala un controlador ni guarda una disposición de monitores.

Durante la sesión evita reorganizar, desconectar o añadir otras pantallas. FFmpeg selecciona la pantalla por su posición en la lista activa de [AVFoundation](https://github.com/FFmpeg/FFmpeg/blob/master/libavdevice/avfoundation.m). Si cambia la lista, desconecta y vuelve a conectar para tomar el orden actualizado.

En un Mac y un iPad compatibles también puedes usar [Sidecar por USB](https://support.apple.com/es-es/102597), una opción integrada en macOS.

## Estado de validación

En Linux pasó la verificación de tipos de Rust con `cargo check` para `aarch64-apple-darwin`. Se comprobó la lógica de creación, control de errores y liberación con una implementación simulada del puente. También se analizó la sintaxis de Objective-C con declaraciones de prueba. Quedan pendientes la compilación con el SDK de macOS y el ensayo en un Mac real.
