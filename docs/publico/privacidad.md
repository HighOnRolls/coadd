# Política de privacidad de Coadd / Coadd Privacy Policy

Última actualización / Last updated: 2026-12-13

---

## Español

**Coadd** es un programa para Windows que junta computadoras comunes para correr entre todas un modelo de inteligencia artificial. Lo publica **Fastersing**.

### Qué datos tiene Coadd y dónde quedan

- **Tus conversaciones** con el modelo y con la recepcionista se guardan **solo en tu PC**, en la carpeta de datos de Coadd (`%LOCALAPPDATA%\Coadd`). Podés borrarlas todas desde la página de la app.
- **No hay cuentas, ni publicidad, ni telemetría.** Coadd no nos manda estadísticas de uso, ni errores, ni nada que te identifique. Fastersing no opera servidores que reciban tus mensajes.
- La recepcionista (el asistente que explica cómo funciona Coadd) corre **en tu propia PC, sin internet**.

### Qué sale de tu PC

Coadd solo se comunica por internet para lo que vos pedís:

1. **Participar en una red de equipos.** Al unirte a una red o crear una, tu PC se conecta con las otras PC de esa red (directamente o a través de un relay). Lo que viaja entre PC va **cifrado**.
   - **Relay compartido de Coadd.** Por defecto, para que nadie tenga que abrir puertos en su router, las PC se encuentran a través de un relay compartido que corre el proyecto (servidor en Hetzner, `2.29.186.152`). Ese relay **ve las direcciones IP** de las PC que lo usan y **el tamaño y el momento del tráfico cifrado** que pasa por él; **no puede leer el contenido** (va cifrado de punta a punta entre las PC) y no guarda conversaciones. Cada red sigue protegida por su clave: una PC que no la tiene no puede pedir nada a la red aunque pase por el mismo relay. Quien crea una red puede elegir, como opción avanzada, usar su propio relay en vez del compartido.
2. **Descargar un modelo.** Los modelos se bajan desde el sitio de origen del modelo (por ejemplo Hugging Face). Ese sitio ve tu dirección IP, como en cualquier descarga.
3. **Crear una red.** Con el relay compartido (lo normal) Coadd no consulta tu IP pública. Solo si elegís usar tu propio relay sin indicar su dirección, Coadd consulta `api.ipify.org` para saber tu IP pública, y ese servicio ve tu IP.
4. **Avisos de actualización y lista de relays:** Coadd baja de vez en cuando un archivo firmado (`coadd-remoto.json`, en `highonrolls.github.io`) con la versión nueva, el catálogo de modelos y la lista de relays compartidos. Ese sitio ve tu dirección IP, como en cualquier descarga. Se puede apagar escribiendo una dirección vacía en Ajustes.
5. **Juego opcional (Freedoom):** si elegís jugarlo, se descarga desde GitHub.

### Lo que tenés que saber sobre el texto que escribís en una red

Un modelo grande se corta en bloques de capas y cada PC de la red guarda uno. **Tu texto entra por la primera PC**; las demás reciben números intermedios, y de esos números se puede reconstruir parte del texto. **No escribas en una red lo que no le contarías a quienes la integran.** Las conversaciones que no usan una red (la charla con la recepcionista) no salen de tu PC.

### Lo que Coadd usa de tu equipo

Usa CPU, memoria y red **solo mientras aportás** a una red, y solo para correr el modelo que elegiste compartir. Podés fijar un tope de memoria y dejar de aportar cuando quieras. **Coadd no mina criptomonedas** ni usa tu equipo para ninguna otra cosa.

### Tus derechos

Como los datos quedan en tu PC, los controlás vos: podés borrar las conversaciones desde la app o desinstalar Coadd (se borra el paquete; la carpeta `%LOCALAPPDATA%\Coadd` se puede eliminar a mano).

### Menores

Coadd no está dirigido a menores de 13 años y no recolecta datos de nadie.

### Cambios y contacto

Si esta política cambia, se publica acá con una nueva fecha.

---

## English

**Coadd** is a Windows program that pools ordinary computers to run an AI model together. It is published by **Fastersing**.

### What data Coadd holds and where it stays

- **Your conversations** with the model and with the receptionist are stored **only on your PC**, in Coadd's data folder (`%LOCALAPPDATA%\Coadd`). You can delete them all from the app's page.
- **No accounts, no ads, no telemetry.** Coadd does not send us usage statistics, error reports, or anything that identifies you. Fastersing runs no servers that receive your messages.
- The receptionist (the assistant that explains how Coadd works) runs **on your own PC, offline**.

### What leaves your PC

Coadd only uses the internet for what you ask it to do:

1. **Taking part in a network of computers.** When you join or create a network, your PC connects to the other PCs in it (directly or through a relay). Traffic between PCs is **encrypted**.
   - **Coadd shared relay.** By default, so nobody has to open ports on their router, PCs find each other through a shared relay run by the project (a Hetzner server, `2.29.186.152`). That relay **sees the IP addresses** of the PCs that use it and **the size and timing of the encrypted traffic** passing through it; it **cannot read the content** (it is encrypted end to end between the PCs) and it stores no conversations. Each network is still protected by its key: a PC without the key cannot request anything from the network even if it goes through the same relay. Whoever creates a network can choose, as an advanced option, to use their own relay instead of the shared one.
2. **Downloading a model.** Models are downloaded from the model's source site (for example Hugging Face). That site sees your IP address, as with any download.
3. **Creating a network.** With the shared relay (the normal case) Coadd does not look up your public IP. Only if you choose to use your own relay without giving its address does Coadd query `api.ipify.org` to learn your public IP, and that service sees your IP.
4. **Update notices and relay list:** from time to time Coadd downloads a signed file (`coadd-remoto.json`, from `highonrolls.github.io`) with the new version, the model catalog and the list of shared relays. That site sees your IP address, as with any download. You can turn it off by entering an empty address in Settings.
5. **Optional game (Freedoom):** if you choose to play it, it is downloaded from GitHub.

### What you should know about text you type into a network

A large model is split into blocks of layers and each PC in the network holds one. **Your text enters through the first PC**; the others receive intermediate numbers, and part of the text can be reconstructed from those numbers. **Don't type into a network anything you wouldn't tell the people running it.** Conversations that don't use a network (the chat with the receptionist) never leave your PC.

### What Coadd uses from your computer

It uses CPU, memory and network **only while you are contributing** to a network, and only to run the model you chose to share. You can set a memory cap and stop contributing at any time. **Coadd does not mine cryptocurrency** and does not use your computer for anything else.

### Your rights

Because the data stays on your PC, you control it: delete conversations from the app or uninstall Coadd (the package is removed; the `%LOCALAPPDATA%\Coadd` folder can be deleted by hand).

### Children

Coadd is not directed at children under 13 and collects no one's data.

### Changes and contact

If this policy changes, the new version is published here with a new date.

---

Contacto / Contact: coadd.fastersing@gmail.com
