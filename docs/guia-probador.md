# DEI: guía para probar (una página)

## Qué es DEI
DEI reparte un modelo de lenguaje grande entre varias computadoras comunes. Cada equipo guarda y procesa una parte (un "bloque" de capas). Con un código, tu equipo se suma a la red y la página te dice qué parte le tocó.

## Lo que DEI no promete
- **Velocidad:** no hay un número garantizado. Depende de la red y de los equipos. La página muestra lo que mide.
- **Privacidad:** los equipos que procesan una parte ven el texto que procesan.
- **Recursos:** DEI usa la RAM y el disco que elijas, hasta el tope que pongas.

## Requisitos
- Windows 10 u 11 y conexión a internet.
- Tope de RAM de al menos 2 GB (la página no deja poner menos).
- Espacio libre en disco: al pegar el código, la página dice "Disco: el bloque puede ocupar hasta X GB (…) y hay Y GB libres." Es el peor caso: si no alcanza, avisa "No alcanza el disco…" y no te deja unirte hasta que liberes espacio. Mientras baja, la fila **Descarga** muestra "X GB bajados de Y GB".

## Pasos
1. Descomprimí `DEI-0.0.0-windows.zip` (clic derecho → **Extraer todo**) en una carpeta que conserves, por ejemplo Documentos.
2. Abrí esa carpeta y hacé doble clic en `dei-app.exe`. No aparece ninguna ventana negra: se abre una página en tu navegador, en la dirección `127.0.0.1:8140`. Si no se abre sola, escribí esa dirección a mano.
3. Si aparece "Windows protegió su PC", tocá **Más información** → **Ejecutar de todas formas**. *(Hipótesis: el aviso es el estándar de Windows para programas sin firma. No verificado en una PC limpia.)*
4. En la sección **Unirme**, pegá el código `dei1.…` que te pasaron, mirá el aviso de disco que aparece y tocá **Unirme**. Puede tardar hasta 30 segundos.
5. En la sección **Tope de RAM**, poné los GB que ofrece tu equipo y tocá **Guardar**.
6. Esperá. Cuando la fila **Bloque** de la sección **Estado** muestre `capas X–Y`, tu equipo ya tiene su parte. En el **Log** aparece la línea `listo: bloque X..=Y en su lugar; sirviendo`. Ese es el "listo".
   - El aviso verde "Listo: el equipo se unió y espera un bloque" aparece antes. **No** quiere decir que el bloque ya esté bajado.
   - Si en cambio aparece "En reserva: la red no necesita tu equipo por ahora.", todo está bien: tu equipo queda conectado y entra si hace falta.
7. Opcional: en **Acceso directo**, tocá **Crear acceso directo** para tener "DEI" en el Escritorio y en el menú Inicio.

Botones útiles: **Copiar log** copia el log al portapapeles. **Abrir carpeta** abre la carpeta de datos.

Esta guía no cubre usar DEI como API: eso no es para quien hace la prueba.

## Cómo salir
En la página, sección **Salir**, tocá **Salir**. Pregunta "¿Seguro? Dejás de aportar a la red"; si aceptás, para el nodo, cierra DEI y la página dice "Listo: DEI se cerró. Ya podés cerrar esta pestaña." Si no responde: Ctrl+Shift+Esc → pestaña **Detalles** → terminar `dei-app.exe` y `dei.exe`.

## Desinstalar
1. Cerrá DEI (ver arriba).
2. Borrá la carpeta donde descomprimiste el zip.
3. Borrá la carpeta de datos: pegá `%LOCALAPPDATA%\DEI` en la barra de direcciones del Explorador. Ahí están el tope, los logs (`dei-app.log`, `dei-nodo.log`) y lo que bajó el equipo.
4. Si creaste el acceso directo, borrá "DEI" del Escritorio y del menú Inicio.

## Qué anotar durante la prueba
Anotá cada duda con la hora. Lo que hay que registrar está en `docs/pruebas/puerta3-punto1.md`.
