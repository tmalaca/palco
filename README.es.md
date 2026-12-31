# Palco

[English](README.md) · [Português (Portugal)](README.pt-PT.md) · **Español**

Cancionero de código abierto para músicos, para Android y ordenador (Linux, Windows).
Cifrados (ChordPro y otros textos con acordes encima de la letra), repertorios, transposición, cejilla,
instrumentos transpositores, estilos de acordes, metrónomo (luz intermitente + sonido), afinador cromático
(micrófono), generador de notas, diagramas de acordes (guitarra/ukelele/piano), dibujo a mano,
orden de las secciones (Flow), papelera, historial de actuaciones, restauración de copias, importación de internet, desplazamiento automático, notas adhesivas,
mensajes en pantalla, teclas para pedales, importación y exportación. La interfaz está pensada para pantallas de
teléfono y pasa a dos paneles en tabletas y ordenadores.

Además: partituras (PDF e imágenes) con paso de media página y enlaces de repetición, pistas de acompañamiento, pad,
batería, grabadora de ensayos, conexión con la banda por WiFi (líder y seguidores), pedales MIDI,
sincronización en la nube por WebDAV, sincronización entre ordenador y tableta por WiFi, un Estudio IA en el ordenador (grabación → cifrado, con los acordes revisados arrastrándolos), un proyector de letras para una TV o segunda pantalla, modo escenario (una sección cada
vez, con el proyector acompañando), buscar y reemplazar, informe de uso CCLI y perfiles de ajustes.

Un manual dentro de la app explica todo lo que hace: Palco lo propone la primera vez que se abre y queda siempre en Más ▸ Ajustes ▸ Manual.

| Canción | Biblioteca | Modo escenario | Ajustes (en francés) |
|---|---|---|---|
| ![canción](screenshots/song.png) | ![biblioteca](screenshots/library.png) | ![escenario](screenshots/stage-mode.png) | ![ajustes](screenshots/settings-french.png) |

Descargue desde la página Releases: la app de Android (APK); para Linux, el `.deb` (Ubuntu, Debian, Mint, Pop!_OS), el `.rpm` (Fedora, openSUSE), la `.AppImage` (cualquier distribución: hágala ejecutable y ábrala), el paquete de Arch o el `.tar.gz` (descomprima y ejecute `./install.sh`) — distribuciones de 2024 en adelante; para Windows, el instalador `-setup.exe`.

## Novedades

### 0.9.0

- **Un manual dentro de la app**: 18 capítulos explican, paso a paso, todo lo que hace Palco. Se propone la primera vez que se abre la app, justo después del idioma, y queda en Más ▸ Ajustes ▸ Manual, con búsqueda. En portugués, inglés, francés y español.
- **Un icono nuevo**: una tableta con notas musicales.

### 0.8.1

- **Barra superior más ordenada**: todos los iconos están a la izquierda, y la batería y la hora a la derecha, con los números del mismo tamaño.
- **Pedales para pasar página**: mantener pulsado el pedal (o una tecla) pasa ahora una sola página o una sola canción. Antes podía saltarse canciones. La ventana del proyector sigue la misma regla.
- **Nombre del pedal**: la página de los pedales muestra el nombre del pedal conectado sin palabras de más.

### 0.8.0

- **Un aspecto nuevo**: azul noche y ámbar, con iconos propios de Palco, barra lateral en el ordenador y barra inferior en la tableta. La página guarda el espacio para la canción, y los colores y la barra se pueden cambiar en Estilo.
- **La canción arriba**: título grande, con el BPM, el compás y el tono siempre a la vista. Toque cualquiera para cambiarlo. Cuando la canción no tiene el tono escrito, la app lo averigua por los acordes.
- **Canción siguiente, hora y batería**: en un repertorio, la barra de arriba muestra siempre la canción siguiente, o "Fin" en la última, y la barra de iconos muestra la hora y la batería.
- **Copia de seguridad automática**: elija una carpeta, como Dropbox en el ordenador o Google Drive en la tableta, y Palco guarda allí la copia solo. También puede guardar una cuando quiera y restaurarla desde el mismo sitio.
- **Pedales para pasar página**: la página muestra un dibujo del modelo de su pedal, y cada pulsador se enciende cuando tiene una acción.
- **Cifra Club**: buscar e importar cifrados vuelve a funcionar. Si el navegador de la tableta se bloquea, Palco se abre de nuevo solo y termina la importación.
- **Utilidades por secciones**: esta canción, añadir, herramientas, conexiones, biblioteca y ajustes, cada cosa en su sitio.

### 0.7.3

- **Canciones solo con letra**: al añadir canciones, en el ordenador y en la tableta, ya puede añadir solo la letra, sin acordes.
- **Estudio IA, letra de internet**: cuando el vídeo de YouTube o la pista de Spotify no trae letra, la app la busca en línea, en muchas fuentes a la vez, y puede revisarla antes de usarla.
- **Estudio IA, añadir y quitar acordes**: donde arrastra los acordes a la sílaba correcta, ya puede también añadir un acorde, cambiarlo o quitarlo antes de crear la canción.
- **Se acabaron las páginas solo con el título**: el nombre y el autor quedan junto al inicio del cifrado.
- **Búsqueda en Spotify**: cuando el sitio falla un momento, la app vuelve a intentarlo sola.

### 0.7.2

- **Las grabaciones se quedan en el ordenador**: la sincronización (WiFi o cable USB) y la nube siguen llevando cifrados, repertorios, PDF e imágenes a la tableta o al móvil, pero ya no los archivos de audio. El ordenador conserva sus grabaciones aunque el cifrado se cambie en la tableta.
- **Paquetes de Linux completos**: el `.deb`, el `.rpm` y el paquete de Arch ya traen todo lo que la app necesita, incluido lo que usa la importación de cifrados de internet.

### 0.7.1

- **Archivos del ordenador en la tableta**: partituras, PDF y audios adjuntos en un ordenador Windows ya se abren en la tableta tras sincronizar, restaurar una copia o usar la nube. Si faltaban, sincronice una vez más.
- **Las partituras aparecen solas** cuando llega su archivo, sin reiniciar; si el archivo no está en el dispositivo, la página lo dice.
- **Dispositivos encontrados en la WiFi**: un ordenador Windows con varias tarjetas de red ya se encuentra solo, y la lista retira los dispositivos que ya se fueron.
- **Sincronizar por el cable USB**: sin WiFi, la tableta y el ordenador ya se sincronizan por el cable USB. Conéctelo, toque «Activar el cable USB» en Utilidades › Ordenador y tableta, active compartir por USB y elija el ordenador marcado «cable USB».
- **Batería**: el metrónomo y el generador de notas sueltan el sonido al pararse, y una página que no se puede mostrar ya no mantiene la pantalla trabajando.
- **Restaurar en el móvil o la tableta**: los archivos se eligen con el selector del sistema, en vez de una carpeta a la que nadie llegaba; las copias guardadas en Android conservan el nombre `.palcobackup`, y así el ordenador también las encuentra; los símbolos y flechas que salían como cuadrados vacíos están corregidos.

### 0.7.0

- **Un toque de la búsqueda a la canción**: buscar en línea muestra la lista de cifrados encontrados en todos los sitios; tocar uno de Cifra Club lo trae directamente a la app, sin navegador. También en el ordenador (Windows), con los anuncios y rastreadores del sitio bloqueados.
- **Spotify en el Estudio AI** (ordenador): busque en Spotify por canción, artista o enlace y toque una pista; el audio se obtiene con spotDL (que encuentra la misma canción en YouTube) y se analiza como cualquier otra grabación.
- **Windows**: la tarjeta gráfica se usa por defecto; elegir archivos y guardar PDF, imágenes, cifrados, listas y copias abre la ventana del propio sistema; imprimir abre el PDF listo para imprimir; la pantalla no se apaga con una canción abierta; se muestra la batería; F11 es pantalla completa; la ventana vuelve donde estaba; se pueden soltar en ella PDF, imágenes y cifrados; abrir un cifrado o una copia con Palco lo lleva a la ventana ya abierta.
- **Tablaturas**: las líneas de tablatura de un cifrado importado se conservan, en la página y en el PDF, con los acordes encima; Estilo ▸ «Mostrar tablaturas» las oculta. Transponer cambia los acordes, no la tablatura, y la página lo avisa.
- **Más fluido**: paneles, páginas y desplazamiento se mueven sin saltos en el móvil y en el ordenador.
- **Enlaces de YouTube que fallaban**: en el Estudio AI, la descarga del audio se reintenta sola cuando YouTube la rechaza, y mantiene al día el programa que la obtiene.
- **Android, solo esta vez**: este APK está firmado con una clave nueva, así que Android no lo instala encima de un Palco antiguo. Primero guarde una copia («Guardar copia en Google Drive, Dropbox…»), desinstale la app antigua, instale esta y restaure la copia desde el archivo.

### 0.6.0

- **Partes nuevas con sus propios nombres** en el Estudio AI: "+ Nueva parte" marca dos compases desde donde está; además de los tipos habituales, escriba un nombre ("Interludio", "Rap"…) y márquelo. Cada nombre tiene su color y es el título en el cifrado.
- **Mejor estribillo, preestribillo y puente**: el Estudio AI usa ahora lo que se repite en las palabras y en la secuencia de acordes para distinguir el estribillo de las líneas que llevan a él (preestribillo) y de las que vienen después (puente).
- **Acordes a tiempo**: con el modelo ChordMini, los acordes ya no se llevan a las barras de compás, lo que hacía que algunos cambiaran un acorde antes.
- **Palabras en las sílabas cantadas**: cada palabra empieza en la sílaba oída en la voz separada; las palabras de la letra que no se oyeron van donde la voz las canta.
- **Letras que dan el estribillo una sola vez**: la letra de la descripción de un vídeo (o pegada) que escribe cada estribillo una sola vez se pone ahora en todas las veces que se canta, las líneas mal oídas reciben las palabras correctas y las líneas que faltan en la letra quedan como se oyeron. Las letras con nombres de partes ("Estribillo:") conservan esas partes.

### 0.5.9

- **Elegir qué repertorios importar**: cuando una copia (SongbookPro, OnSong, OpenSong) tiene varios repertorios, una ventana los muestra todos marcados, con sus primeras canciones; importe todos, solo los que marque, o ninguno. Cada repertorio conserva sus canciones en el orden que tenían, y todas las canciones quedan en la biblioteca.

### 0.5.8

- **Editar con los acordes encima de la letra**: el editor de canciones muestra los acordes en su propia línea, encima de cada sílaba y sin corchetes, como en un cifrado normal. Solo se vuelven a leer las líneas que cambie, y las letras escritas en una línea de acordes mantienen los acordes siguientes en su sitio. El botón «Acordes entre [ ]» vuelve a la forma antigua.

### 0.5.7

- **Tocar el tono para cambiarlo**: en la vista de la canción, el tono de arriba («Tono de G») está subrayado; tóquelo y se abre un pequeño cuadro con −/+ y los 12 tonos, y los acordes cambian al momento.

### 0.5.6

- **Los acordes del Estudio IA ahora vienen de verdad de ChordMini**: en las versiones 0.5.4 y 0.5.5 el modelo de acordes no podía arrancar después del modelo de voz (solo se puede abrir un motor de IA por ejecución), y se usaba el método antiguo sin avisar. Ahora todos los modelos comparten un motor, y un segundo análisis en la misma sesión también funciona.
- **Arrastrar las partes**: en la línea de tiempo del Estudio IA, arrastre el borde de una parte o la parte entera; las partes contiguas se encogen o crecen con ella. Una parte se puede borrar (la de al lado ocupa su lugar). Marcar un tramo cambia solo ese tramo; los demás sitios donde parece repetirse se sugieren, no se cambian.
- **Zoom**: la rueda del ratón sobre la onda, o las lupas, amplían la línea de tiempo; una barra fina muestra en qué punto de la canción está.
- **Revisar los acordes con la grabación**: la misma línea de tiempo (haga clic para reproducir desde ahí), la palabra que se está cantando iluminada en amarillo como en un karaoke, un clic en un acorde reproduce desde justo antes, las opciones de un acorde se abren a su lado, y la barra espaciadora reproduce y pausa.
- **Deshacer y rehacer**: botones de flecha y Ctrl+Z / Ctrl+Y en el editor de canciones (teléfono y ordenador), en las partes del Estudio IA y en la revisión de acordes.
- **Cifrados más limpios**: una línea de acordes que se repite se escribe una sola vez con el número de veces («[Am] [F] [Dm] [G] x4»); dos estribillos seguidos son un solo estribillo; los acordes tocados entre líneas cantadas ya no se pierden.

### 0.5.5

- **Versión en Acerca de**: la pantalla Acerca de muestra la versión de Palco que tiene.

### 0.5.4

- **Mejores acordes en el Estudio IA**: los acordes vienen ahora del modelo de reconocimiento de acordes [ChordMini](https://github.com/ptnghia-j/ChordMini) (MIT), ejecutado en el ordenador. Los estribillos repetidos reciben los mismos acordes mucho más a menudo que antes, y sigue pudiendo revisar el sitio de cada uno arrastrándolo.
- **Botón de editar en la canción**: un icono de llave inglesa en la barra superior abre en el editor la canción que está viendo.
- **Más opciones en todas partes**: una línea corta debajo de las listas de canciones indica que mantenga pulsada una canción (o haga clic derecho) para ver más opciones, y las canciones dentro de repertorios y carpetas ahora también las tienen: editar, favorita, añadir a otro repertorio o carpeta.
- **Enviar a Cifra Club**: Compartir ▸ «Enviar a Cifra Club» copia el cifrado con los acordes encima de la letra y abre la página de Cifra Club para enviar cifrados, para pegarlo allí (el sitio no permite que las apps envíen cifrados directamente).
- **Canciones de las carpetas a los repertorios**: al añadir canciones a un repertorio puede elegirlas carpeta por carpeta, y una canción dentro de una carpeta se puede añadir a un repertorio desde su menú (pulsación larga o clic derecho).

### 0.5.3

- **Corregir los acordes arrastrándolos**: el Estudio IA vuelve a sugerir los acordes y, antes de crear la canción, muestra cada acorde en un cuadro encima de la letra: arrástrelo con el ratón a la sílaba correcta, haga clic en una letra para añadir un acorde, o haga clic en un acorde para borrarlo o cambiarlo. El editor de canciones tiene la misma vista («Mover acordes con el ratón» en el ordenador, con el dedo en teléfonos y tabletas).

### 0.5.2

- **El Estudio IA escribe solo la letra**: ya no sugiere los acordes (las sugerencias no eran lo bastante buenas); sigue separando la voz, escribiendo la letra y encontrando las partes y el tempo, y los acordes se añaden en el editor.

### 0.5.1

- **Acordes en la sílaba exacta**: el Estudio IA oye ahora dónde empieza cada sílaba en la voz separada, y pone cada cambio de acorde en la sílaba que se está cantando en ese momento, incluso en medio de una palabra («choco[G]latinho»).
- **Mejores acordes en el Estudio IA**: el pulso se encuentra con más fiabilidad (las canciones con acentos 3+3+2 ya no quedan con dos tercios de su tempo), y las partes que vuelven (un estribillo) se comparan entre sí, para que todos los estribillos tengan los mismos acordes.
- **Un acorde se escribe solo donde cambia**: un acorde que sigue sonando desde el final de una línea no se vuelve a escribir al principio de la siguiente.
- **Correcciones**: el instalador de Windows se crea con herramientas más recientes; las canciones de ejemplo de las pruebas son inventadas.

### 0.5.0

- **Copias en Google Drive, Dropbox…**: Utilidades ▸ «Guardar copia en Google Drive, Dropbox…» guarda todo (canciones, repertorios, partituras y pistas) en un solo archivo donde usted elija; Restaurar ▸ «desde un archivo» lo recupera.
- **Elegir el idioma** la primera vez que se abre la app.
- **Paquetes de Linux para todas las distribuciones**: .deb (Ubuntu, Debian, Mint…), .rpm (Fedora, openSUSE…), AppImage (cualquier distribución, sin instalar), paquete de Arch y .tar.gz. Instalador de Windows creado automáticamente en GitHub.
- **Biblioteca más segura**: si el archivo de la biblioteca no se puede leer, se aparta y se recupera la copia más reciente, en lugar de guardar encima las canciones de ejemplo.
- **Correcciones**: ninguna contraseña dentro de los perfiles enviados a la nube; la sincronización en la nube ya no duplica canciones editadas ni recupera las borradas; la conexión con la banda ya no pierde mensajes lentos y los seguidores usan el tono del líder; la alternativa de la importación de internet funciona en todos los idiomas.
- **Sostenidos o bemoles**: en Estilo ▸ Acordes elija mantener los acordes como están escritos, o mostrarlos todos con bemoles (D# → Eb, D#m → Ebm) o todos con sostenidos (Eb → D#); el tono, los bajos y los PDF impresos siguen la elección.
- **Copias de OnSong**: una copia hecha en OnSong (`.backup`) trae ahora sus canciones y también sus repertorios (en su orden, con el tono de cada canción en el repertorio) y sus libros (como carpetas).

### 0.4.0

- **Versión para ordenador (Linux; Windows después)**: la misma app se abre en una ventana ancha en el PC, con entrada en el menú e icono (`packaging/linux/make-package.sh` crea el paquete).
- **Estudio IA (ordenador)**: dele un MP3/WAV (suéltelo en la ventana) o pegue un enlace (YouTube y otros sitios, mediante yt-dlp), o busque en Spotify por canción, artista o álbum y elija la pista (mediante spotDL). Separa la voz de los instrumentos, escribe la letra, encuentra tempo, tono, compás y acordes, y sugiere las partes. Después pregunta si el estribillo que encontró es correcto, y usted marca estrofas, estribillo, puente, solo… arrastrando con el ratón sobre la onda. «Crear la canción» añade el cifrado con la grabación adjunta (y, si quiere, una copia sin la voz para tocar encima).
- **Estudio IA en la tarjeta gráfica**: la separación de la voz y la letra se hacen en la tarjeta gráfica del ordenador (NVIDIA, AMD o Intel) cuando la hay — una canción de 3 minutos tarda ahora unos 20 segundos en vez de casi cuatro minutos. Sin tarjeta sigue funcionando en el procesador.
- **Estudio IA, mejores acordes y más rápido**: los acordes caen en la sílaba donde cambian y cada línea empieza con su acorde; el análisis se salta los tramos instrumentales (aproximadamente un tercio más rápido, y con menos palabras inventadas).
- **Estudio IA, letra a partir del vídeo**: con un enlace de YouTube, la letra escrita en la descripción del vídeo se encuentra y se usa (puede revisarla o borrarla).
- **Estudio IA, la letra correcta**: pegue la letra que tiene y la app coloca cada palabra donde se cantó, conserva sus líneas, encuentra estribillo, pre-estribillo y puente a partir de las estrofas, y pone los acordes encima.
- **Ordenador y tableta** (Utilidades): las mismas canciones, repertorios y adjuntos en ambos por WiFi, sin nube — se emparejan una vez con un código de 4 cifras. Un cambio en un lado llega al otro (las grabaciones de audio se quedan en el ordenador), una canción borrada va a la papelera en ambos, y si los dos cambiaron la misma canción se conservan las dos versiones. Un dispositivo también puede controlar el otro (misma canción, página y posición).

### 0.3.0

- **El modo escenario funciona en todas las canciones**: las canciones sin nombres de sección cambian ahora estrofa a estrofa, y las líneas anteriores al primer nombre se dividen del mismo modo.
- **Cada parte se muestra entera**: una parte tiene siempre al menos cuatro líneas (las estrofas cortas se unen), y el texto se encoge lo necesario para que nada quede cortado.
- **Botón de tamaño del texto**: una lupa en la barra superior con A− / A+, un control deslizante y «Volver al 100%»; pellizcar con dos dedos sobre la canción hace lo mismo. Cada canción recuerda su propio tamaño.
- **Tipo de letra moderno**: la app usa ahora Inter; el aspecto antiguo sigue en Estilo ▸ Texto ▸ Tipo de letra («Clásica»).
- **Más nombres de sección reconocidos**: «Refrão», «refrão 1», «Verso 3», «1ª Estrofe», «Pré-Refrão», «Refrão Final», «[Chorus]», `{c: Ponte}`, V1/C2 y muchos más, con o sin dos puntos, en portugués, inglés, español y francés.

### 0.2.0

- **Importar de otras apps de cancioneros**: copias de SongbookPro (`.sbp`, `.sbpbackup`) con sus
  repertorios, carpetas de bandas, tonos, tonos por repertorio y transposición; archivos ChordPro con varias canciones;
  canciones, repertorios y copias `.osb` de OpenSong; archivos OnSong; ZIP de archivos de canciones. Se pueden elegir
  varios archivos a la vez.
- **Los cancioneros en PDF se convierten en canciones**: cada canción de un PDF se encuentra y se añade en orden, con título,
  artista, tono, cejilla, tempo, secciones, letra y acordes encima de las sílabas correctas. Los PDF escaneados
  y la notación musical quedan como partitura.
- **Repertorio a partir de una importación**: cuando entran dos o más canciones, la app pregunta si quiere hacer un repertorio
  con ellas en ese orden, y qué nombre ponerle.
- **Botón de modo de vista** en la barra superior: desplazamiento, páginas, escenario (una sección cada vez) o la
  partitura de la canción.
- **Repertorio en uso** mostrado por su nombre en la barra inferior (tóquelo para ver el repertorio).
- **Cada repertorio conserva su propio tono**: cambiar el tono con un repertorio en uso lo cambia solo en ese
  repertorio; la canción y los demás repertorios conservan el suyo.
- «Importar archivos» está también en la pantalla Añadir canciones.

### 0.1.0

Primera versión: cifrados, repertorios y carpetas, transposición y cejilla, metrónomo, afinador,
partituras, pistas de acompañamiento, conexión con la banda, proyector, modo escenario e interfaz en cuatro idiomas.

## Importar

Canciones ▸ importar (o Utilidades ▸ carpeta de importación) recibe archivos de otras apps de cancioneros y convierte
cada canción en una canción nueva: ChordPro (`.cho`, `.chordpro`, `.chopro`, `.pro`, con varias canciones por
archivo), OnSong (`.onsong`), canciones, repertorios y copias `.osb` de OpenSong, copias de SongbookPro
(`.sbp`, `.sbpbackup`, con sus repertorios y carpetas), ZIP de archivos de canciones y paquetes de Palco.
Un cancionero en PDF se lee canción por canción — título, artista, tono, cejilla, tempo, secciones, letra y los
acordes encima de las sílabas correctas — y cada canción se añade en orden. Los PDF escaneados y
la notación musical quedan como partitura.

## Idiomas

La app se abre en inglés. Utilidades (botón del engranaje) ▸ Idioma cambia entre English,
Português (Portugal), Français y Español. Todo el texto de la interfaz está en
`src/i18n/strings.tsv` — una línea por texto: portugués (como está escrito en el código), inglés,
francés y español, separados por tabulaciones. Para añadir un idioma, agregue allí una columna y su nombre a
`LANGUAGES` en `src/i18n.rs`. En el código, `tr("…")` traduce un texto y `crate::tf!("…{n}…")`
traduce una plantilla de `format!`.

## Licencia

MIT — véase `LICENSE`. Palco es un proyecto independiente, sin relación con ninguna otra app de cancioneros;
lee formatos de archivo comunes (ChordPro, texto `.onsong`, canciones OpenSong) para poder traer las bibliotecas.

## Ordenador (usado para comprobaciones)

    cargo build
    ./target/debug/palco                         # arranque normal
    ./target/debug/palco --screenshot out.png    # dibuja ~120 fotogramas, guarda la ventana y sale
    PALCO_LANG=fr ./target/debug/palco           # arranca en otro idioma (en, pt, fr, es)
    ./target/debug/palco --open songs            # arranca en una pantalla (songs, sets, style, playback, tuner, diagrams,
                                                 # tones, trash, history, flow, restore, web, drawing, folder, folderpick, bandset, ...)
                                                 # groups, artist, files, band, midi, cloud, projector,
                                                 # replace, usage, cavaquinho, solfege, profiles,
                                                 # lyricsonly, chordsonly, sectioncolors, tunerguitar, stage, stage2;
                                                 # con --screenshot también: page2, fitpage, sheet, sheethalf
                                                 # (sheet/sheethalf imprimen la canción actual en PDF y la muestran como partitura)

Las canciones se guardan en la carpeta de datos del usuario (`Palco/library.json`); las exportaciones preguntan dónde guardar, empezando en `Documents/Palco`.

## Android

El mismo crate se compila como biblioteca de Android (`android_main` en `src/lib.rs`, eframe con
`android-native-activity`). Cada release de GitHub incluye un APK listo (Android 8+; con ARM de 64 bits, ARM de 32 bits y x86_64),
firmado con una clave de prueba: cópielo al teléfono y permita «instalar apps desconocidas».

Volver a compilar (herramientas instaladas en esta máquina en la carpeta del usuario: SDK/NDK en `~/Android/Sdk`,
Java para firmar en `~/.local/palco-tools/jre`):

    export ANDROID_HOME=~/Android/Sdk ANDROID_NDK_ROOT=~/Android/Sdk/ndk/27.3
    export PATH=~/.local/palco-tools/jre/bin:$PATH
    export CARGO_APK_RELEASE_KEYSTORE=~/.android/debug.keystore CARGO_APK_RELEASE_KEYSTORE_PASSWORD=android
    cargo apk build --lib --release        # -> target/release/apk/palco.apk

En Android se dibuja con wgpu (Vulkan / OpenGL ES). Probado en un emulador de tableta Android 13 (1280×800):
se abre, dibuja, no queda debajo de la barra de tareas y los toques funcionan. Un fallo al arrancar queda registrado en `adb logcat -s Palco`
y en `last-error.txt` en la carpeta privada de la app.

Escritura: el teclado del sistema pasa por un pequeño auxiliar en Java (`android/Ime.java`) para que
letras como ç, ã y é funcionen. `android/Web.java` abre páginas que rechazan apps (Cifra Club) en un
navegador oculto con los anuncios bloqueados. `android/Files.java` abre el selector de archivos del sistema, «guardar como»,
el menú de compartir y la impresión; `android/Midi.java` se comunica con dispositivos MIDI por USB y Bluetooth. Su forma compilada, `android/palco-ime.dex`, está en el repositorio; después
de cambiar un archivo Java ejecute `android/build-dex.sh` (necesita Java y el jar del compilador de Eclipse en
`~/.local/palco-tools/ecj`).

El afinador necesita el permiso del micrófono (declarado en el manifiesto; concédalo en los
ajustes de la app en el teléfono si no se le pide).

## Ordenador: Estudio IA y sincronización

El Estudio IA funciona solo en el ordenador. En el primer uso descarga tres modelos en
`~/.local/share/Palco/modelos` (unos 650 MB): MDX-Net «Voc_FT» (separación de la voz, ejecutado con ONNX Runtime),
Whisper large-v3-turbo (letra, ejecutado con whisper.cpp) y el modelo de acordes BTC de ChordMini
([ChordMini](https://github.com/ptnghia-j/ChordMini), MIT, convertido a ONNX y guardado en las releases
de este proyecto; su entrada, un espectro constant-Q como el de librosa, se calcula en Rust). A partir de ahí todo funciona sin internet.
Los enlaces se descargan con [yt-dlp](https://github.com/yt-dlp/yt-dlp) y, para YouTube, [Deno](https://deno.com) (ambos descargados en el primer uso). Las pistas de Spotify llegan con [spotDL](https://github.com/spotDL/spotify-downloader), que toma el audio de la pista correspondiente de YouTube Music, y [FFmpeg](https://ffmpeg.org) (unos 170 MB en el primer uso). Use solo
grabaciones que tenga derecho a usar.

    ./target/release/palco --analyse song.mp3 [carpeta de modelos] [idioma]   # cifrado sin abrir la ventana

Sincronización entre dispositivos: el ordenador escucha en el puerto TCP 48732 y se anuncia en el UDP 48730
(el mismo puerto de anuncio que la conexión con la banda). La tableta envía su biblioteca; el ordenador la combina con
lo que ambos tenían en la última sincronización (a tres bandas) y los dos se quedan con el resultado.

Tarjeta gráfica: la compilación normal (`gpu` viene activado) ejecuta Whisper en la tarjeta gráfica mediante Vulkan y la separación
de la voz mediante el proveedor WebGPU de ONNX Runtime (Dawn, BSD-3-Clause; `libwebgpu_dawn.so` /
`webgpu_dawn.dll` debe estar junto al programa). Ambos recurren al procesador si hace falta; `PALCO_GPU=off`
lo fuerza, `PALCO_TIMES=1` muestra cuánto tarda cada etapa. Para compilar se necesitan el Vulkan SDK (`VULKAN_SDK`) y
libclang (`LIBCLANG_PATH`) para los enlaces con whisper.cpp; `cargo build --no-default-features`
compila sin ello. El `glslc` de los SDK recientes rechaza uno de los shaders de whisper.cpp al optimizar; compile
ese shader sin `-O`, quite el `OpExecutionMode … RoundingModeRTE` repetido y ejecute `spirv-opt -O`.

Paquete de Linux: `packaging/linux/make-package.sh` → `dist/palco-<versión>-linux-x86_64.tar.gz`
(programa, biblioteca de la tarjeta gráfica, icono, entrada en el menú e `install.sh` para la carpeta del propio usuario). El script compila
whisper.cpp para cualquier PC con AVX2 (`GGML_NATIVE=OFF`) en su propia carpeta de compilación.
`packaging/linux/make-packages.sh` crea todos los paquetes de Linux (.deb, .rpm, .AppImage, Arch, .tar.gz).
Windows: `.github/workflows/build.yml` compila `palco.exe` en las máquinas Windows de GitHub y crea el instalador
con Inno Setup (`packaging/windows/palco.iss`); también ejecuta las pruebas en cada push.

## Sonido en Linux

La versión para ordenador necesita el paquete de desarrollo de ALSA para compilar (`sudo apt install libasound2-dev pkg-config`
en Debian/Ubuntu).

Comprobación real de la importación de internet (necesita red): `cargo test --lib live_ -- --ignored --nocapture`.

## Créditos

- Estudio IA, descargado en el primer uso (no forma parte de este repositorio): [whisper.cpp](https://github.com/ggerganov/whisper.cpp) (MIT) con los pesos de Whisper de OpenAI (MIT); [ONNX Runtime](https://github.com/microsoft/onnxruntime) (MIT) con [Dawn](https://dawn.googlesource.com/dawn) para la tarjeta gráfica (BSD-3-Clause, incluido en la versión para ordenador); el modelo de voz MDX-Net de [Ultimate Vocal Remover](https://github.com/Anjok07/ultimatevocalremovergui) (MIT); [yt-dlp](https://github.com/yt-dlp/yt-dlp) (Unlicense); [Deno](https://github.com/denoland/deno) (MIT); [spotDL](https://github.com/spotDL/spotify-downloader) (MIT); [FFmpeg](https://ffmpeg.org) (GPL/LGPL, usado como programa separado).
- Las copias de otras apps se leen con [SQLite](https://sqlite.org) (dominio público) mediante [rusqlite](https://github.com/rusqlite/rusqlite) (MIT).
- Tipo de letra [Inter](https://github.com/rsms/inter), de The Inter Project Authors, bajo la SIL Open Font License 1.1 (`assets/fonts/Inter-LICENSE.txt`).
