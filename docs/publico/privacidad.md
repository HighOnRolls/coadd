# Política de privacidad de Coadd / Coadd Privacy Policy

Última actualización / Last updated: 2026-12-12

---

## Español

**Coadd** es un programa para Windows que junta computadoras comunes para correr entre todas un modelo de inteligencia artificial. Lo publica **Fastersing**.

### Qué datos tiene Coadd y dónde quedan

- **Tus conversaciones** con el modelo y con la recepcionista se guardan **solo en tu PC**, en la carpeta de datos de Coadd (`%LOCALAPPDATA%\Coadd`). Podés borrarlas todas desde la página de la app.
- **No hay cuentas, ni publicidad, ni telemetría.** Coadd no nos manda estadísticas de uso, ni errores, ni nada que te identifique. Fastersing no opera servidores que reciban tus mensajes.
- La recepcionista (el asistente que explica cómo funciona Coadd) corre **en tu propia PC, sin internet**.

### Qué sale de tu PC

Coadd solo se comunica por internet para lo que vos pedís:

1. **Participar en una red de equipos.** Al unirte a una red o crear una, tu PC se conecta con las otras PC de esa red (directamente o a través de un relay que la red elige). Lo que viaja entre PC va **cifrado**.
2. **Descargar un modelo.** Los modelos se bajan desde el sitio de origen del modelo (por ejemplo Hugging Face). Ese sitio ve tu dirección IP, como en cualquier descarga.
3. **Crear una red.** Si no indicás la dirección pública de tu relay, Coadd consulta `api.ipify.org` para saber tu IP pública. Ese servicio ve tu IP.
4. **Avisos de actualización:** apagados por defecto. Solo se activan si vos escribís una dirección en Ajustes.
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

1. **Taking part in a network of computers.** When you join or create a network, your PC connects to the other PCs in it (directly or through a relay the network chooses). Traffic between PCs is **encrypted**.
2. **Downloading a model.** Models are downloaded from the model's source site (for example Hugging Face). That site sees your IP address, as with any download.
3. **Creating a network.** If you don't give your relay's public address, Coadd queries `api.ipify.org` to learn your public IP. That service sees your IP.
4. **Update notices:** off by default. They only turn on if you enter an address in Settings.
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

Contacto / Contact: CONTACTO_PENDIENTE@coadd
