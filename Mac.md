# Luma en macOS

Descarga el [ZIP de Luma 0.3.1 para Mac](https://github.com/Ludwiing/Luma/releases/download/v0.3.1/Luma-v0.3.1-macOS-universal.zip). Funciona en equipos Intel y Apple Silicon con macOS 13 o posterior. Extrae el archivo, arrastra **Luma.app** a **Aplicaciones** y consulta `LEEME.md` para instalar FFmpeg y las herramientas USB que necesites. Puedes omitir los pasos de compilación.

El paquete tiene firma local ad hoc y carece de Developer ID y de notarización de Apple. macOS puede bloquear la apertura. Comprueba la [suma SHA-256](https://github.com/Ludwiing/Luma/releases/download/v0.3.1/SHA256SUMS.txt) y la procedencia de la descarga.

Luma puede compartir un monitor existente o, si el sistema lo permite, crear una pantalla extendida temporal llamada **Luma**.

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

La aplicación se compiló en un equipo Intel con el SDK de macOS. Pasaron 14 pruebas unitarias y se omitieron tres pruebas multimedia. Se verificaron las arquitecturas arm64 y x86_64 y la firma local antes y después de extraer el ZIP. Queda por probar la transmisión con permisos de pantalla y una tableta física.
