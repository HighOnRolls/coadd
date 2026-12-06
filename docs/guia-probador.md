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
- Espacio libre en disco: al pegar el código, la página dice "Disco: el bloque puede ocupar hasta X GB (…) y hay Y GB libres." Es el peor caso: si no alcanza, avisa "No alcanza el disco…" y no te deja unirte hasta que liberes espacio. Mientras baja, el paso 2 muestra "X de Y GB".

## Pasos
1. Descomprimí `DEI-0.0.0-windows.zip` (clic derecho → **Extraer todo**) en una carpeta que conserves, por ejemplo Documentos.
2. Abrí esa carpeta y hacé doble clic en `dei-app.exe`. No aparece ninguna ventana negra: se abre una página en tu navegador, en la dirección `127.0.0.1:8140`. Si no se abre sola, escribí esa dirección a mano.
3. Si aparece "Windows protegió su PC", tocá **Más información** → **Ejecutar de todas formas**. *(Hipótesis: el aviso es el estándar de Windows para programas sin firma. No verificado en una PC limpia.)*
4. Arriba de todo, **¿Qué es esto?** explica en tres frases qué es DEI, qué hace tu PC y qué ganás (poder usar el modelo desde la misma página). Debajo, **Progreso** muestra cuatro pasos (○ pendiente, … en curso, ✔ hecho):
   1. "Conectando con la red"
   2. "Bajando tu parte del modelo (X de Y GB)"
   3. "Preparando tu parte"
   4. "Listo: tu PC está aportando a la red (capas X–Y)"
5. En la sección **Unirme**, pegá el código `dei1.…` que te pasaron, mirá el aviso de disco que aparece y tocá **Unirme**. Puede tardar hasta 30 segundos. **Solo la primera vez:** las próximas veces que abras `dei-app.exe` la página dice "Volviendo a conectarte a la red…" y se une sola, sin pegar nada.
6. En la sección **Tope de RAM**, poné los GB que ofrece tu equipo y tocá **Guardar** (se aplica al próximo arranque del nodo).
7. Esperá. Cuando el paso 4 diga "Listo: tu PC está aportando a la red (capas X–Y)" y arriba aparezca "Aportando hace … con las capas X–Y", tu equipo ya tiene su parte. Ese es el "listo".
   - El mensaje verde "Conectado: ahora la red te asigna tu parte" aparece antes. **No** quiere decir que el bloque ya esté bajado.
   - Si en cambio aparece "En reserva: la red no necesita tu equipo por ahora. Tu PC queda conectada y entra si hace falta.", todo está bien.
   - Si algo falla, el paso lo dice en una frase, por ejemplo "No se pudo conectar con la red: revisá internet y que el anfitrión esté prendido." o "La invitación ya no sirve: pedile una nueva a quien te invitó."
8. Al llegar al primer "listo" aparecen **tres preguntas** de 30 segundos (¿Qué es este programa, en tus palabras? ¿Qué está haciendo tu computadora ahora? ¿Qué tendrías que hacer mañana para seguir aportando?). Podés responderlas o tocar **Saltear**. Se guardan solo en tu PC (`encuesta.json` en la carpeta de datos); no se mandan a ningún lado. Aparecen una sola vez.
9. Opcional: en **Acceso directo**, tocá **Crear acceso directo** para tener "DEI" en el Escritorio y en el menú Inicio.
10. Opcional: en **Iniciar con Windows**, tildá la casilla "Abrir DEI al encender la PC". Está apagada por defecto. Al encender la PC, DEI arranca sin abrir la página y se vuelve a unir solo; para verla, usá el acceso "DEI". Destildala para quitarlo.

11. **Usar el modelo (T3.17):** cuando ya te uniste, aparece la sección **Usar el modelo**. Escribí una pregunta, tocá **Enviar** y la respuesta va apareciendo de a poco. La conversación se guarda solo en la página: se pierde al cerrarla. Debajo dice "Lo que escribís lo procesan las computadoras de esta red." (así es hoy: todavía no hay privacidad entre las computadoras de la red). Si mandás otra pregunta mientras la anterior no terminó, la red responde "ya tenés un pedido en curso". Funciona aunque tu PC esté "en reserva", mientras la red esté sirviendo. Tiene un tope de respuesta (por defecto 1024 tokens, lo fija el anfitrión).
12. Opcional, otros programas de tu PC: la app también habla como OpenAI en `http://127.0.0.1:8140/v1` (el puerto de la página). Prueba: `curl http://127.0.0.1:8140/v1/chat/completions -H "Content-Type: application/json" -d "{\"messages\":[{\"role\":\"user\",\"content\":\"Hola\"}],\"max_tokens\":64}"` (cmd de Windows; en PowerShell usá `curl.exe`).

Lo técnico (estado, log, memoria del nodo) está en **Detalles técnicos**, cerrado por defecto: ahí también están **Copiar log** y **Abrir carpeta**.

## Cómo salir
En la página, sección **Salir**, tocá **Salir**. Pregunta "¿Seguro? Dejás de aportar a la red"; si aceptás, para el nodo, cierra DEI y la página dice "Listo: DEI se cerró. Ya podés cerrar esta pestaña." Si no responde: Ctrl+Shift+Esc → pestaña **Detalles** → terminar `dei-app.exe` y `dei.exe`.

## Desinstalar
1. Cerrá DEI (ver arriba).
2. Borrá la carpeta donde descomprimiste el zip.
3. Borrá la carpeta de datos: pegá `%LOCALAPPDATA%\DEI` en la barra de direcciones del Explorador. Ahí están el tope, `encuesta.json`, los logs (`dei-app.log`, `dei-nodo.log`) y lo que bajó el equipo.
4. Si creaste el acceso directo, borrá "DEI" del Escritorio y del menú Inicio. Si tildaste **Iniciar con Windows**, destildala antes de borrar la carpeta.

## Qué anotar durante la prueba
Anotá cada duda con la hora. Lo que hay que registrar está en `docs/pruebas/puerta3-punto1.md`.
