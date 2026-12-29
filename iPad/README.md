# Usar el iPad por USB sin Mac

## Opción recomendada para iPadOS 27

1. Instala [a-Shell mini](https://apps.apple.com/app/id1543537943), ábrelo y conecta el iPad desbloqueado con un cable USB-C de datos. Si ya está emparejado puedes seguir aunque no aparezca el aviso **Confiar**.
2. En el ordenador abre Luma y elige **Preparar iPad → Copiar por USB**. Solo hace falta una vez. Se copia y verifica **luma.py** en Documentos de a-Shell mini. Si ya tienes el visor verificado, omite este paso.
3. Con la tableta en horizontal, escribe en a-Shell mini y pulsa **Intro**.

   ```sh
   python3 ~/Documents/luma.py
   ```

   Si estás en la carpeta inicial **Documents**, también puedes escribir `python3 luma.py`. Espera a **Listo para conectar** y deja el visor abierto en primer plano.
4. En la sesión [Niri + Luma](../Niri/README.md), cierra la guía de Luma y pulsa **USB-C → Extender escritorio → Conectar**. Arrastra una ventana a la derecha. Si prefieres enviar una aplicación concreta, elige **Compartir una ventana** y selecciónala en Linux.
5. Toca la imagen para mostrar los controles y la frecuencia medida. Termina con **Desconectar**. Para cerrar el servidor local, toca **Cerrar visor** en la pantalla de espera o interrumpe el programa en la terminal.

### Icono de Luma en la pantalla de inicio

Para no escribir la orden cada vez, crea un [atajo de a-Shell mini](https://github.com/holzschu/a-shell#shortcuts) con la acción **Execute Command** y el comando completo del paso 3. Elige **In App** para que se abra en primer plano. Ponle el nombre Luma y [añádelo a la pantalla de inicio](https://support.apple.com/es-es/guide/shortcuts/apd735880972/ios). En la vista previa, toca el icono y selecciona **Elegir archivo → En mi iPad → a-Shell mini → Luma.png** si copiaste ahí el icono. También puedes usar [esta imagen](Luma.swiftpm/Assets.xcassets/AppIcon.appiconset/AppIcon.png).

El icono inicia el visor dentro de a-Shell mini. Para volver a conectar, abre ese icono y pulsa **Conectar** en el ordenador.

### Conexión y diagnóstico

**Cómo se conecta.** En el iPad el script escucha en `127.0.0.1:39391` y sirve el visor en el navegador integrado de a-Shell mediante otra dirección local temporal. El ordenador envía los cuadros por el cable mediante iproxy. Ninguno de estos puertos se anuncia por la red Wi-Fi. El script no necesita paquetes adicionales. Para corregir retrasos, reduce el límite de resolución a 1920 px y el de frecuencia a 60 o 30 fps.

**Si el visor no se abre**, actualiza a-Shell mini en App Store y comprueba que el archivo esté en **Archivos → En mi iPad → a-Shell mini**. Si se muestra una dirección de `internalbrowser`, sigue la instrucción de la terminal. Si hay otra sesión, cierra el visor anterior antes de iniciar uno nuevo.

## Variante experimental con Swift Playground

Si ves la pantalla negra y un error relacionado con **CurrentUser.txt**, usa a-Shell mini. [Apple reprodujo un problema de previsualización en iPadOS 27](https://developer.apple.com/forums/thread/848116). No necesitas cambiar permisos de tu ordenador ni borrar tus proyectos de Swift.

El visor se ejecuta dentro de [Swift Playground de Apple](https://apps.apple.com/es/app/swift-playground/id908519492). La versión actual de la tienda requiere **iPadOS 18 o posterior**. El proyecto es autónomo, sin paquetes de terceros, certificados externos ni ajustes de firma. Cada vez que cierres el visor tendrás que volver a ejecutarlo desde Swift Playground.

1. Abre **Preparar iPad → Usar Swift Playground** en el ordenador e instala Swift Playground en el iPad. Conecta el cable y desbloquea la tableta. Si ya tienes **Luma.swiftpm**, pasa al siguiente paso.
   - **Copiar por USB** guarda el ZIP en una carpeta compartida. Busca en **Archivos → En mi iPad → Swift Playground** o **Firefox → Downloads** según indique Luma. Toca el ZIP para extraer **Luma.swiftpm**.
   - **Descargar con QR** permite obtener el ZIP en la misma red privada de confianza. Escanea el segundo código y abre la descarga en Archivos. El enlace local por HTTP caduca en tres minutos y se desactiva al cerrar la guía. El vídeo viaja por cable al seleccionar USB-C.
2. En Swift Playground toca **Explorar**, busca **Luma.swiftpm** y ábrelo. Pulsa [**▶ Ejecutar app**](https://support.apple.com/es-es/guide/playgrounds-ipad/itc650868b1f/ipados) sobre el código. Pon la ventana a pantalla completa en la orientación que quieras utilizar. Si prefieres una ventana pequeña, pulsa **Usar esta ventana** dentro del visor.
3. Cuando veas **Listo para conectar**, conecta el iPad desbloqueado al ordenador con un cable USB de datos. Si el sistema te pide confirmar que confías en tu equipo, acepta. Cuando ya están emparejados, puedes continuar sin esperar este aviso.
4. En Luma del ordenador cierra la guía con la **X**, selecciona **USB-C** y el iPad, elige **Extender escritorio** si está disponible y pulsa **Conectar**. Para probar primero la transmisión puedes elegir **Patrón de prueba**.
5. Toca la imagen para consultar los FPS o desconectar. Mantén el visor en primer plano. Para terminar su ejecución, toca el botón rojo de Swift y elige **Detener**.

**Si el puerto está ocupado**, cierra las otras ventanas de Luma y [oculta la previsualización](https://support.apple.com/es-es/guide/playgrounds-ipad/itc2055d1b82/ipados). Pulsa **Reintentar** en la ventana activa. Si el iPad no aparece, comprueba que el ordenador tenga `idevice_id` e `iproxy`, que el cable admita datos y que hayas autorizado el emparejamiento.

**Alcance.** Este paquete sirve para iPad y se abre manualmente. El ordenador crea el monitor y transmite la imagen por USB mediante `iproxy`. El visor escucha únicamente en `127.0.0.1:39391` y no necesita que ambos equipos compartan una red Wi-Fi. Se revisaron los archivos y la sintaxis de Swift en Linux. Se confirmaron el emparejamiento y la transferencia del proyecto por USB a un iPad Pro M4. La ejecución en Swift Playground 4.7 falló en iPadOS 27.2. Para esa versión usa a-Shell mini.
