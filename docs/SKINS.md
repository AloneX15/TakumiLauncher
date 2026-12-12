# Skins y capas (Takumi Skins)

Los jugadores eligen skin, capa y brazos en la vista **Skins** del launcher o en la web (*Mi cuenta → Skin y capa*). El
mod de cliente [Takumi Skins](https://github.com/AloneX15/TakumiSkins) las muestra a todos los que juegan desde Takumi
Launcher, en cualquier mundo o servidor. Es un mod aparte de Takumi Gate, que sigue siendo solo para eventos.

## Al lanzar una instancia (`src-tauri/src/skins_mod.rs`)

Primero, en todas las instancias (también en las que el mod ya no se ejecuta: ahora vanilla o versión sin build),
**limpia la caché de texturas** `<juego>/.takumi/skins/`: borra las imágenes sin usar desde hace 30 días y las
descargas a medias (`.tmp` de más de una hora). Es la misma regla que aplica el mod al arrancar (`SkinCache`), que marca
cada imagen como usada al leerla. La web borra por su parte las imágenes que ya no lleva nadie; si el juego pide una que
ya no existe recibe 404 y se ve la skin normal.

**Se recomienda al crear la instancia** (`NewInstanceModal.svelte`): la opción «Usar Takumi Skins» viene marcada. Si el
jugador la desmarca (o elige Vanilla, que no carga mods) se le pregunta otra vez: «¿Seguro que no quieres usar Takumi
Skins? Si no, no verás tu skin ni la de tus amigos ni la de los que utilicen el launcher», con «Usar Takumi Skins»
(con Vanilla cambia a Fabric) o «Crear sin Takumi Skins». Se puede cambiar después en los ajustes de la instancia. Solo
se guarda el «no» (`settings.takumi_skins = false`); las instancias anteriores lo tienen activado. Con él desactivado
el launcher quita el jar de `mods/` y no pide token. El diálogo consulta `takumi_skins_support` para avisar si aún no
hay build para esa versión (se activará sola cuando salga).

**Se actualiza solo:** en cada lanzamiento se compara el jar con el índice de la última release y se descarga de nuevo
si cambió, así que todas las instancias reciben las versiones nuevas sin hacer nada.

Después, solo en instancias con Fabric, Quilt, Forge o NeoForge, con Takumi Skins activado, y sin bloquear nunca el
lanzamiento si algo falla:

1. **Instala el mod.** Lee `takumi-skins.json` de la última release (`TAKUMI_SKINS_INDEX_URL` lo cambia, solo https;
   si GitHub no responde usa la copia guardada en la carpeta del launcher), elige el jar por cargador y versión exacta
   de Minecraft, lo descarga en `mods/` comprobando su SHA-256 y quita otras versiones `takumi_skins-*.jar`. Si la
   versión no tiene build, no hace nada.
2. **Vincula la cuenta premium** (cuentas de Microsoft): `POST /api/launcher/minecraft-accounts` con el access token de
   Minecraft. La web lo comprueba con Mojang y no lo guarda.
3. **Pide un token de juego** (`POST /api/launcher/skins-token`) y lo pasa al juego en `TAKUMI_SKINS_TOKEN`, con
   `TAKUMI_WEB_URL`, por variables de entorno (nunca en la línea de comandos). Sin token el mod no hace nada: así solo
   funciona desde Takumi Launcher. El token dura 7 días y muere con la sesión de Takumi.

## Vista Skins (`src/views/Skins.svelte`)

El jugador elige dónde se guarda: **Takumi**, **Minecraft** (la skin oficial de su cuenta de Microsoft) o **las dos**. La
regla es una sola: lo que se ve en la vista previa es exactamente lo que llevarán las cuentas elegidas, y nada cambia
hasta pulsar **Guardar**. La lógica está en `src/lib/skinDraft.js`, con tests. Si una cuenta falla, la otra se queda
guardada y volver a pulsar Guardar solo envía lo que falta.

| | Takumi | Minecraft |
| --- | --- | --- |
| Módulo (`src-tauri/src`) | `skins.rs` | `minecraft_skins.rs` |
| Comandos | `get_skin`, `save_skin` | `get_minecraft_skin`, `save_minecraft_skin` |
| API | `/api/launcher/skin` de la web | `api.minecraftservices.com/minecraft/profile` |
| Capa | Cualquier imagen | Solo las de la cuenta: Mojang no permite subir capas |
| Se ve en el juego | Al momento (`.takumi/skin.json`) | Al volver a entrar al mundo o servidor |

- **Cuenta real.** Los cambios de Minecraft afectan a la cuenta del jugador también fuera del launcher. Cada petición
  lleva el id de la cuenta que se estaba viendo, y antes de cambiar la skin se guarda en la galería la que llevaba: si no
  se puede copiar, no se cambia.
- **Imágenes** (`skin_image.rs`). Todas (archivo, web y Minecraft) pasan por la misma limpieza que hacen el juego y
  TakumiWeb (`src/lib/server/skin-image.ts`; si cambia una, hay que cambiar la otra). El id es el hash de los píxeles
  visibles, así que la misma skin se reconoce en las dos cuentas aunque el archivo sea distinto. Al elegir un archivo se
  detecta si está dibujado para brazos finos.
- **Galería «Tus skins»** (`skin_library.rs`). Solo en este PC, en `<datos>/skins/`: un `<id>.png` y un `<id>.json`
  (nombre, brazos y último uso) por skin, hasta 200. Entran las skins guardadas desde el launcher y las que sustituyen.
- **Arrastrar archivos** usa el evento de Tauri (`onFileDrop` en `lib/api.js`): la WebView no recibe los archivos.

Las imágenes llegan a la interfaz como `data:` URL, así que la CSP no cambia. La vista previa 3D usa skinview3d, que se
carga solo al abrir la vista; la galería dibuja miniaturas planas en un `canvas`.

Contrato de la API: `takumi-webpage/docs/launcher-integration.md` §8.
