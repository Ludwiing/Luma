# Luma en Windows

Descarga el [instalador de Windows x64](https://github.com/Ludwiing/Luma/releases/download/v0.3.1/Luma-v0.3.1-Windows-x64.msi) y busca **Luma** en el menú Inicio después de instalarlo. Para usar la [edición portátil](https://github.com/Ludwiing/Luma/releases/download/v0.3.1/Luma-v0.3.1-Windows-x64-portable.zip), extrae toda la carpeta y abre **Luma.exe**. Los archivos carecen de firma Authenticode. Las [sumas SHA-256](https://github.com/Ludwiing/Luma/releases/download/v0.3.1/SHA256SUMS.txt) permiten verificar las descargas.

La aplicación necesita Windows x64, una sesión gráfica local y FFmpeg disponible en `PATH`. Comprueba que la salida de `ffmpeg -devices` incluye `gdigrab`. Para compilar desde el código fuente usa `cargo build --release --locked` en la carpeta que contiene `Cargo.toml`. La aplicación quedará en `target\release\luma.exe`.

Para usar Android por USB, coloca la versión para Windows de [Android SDK Platform Tools](https://developer.android.com/tools/releases/platform-tools) en `PATH` o extrae `adb.exe` y sus bibliotecas en `tools` junto al ejecutable. Comprueba con `adb devices -l` que aparece el modelo con estado `device`.

Para iPad o iPhone por USB, el PC necesita los servicios USB de Apple y las herramientas de [libimobiledevice](https://libimobiledevice.org/) con `idevice_id.exe`, `ideviceinfo.exe` e `iproxy.exe`. Comprueba que `idevice_id -l` muestra el identificador del dispositivo desbloqueado. Mantén abierto el receptor Luma en el dispositivo. La alternativa por red local funciona desde el navegador.

## Usar una pantalla ya disponible

1. En **Configuración → Sistema → Pantalla**, pulsa **Identificar**. Si usas una pantalla virtual de otro proveedor, actívala desde el programa de su controlador.
2. Elige **Extender estas pantallas** en Windows. Ajusta la posición del monitor auxiliar.
3. En Luma, selecciona la pantalla auxiliar y pulsa **Conectar**. Arrastra una ventana más allá del borde que elegiste para comprobar la extensión.

Si solo aparece la pantalla principal y la seleccionas, el visor mostrará la misma imagen. Windows necesita otra salida para disponer de escritorio adicional.

## Creación temporal opcional

Luma reconoce [virtual-display-rs de MolotovCherry](https://github.com/MolotovCherry/virtual-display-rs) si el controlador **ya está instalado y activo** y su herramienta `virtual-display-driver-cli.exe` está en `PATH` o en `tools` junto a `luma.exe`. La integración sigue la [interfaz de la revisión 22fcd2e](https://github.com/MolotovCherry/virtual-display-rs/blob/22fcd2e065aac13745cb27dc869848091b9e3a23/rust/virtual-display-driver-cli/src/main.rs). El paquete antiguo v0.3.1 carece de esa herramienta. El proyecto especifica Windows 10 versión 2004 o posterior, x64.

El proyecto usa su propio certificado. Luma no verifica la firma de los paquetes externos, instala controladores ni solicita privilegios de administrador. Si el equipo no confía en el controlador, usa una salida existente o un controlador aprobado por el administrador. Mantén activas las protecciones de Windows.

1. En PowerShell, ejecuta `virtual-display-driver-cli.exe --json list`. Si la herramienta está junto a Luma, usa `.\tools\virtual-display-driver-cli.exe --json list`. La respuesta debe ser una lista JSON. Una lista vacía es válida.
2. Abre Luma. Al detectar la herramienta y el canal del controlador, muestra **Extender escritorio**. Selecciónalo, conecta el visor y espera a que Windows publique la salida.
3. Comprueba en Windows que aparece una pantalla adicional. Luma solicita el tamaño y los Hz negociados con el visor. El controlador y Windows eligen el modo efectivo. El rendimiento también depende de la codificación, el enlace y el visor.
4. Pulsa **Desconectar**. Vuelve a consultar la lista para verificar que la pantalla temporal desapareció.

Cada sesión usa un nombre aleatorio `Luma-…`. Luma comprueba que aparece una sola salida nueva con el [identificador del controlador](https://github.com/MolotovCherry/virtual-display-rs/blob/22fcd2e065aac13745cb27dc869848091b9e3a23/rust/virtual-display-driver/src/edid.rs) mediante [EnumDisplayDevicesW](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-enumdisplaydevicesw). Si Windows la duplica, cambia la topología durante la conexión o no activa la extensión, Luma cancela el intento. Al finalizar pide retirar solo la salida que lleva el nombre de la sesión.

Tras un cierre forzado podría quedar una salida temporal. Verifica el nombre en la lista y, con Luma cerrada, utiliza `virtual-display-driver-cli.exe remove NOMBRE` sustituyendo `NOMBRE` por el identificador completo de esa sesión.

Esta integración se comprobó mediante compilación cruzada y pruebas con una herramienta y una API de Windows simuladas. Falta validarla con el controlador instalado en un equipo Windows real.
