# Probar DexFiles

## En el dispositivo (DeX y móvil)

Instala el APK (artefacto `dexfiles-debug-apk` de la CI, o `apps/dexfiles/android/app/build/outputs/apk/debug/`).
Si algo falla, abre el diagnóstico (Ctrl+Mayús+D o el icono «Diagnóstico DexFiles») y pégame el
informe. Desde craft-android `ab7d2c9` el diagnóstico solo aparece en los APK de depuración (los de
la CI, `dexfiles-debug-apk`); en las versiones publicadas no está.

1. Primer arranque: aparece el aviso **«DexFiles necesita acceso a todos los archivos»** →
   *Permitir el acceso* → activar el interruptor → volver: la lista se carga sola.
2. Abrir, cerrar con la X y volver a abrir **tres veces seguidas**.
3. Ratón: clic, doble clic, botón derecho (menú), rueda, botones atrás/adelante del ratón,
   selección por rectángulo, arrastrar a otra carpeta, al otro panel (F3), a la papelera.
4. Teclado: flechas, Intro, Retroceso, Supr, F2, Ctrl+C/X/V, Ctrl+A, Ctrl+T/W, Ctrl+L, Ctrl+F,
   escribir letras para saltar a un nombre.
5. *Abrir* una foto y un PDF (abre la app del sistema), *Abrir con…*, *Compartir…* y *Enviar por
   correo*.
6. Tarjeta SD o USB: aparece en Dispositivos; copiar a ella; Supr → la papelera.
7. Arrastrar un archivo desde «Mis archivos» (DeX) a la ventana de DexFiles: se copia a la carpeta
   abierta. Compartir una foto desde la Galería a DexFiles: igual.
8. Comprimir en ZIP y 7z, extraer, ver la lista en la vista previa.
9. Red: un NAS por SMB, un servidor SFTP, Nextcloud por WebDAV (`/remote.php/dav/files/USUARIO`).
10. Fase 2: cambiar la vista de una carpeta y volver (la recuerda); ensanchar columnas en
    *Detalles*; ver los tamaños de carpeta; escribir en la búsqueda (busca en subcarpetas);
    *Abrir con…* y marcar «abrir siempre» (Ajustes ▸ Aplicaciones predeterminadas); vista previa
    de un PDF, una canción con carátula y un vídeo; extraer un RAR; ZIP con contraseña.
11. Reproductor: *Reproducir* una canción con carátula y un vídeo; cambiar de archivo (se acopla
    abajo y el vídeo sigue visible ahí); la lista con varias pistas; pasar a la siguiente al
    acabar; abrir un menú o un diálogo encima del vídeo (debe ocultarse mientras); cerrar.
12. Vista previa: un PDF de texto pequeño (nítido) y pasar páginas; un ZIP con carpetas (árbol).
13. Mayús+↑/↓ amplía la selección; Ajustes ▸ Tamaño de la interfaz va de 20 en 20 % (se aplica
    al soltar).
14. Doble clic en un ZIP/7z/RAR: se abre como carpeta (solo lectura); abrir, previsualizar y
    copiar/arrastrar archivos desde dentro; ↑ vuelve a la carpeta del archivo.
15. Doble clic en una foto (lista o vista previa): visor a pantalla completa, ← → Esc y rueda.
16. Doble clic en un audio o vídeo: reproductor a pantalla completa; los controles se ocultan
    al dejar quieto el ratón y vuelven al moverlo; Esc o doble clic salen; Espacio pausa.
17. Espacio sobre una foto (visor), una canción o un vídeo (reproductor a pantalla completa, con el
    botón de lista: aparece a la derecha) y un PDF (vista rápida a pantalla completa, sin temblar;
    ← → pasan al archivo siguiente).
18. Arrastrar archivos fuera de la ventana de DexFiles hasta Mis archivos u otra app en DeX (o
    pantalla dividida): se sueltan allí. Volver a soltarlos en otra carpeta de DexFiles: copia.
19. Copiar archivos en DexFiles y pegarlos en otra app (correo, Notas, Mis archivos). Copiar una
    foto en otra app (Galería ▸ Copiar) y pegar en DexFiles (Ctrl+V).
20. Etiquetas: menú contextual ▸ un color; la barra lateral lo lista; arrastrar archivos a un
    color; renombrar o mover un archivo etiquetado (conserva la etiqueta).
21. Renombrado por lotes: seleccionar varios ▸ F2 ▸ Numerar «Viaje #».
22. Apps Dex: con DexPdfCraft instalado (versión que declara `.pdf`), abrir DexFiles: aviso
    «Apps predeterminadas a partir de ahora: DexPdfCraft (.pdf)»; doble clic en un PDF lo abre
    en DexPdfCraft. Quitarla en Ajustes y volver a la ventana: no vuelve.
23. Ajustes: las seis pestañas; Aplicaciones «Por aplicación»; Etiquetas: crear una, cambiarle
    nombre y color, ordenarla, ponerla a un archivo, eliminarla. Actualizar el APK (o forzar el
    cierre) y comprobar que todo sigue igual.
24. Abrir un `.apk`: la primera vez lleva a «Instalar apps desconocidas» de DexFiles; tras
    permitirlo, abrirlo otra vez muestra el instalador de Android.
25. Móvil: teclado en pantalla en la búsqueda y al renombrar, el botón Atrás vuelve atrás, giro.
26. Google Drive (docs/nube.md): Red ▸ Conectar ▸ Google Drive ▸ *Iniciar sesión con Google*;
    aceptar en el navegador y volver a DexFiles: aparece tu dirección en *Cuenta*. Guardar:
    se ve tu Drive. Crear una carpeta, subir una foto, abrirla, renombrarla, borrarla (va a la
    papelera de Drive). Cerrar y abrir la app: sigue conectado sin volver a iniciar sesión.
27. Bóveda cifrada: con una bóveda creada con cloudbridge (`cloudbridge vault create
    drive:/Bóveda privado`), Red ▸ Conectar ▸ Bóveda cifrada, elegir el Drive, carpeta
    `/Bóveda`, contraseña sin recordar. Se ven los nombres en claro; copiar un archivo dentro y
    abrirlo. En el Drive normal (y en drive.google.com) la carpeta solo tiene nombres cifrados.
    Una contraseña equivocada da error. Cerrar y abrir la app: vuelve a pedir la contraseña.

## Tests automáticos

```bash
cargo test -p dexfiles --features desktop
```

Contra un servidor (crea y borra una carpeta `dexfiles-test-*`):

```bash
DEXFILES_TEST_SERVER=sftp://usuario:clave@nas.local/home/usuario cargo test -p dexfiles --test network -- --ignored
```

Esquemas: `ftp`, `ftps`, `sftp`, `smb` (`smb://usuario:clave@host/RECURSO`), `dav`, `davs`.

## En el escritorio

```bash
cargo run -p dexfiles --features desktop -- ~/Descargas
```
