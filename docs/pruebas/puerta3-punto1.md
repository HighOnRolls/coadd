# Puerta 3 punto 1: lista de chequeo de la prueba del probador

Objetivo: una persona que no conoce DEI llega a "listo" con solo el enlace, el código y `docs/guia-probador.md`, en 15 minutos de trabajo o menos, sin comandos ni ayuda.

## Antes de empezar
- [ ] Zip armado: `D:\dev\dei-resultados\zip\DEI-0.0.0-windows.zip` (lo hace `scripts/empaquetar-app.ps1`).
- [ ] Windows Sandbox activado en la PC (lo activa el operador una sola vez, con permisos de administrador).
- [ ] Doble clic en `scripts/sandbox/dei-prueba.wsb`. Se abre la carpeta `zip-DEI` con el zip adentro.
- [ ] Código `dei1.…` listo para pegar, de una invitación vigente.
- [ ] Cronómetro a la vista.

## Durante la prueba
- [ ] Anotar la hora de inicio: cuando la persona abre la guía.
- [ ] Anotar la hora de cada paso (1 a 7 de la guía) y de cada duda.
- [ ] Anotar la hora de "listo": cuando aparece `listo: bloque X..=Y en su lugar; sirviendo` en el log, o `capas X–Y` en la fila Bloque.
- [ ] Anotar el texto exacto de cada mensaje de error o aviso inesperado (SmartScreen incluido).
- [ ] Anotar si el "Unirme" tardó más de 30 segundos.

## Qué cuenta como "pedir ayuda"
Cuenta como ayuda cualquiera de estas cosas, y corta la prueba como "no pasó sin ayuda":
- Preguntarle algo a quien opera la prueba, por cualquier medio.
- Abrir un archivo del proyecto o un log que no sea el que muestra la página.
- Escribir un comando en una consola.
- Mirar la guía en otra parte que no sea la página entregada (por ejemplo, un enlace de chat).

No cuenta como ayuda: leer la guía de nuevo, reintentar un botón, o cerrar y abrir `dei-app.exe`.

## Criterio de aprobación
- Pasa si llega a "listo" en 15 minutos o menos, sin ayuda.
- Si no llega: se registra en qué paso se trabó y qué mostraba la pantalla.

## Después
- [ ] Guardar las anotaciones con fecha en `docs/pruebas/` (un archivo nuevo por intento).
- [ ] Cerrar el Sandbox: se borra todo lo que quedó adentro.
- [ ] Si hubo un paso trabado, anotarlo en el reporte de la tarea siguiente, no arreglar la guía sobre la marcha.
