# Levantar `dei` como relay en un servidor Linux

Un relay deja que los equipos detras de un router se encuentren sin abrir puertos. Sin proveedor
especifico: sirve cualquier servidor Linux con IP publica (un VPS gratuito, una Raspberry en tu casa
con el puerto abierto, etc.). El relay **no ve el contenido**: con clave de red todo va cifrado de
punta a punta; solo reenvia bytes.

## 1. Binario y clave

```bash
# El binario `dei` compilado para Linux (cargo build --release -p dei-cli) en /usr/local/bin/dei
sudo useradd --system --create-home --home-dir /var/lib/dei dei
sudo -u dei mkdir -p /var/lib/dei
# Misma clave de red que la de la red privada (la que genero el anfitrion con `dei red crear`):
#   <carpeta de la red>/red.psk  ->  copiarla al servidor como /var/lib/dei/red.psk (chmod 600)
# Sin --clave-red el relay le sirve a cualquiera: usarla.
```

La identidad del relay (`/var/lib/dei/relay.key`) se crea sola la primera vez. **Su PeerId es parte
de la direccion**: no la borres, o hay que emitir invitaciones nuevas.

## 2. Servicio systemd

`/etc/systemd/system/dei-relay.service`:

```ini
[Unit]
Description=DEI relay
After=network-online.target
Wants=network-online.target

[Service]
User=dei
ExecStart=/usr/local/bin/dei relay \
    --escuchar /ip4/0.0.0.0/tcp/4001 \
    --clave /var/lib/dei/relay.key \
    --clave-red /var/lib/dei/red.psk
Restart=always
RestartSec=3
# Topes por defecto de un relay publico (se cambian con flags de `dei relay`):
#   32 GiB y 24 h por circuito, 128 reservas (4 por par), 64 circuitos (8 por par).
LimitNOFILE=4096
NoNewPrivileges=true
ProtectSystem=strict
ProtectHome=true
ReadWritePaths=/var/lib/dei

[Install]
WantedBy=multi-user.target
```

```bash
sudo systemctl daemon-reload
sudo systemctl enable --now dei-relay
journalctl -u dei-relay -n 20      # tiene que decir: escuchando en /ip4/.../tcp/4001/p2p/<PeerId>
```

Esa ultima linea trae el `/p2p/<PeerId>` que va en la invitacion.

## 3. Puerto y firewall

TCP 4001 de entrada (o el puerto que hayas puesto en `--escuchar`).

```bash
sudo ufw allow 4001/tcp                       # Ubuntu/Debian con ufw
# o, con firewalld:  sudo firewall-cmd --permanent --add-port=4001/tcp && sudo firewall-cmd --reload
```

En un proveedor de nube, ademas hay que abrir el puerto en el panel del proveedor (grupo de
seguridad / lista de entrada). Detras de un router casero: reenviar ese puerto TCP al servidor.

## 4. Nombre estable con DuckDNS (opcional)

1. Guardar el token de DuckDNS en `~/.config/dei/duckdns.txt` (una linea, solo el token; `chmod 600`).
   En Windows: `%APPDATA%\DEI\duckdns.txt`. El token **no va en el repo ni en la linea de comandos**.
2. Actualizar la IP: `scripts/relay/duckdns.sh dei-relay1` (Windows: `scripts\relay\duckdns.ps1 -Subdominio dei-relay1`).
3. Para mantenerla al dia en un servidor con IP dinamica: `*/5 * * * * /ruta/a/scripts/relay/duckdns.sh dei-relay1`
   en el crontab del usuario.

## 5. Usarlo en una red

La direccion del relay es `/dns4/dei-relay1.duckdns.org/tcp/4001/p2p/<PeerId>`. Se puede repetir
para tener varios relays en distintos lugares (el primero que responda se usa; si se cae, el resto
sigue andando):

```bash
dei red crear --modelo m.gguf --url-modelo https://... \
    --relay-publico /dns4/dei-relay1.duckdns.org/tcp/4001/p2p/<PeerId1> \
    --relay-publico /dns4/dei-relay2.duckdns.org/tcp/4001/p2p/<PeerId2>
```

(Un `--relay-publico host:puerto` sin `/p2p` es el relay de **este** equipo; a lo sumo uno.)
`dei invitacion crear` acepta `--relay` y `--relay-alternativo` (repetible) con el mismo formato.

## Cuanto mueve un relay

Ver `docs/reportes/T3.19.md`: un pedido largo (4000 posiciones) mueve del orden de 30 a 90 MiB por
circuito y un nodo generando sin parar 24 h, unos 5 a 14 GiB: por debajo del tope de 32 GiB.
