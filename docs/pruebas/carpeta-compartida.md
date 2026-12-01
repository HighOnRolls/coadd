# Carpeta compartida para actualizar las PCs prestadas

Lo hace quien administra la PC principal, con cuenta de administrador. Windows 10 Pro.
Sirve para que `actualizar.bat` (en la PC prestada) copie `dei.exe` desde acá.

## 1. Crear la carpeta y poner dei.exe

1. Abrir el Explorador de archivos y crear la carpeta `D:\dev\dei-compartida`
   (botón derecho en `D:\dev` > Nuevo > Carpeta > escribir `dei-compartida`).
2. Copiar ahí la versión nueva de `dei.exe`, con ese nombre exacto.

## 2. Compartirla por red

1. Botón derecho sobre `dei-compartida` > **Propiedades**.
2. Pestaña **Compartir** > botón **Uso compartido avanzado...**.
3. Marcar **Compartir esta carpeta**.
4. En **Nombre del recurso compartido** dejar o escribir `dei`
   (tiene que coincidir con `CARPETA_COMPARTIDA` del `config.txt`: `\\<nombre-de-la-PC>\dei`).
5. Botón **Permisos** > seleccionar **Todos** > marcar **Lectura** (solo lectura alcanza) > **Aceptar**.
6. **Aceptar** en la ventana de uso compartido avanzado.
7. Pestaña **Seguridad** > **Editar...** > **Agregar...** > escribir `Todos` > **Aceptar** >
   marcar **Lectura** para **Todos** > **Aplicar** > **Aceptar**.

## 3. Permitir el acceso desde la red

1. Panel de control > Redes e Internet > Centro de redes y recursos compartidos >
   **Cambiar configuración de uso compartido avanzada**.
2. En el perfil **Privado**: marcar **Activar la detección de redes** y
   **Activar el uso compartido de archivos e impresoras**.
3. **Guardar cambios**.

Nota: si la red en la que está la PC principal figura como **Pública**, Windows
bloquea el uso compartido. Cambiarla a **Privada** en Configuración > Red e Internet >
Propiedades de la conexión.

## 4. Comprobar

Desde la PC prestada (o desde cualquier PC de la red), abrir el Explorador y escribir en la
barra de direcciones `\\<nombre-de-la-PC>\dei`. Tiene que aparecer `dei.exe`.
El nombre de la PC: Configuración > Sistema > Acerca de > **Nombre del dispositivo**.
Si el nombre no resuelve, probar con la IP de la PC principal: `\\192.168.x.x\dei`.

## Pendiente de confirmar

- Que la PC prestada y la PC principal se vean en la misma red (el punto de acceso del celular
  puede aislar los equipos). Sin probarlo en el lugar, no está verificado.
