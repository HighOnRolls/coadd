# N1 — Nombre Coadd + paquete MSIX para la Store + material de lanzamiento

**Modelo: Sonnet 5.5. Tope: 2 h 30 min. Hora de corte: 04:30.** Solo la PC; MELINA no. Worktree `D:\dev\dei-par`, target `D:\dev\cargo-target-par`. Puertos 4185–4189 / 8166–8169. Base: la rama de D1 (o la de S1 si D1 no existe). Reporte de 5 líneas en `docs/reportes/N1.md`.

## Decisiones (de Opus y del usuario, cerradas)
- El producto se llama **Coadd** (reservado en Microsoft Store el 12/12). "Suma" desaparece de todo lo visible.
- Identidad de la Store (pública, va en el manifiesto):
  - `Package/Identity/Name` = `Fastersing.Coadd`
  - `Package/Identity/Publisher` = `CN=8205D48C-F319-4D67-BBD1-E28FAEBE2F43`
  - `Package/Properties/PublisherDisplayName` = `Fastersing`
- **Lo interno no cambia:** crates `dei-*`, binario `dei`, ids de protocolo `/dei/...`, PROTOCOLO.md, ADR. Solo se cambia lo que ve la gente.
- Mail de contacto: todavía no existe. Usá el marcador `CONTACTO_PENDIENTE@coadd` en un solo lugar por archivo, fácil de reemplazar; listá en el reporte dónde quedó.

## Qué hacer
1. **Renombrar lo visible:** ventana, bandeja, página (D1 dejó el nombre en una constante), textos de la recepcionista y de privacidad, LEEME, accesos directos, nombre del zip/instalador, `suma-remoto.json` → `coadd-remoto.json` (firma igual; actualizar el test). Carpeta de datos: `%LOCALAPPDATA%\Coadd`; si existe `%LOCALAPPDATA%\DEI` y no existe la nueva, mover su contenido una vez al arrancar (con test). `grep -ri suma` al final: solo pueden quedar menciones históricas en docs/reportes y docs/specs.
2. **MSIX:** revisá lo hecho en las ramas `t/4.0c*` y `t/4.0d-msix-tras-reinicio` (`git log`/`git show`, no las mergees a ciegas) y reutilizá lo que sirva. Armá `scripts/empaquetar-msix.ps1` que genere `Coadd_<version>_x64.msix` con la identidad de arriba, íconos en los tamaños que pide la Store, `runFullTrust`, y el `dei.exe` que lanza la app incluido. Para la Store **no** se firma (la firma la pone Microsoft); para probar localmente, generá aparte una variante firmada con un certificado de prueba autogenerado cuyo sujeto sea el Publisher de arriba, instalala, abrí la app, verificá que arranca, que la recepcionista responde y que se desinstala limpia. Corré **Windows App Certification Kit** (`appcert.exe`, viene con el SDK) sobre el paquete y guardá el resultado. Avisos del firewall: anotá qué aparece y cuándo.
3. **Política de privacidad:** a partir de `docs/` o del borrador existente (nivel A), generá `docs/publico/privacidad.md` y `docs/publico/index.html` (página simple, en español e inglés, sin recursos externos) listos para publicarse en un repo aparte con GitHub Pages. No crees ni pushees ningún repo.
4. **Ficha de la Store:** `docs/publico/ficha-store.md` en español, inglés y portugués: nombre, descripción corta (≤ 100 caracteres) y larga, 5 características, notas de lanzamiento, palabras clave, y la aclaración de que **no mina criptomonedas ni usa los equipos para nada que no sea el modelo que el usuario eligió compartir** (política 10.2.6). Capturas de pantalla 1920×1080 de las vistas principales en `docs/publico/capturas/`.
5. **Datos personales en el historial:** listá en el reporte los nombres y mails de autor que aparecen en `git log --all --format='%an <%ae>' | sort -u` (enmascarando el mail: primeras 2 letras + dominio). No reescribas nada.

## Terminado
MSIX generado y probado instalado; WACK sin fallos (o fallos explicados); fmt, clippy `-D warnings`, `cargo test --workspace` verdes; commits con `-s`. Sin push ni PR. Nada corriendo ni instalado al terminar (desinstalá el paquete de prueba y borrá el certificado de prueba del almacén).
