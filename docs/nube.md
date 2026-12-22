# Google Drive y bóvedas cifradas

DexFiles abre **Google Drive** y las **bóvedas cifradas** de
[cloudbridge](https://github.com/manoloGith/cloudbridge) como cualquier otra ubicación de red:
aparecen en la barra lateral, se navega, se copia, se mueve y se borra igual que en SFTP o SMB.

El código está en `apps/dexfiles/src/vfs/cloud/`. Es una capa fina sobre las librerías de
cloudbridge (`cloudbridge-core`, `-gdrive`, `-oauth`, `-vault`, `-http`), fijadas a un commit en
`apps/dexfiles/Cargo.toml`. El HTTP va por el mismo `ureq` y `rustls` (con `ring`) que el resto de
DexFiles, así que no entra una segunda pila TLS. Todo es Rust puro y compila con el NDK.

Se activa con la función `cloud` de Cargo, que va por defecto e incluye `network`.

## Añadir un Google Drive

1. **Red ▸ Conectar**, y en *Protocolo* elige **Google Drive**.
2. Pulsa **Iniciar sesión con Google**. Se abre el navegador del sistema con la página de Google.
   Al aceptar, el navegador vuelve a la app por `http://127.0.0.1:<puerto>`: DexFiles escucha un
   momento solo en esa dirección local, nunca en la red.
3. Cuando aparece tu dirección en *Cuenta*, pulsa **Guardar y conectar**.

**Todo Google Drive** (marcado por defecto) da acceso a todas tus carpetas. Sin marcar, DexFiles
solo ve lo que haya creado él (permiso `drive.file` de Google).

Los tokens de Google se guardan en los ajustes privados de la app en el dispositivo, como las
contraseñas que recuerdan los servidores. La contraseña de tu cuenta de Google nunca pasa por
DexFiles. Para revocar el acceso: myaccount.google.com/permissions.

Borrar en Google Drive manda a la **papelera de Drive**, que lo guarda 30 días.

### El cliente de Google

Google exige un *cliente OAuth* para iniciar sesión.

- **APK de GitHub:** lleva el de DexFiles si el repositorio tiene los secretos
  `DEXFILES_GOOGLE_CLIENT_ID` y `DEXFILES_GOOGLE_CLIENT_SECRET` ([releasing.md](releasing.md)).
  Al compilar se leen de las variables de entorno con esos mismos nombres. Es un cliente de tipo
  «App de escritorio», cuyo secreto Google no considera confidencial: no da acceso a la cuenta de
  nadie.
- **Sin cliente incluido** (compilaciones propias, F-Droid): despliega **Cliente de Google propio**
  en el diálogo y escribe el tuyo. Para crearlo:
  1. En console.cloud.google.com, crea un proyecto.
  2. Activa la *Google Drive API*.
  3. En *Credenciales ▸ Crear credenciales ▸ ID de cliente de OAuth*, elige el tipo
     **App de escritorio**.
  4. Copia el ID y el secreto.
  5. Mientras la *pantalla de consentimiento* esté en modo de prueba, añade tu cuenta como
     usuario de prueba.

## Abrir una bóveda cifrada

Una bóveda es una carpeta de tu Drive con los nombres y el contenido cifrados en el dispositivo:
Google solo ve datos cifrados. El formato es el de cloudbridge (Argon2id para la contraseña y
cifrado autenticado por bloques). Su descripción está en `docs/cifrado.md`, en el repositorio de
cloudbridge.

1. Primero añade el Google Drive donde está la bóveda.
2. **Red ▸ Conectar**, y en *Protocolo* elige **Bóveda cifrada**.
3. Elige el Drive, escribe la carpeta de la bóveda (por ejemplo `/Bóveda`) y su contraseña.
4. **Recordar la contraseña** está desmarcado por defecto: sin marcar, DexFiles la pide en cada
   sesión y no la escribe en disco. Si la marcas, se guarda en los ajustes privados de la app.

Abierta desde el Google Drive normal (no como bóveda), su carpeta solo muestra nombres cifrados:
no cambies nada ahí, o esos archivos dejarán de poder leerse.

Una contraseña equivocada no abre la bóveda. Un archivo dañado o manipulado da error al leerlo, en
lugar de devolver datos falsos.

Por ahora las bóvedas **se crean con cloudbridge** (la app o `cloudbridge vault create`), que
también muestra la clave de recuperación. DexFiles abre las que ya existen y trabaja dentro de
ellas: crear carpetas, copiar, renombrar, borrar…

## Límites conocidos

- Las subidas se leen enteras en memoria antes de enviarlas, porque Drive y la bóveda mandan cada
  archivo de una vez. Para archivos de varios GB en el móvil, mejor SFTP o SMB.
- Los documentos de Google (Docs, Hojas, Presentaciones) se listan, pero no se pueden descargar
  tal cual, porque no son archivos.
- No hay caché local: cada listado y cada lectura van a Google.

## Pruebas

`cargo test -p dexfiles --features desktop --lib cloud` prueba el adaptador sobre una carpeta local
(`cloudbridge-local`), en claro y dentro de una bóveda. En la bóveda comprueba también que en disco
no aparecen ni los nombres ni el contenido, y que una contraseña equivocada no la abre. El inicio
de sesión con Google se prueba a mano: [testing.md](testing.md).

## Dependencia de cloudbridge

Las librerías se descargan de github.com/manoloGith/cloudbridge, fijadas a un commit. Para que la
CI, F-Droid y cualquiera puedan compilar DexFiles, ese repositorio tiene que ser **público**. Para
actualizarlo, cambia el `rev` en `apps/dexfiles/Cargo.toml` y ejecuta `cargo update -p
cloudbridge-core` (la CI usa `--locked`).
