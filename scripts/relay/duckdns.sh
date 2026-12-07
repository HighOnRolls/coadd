#!/usr/bin/env bash
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# T3.19: actualiza la IP de un subdominio de DuckDNS (Linux, para un servidor).
# Uso:  scripts/relay/duckdns.sh dei-relay1 [ip]
#       (sin ip, DuckDNS toma la IP desde la que se llama)
# El token se lee de ~/.config/dei/duckdns.txt (una linea, solo el token). Nunca va por la linea
# de comandos ni dentro del repo, y el script no lo imprime.
set -euo pipefail

sub="${1:-}"
ip="${2:-}"
if [[ ! "$sub" =~ ^[a-z0-9][a-z0-9-]{0,62}$ ]]; then
    echo "uso: $0 <subdominio> [ip]  (solo minusculas, numeros y guiones; sin .duckdns.org)" >&2
    exit 2
fi
if [[ -n "$ip" && ! "$ip" =~ ^[0-9a-fA-F:.]{2,45}$ ]]; then
    echo "ip invalida" >&2
    exit 2
fi

archivo="${XDG_CONFIG_HOME:-$HOME/.config}/dei/duckdns.txt"
if [[ ! -f "$archivo" ]]; then
    echo "falta $archivo: crearlo con una sola linea que tenga el token de DuckDNS (chmod 600)." >&2
    exit 2
fi
token="$(head -n 1 "$archivo" | tr -d '[:space:]')"
if [[ ! "$token" =~ ^[0-9a-fA-F-]{8,64}$ ]]; then
    echo "el contenido de $archivo no parece un token de DuckDNS (una linea, solo el token)." >&2
    exit 2
fi

# La URL va por stdin (--config -) y no por argumentos: el token no aparece en `ps`.
respuesta="$(printf 'url = "https://www.duckdns.org/update?domains=%s&token=%s&ip=%s"\n' "$sub" "$token" "$ip" \
    | curl --silent --show-error --max-time 20 --config - 2>/dev/null)" || {
    echo "no se pudo llamar a DuckDNS (sin internet o servicio caido)." >&2
    exit 1
}
if [[ "$respuesta" == OK* ]]; then
    echo "DuckDNS: $sub.duckdns.org actualizado."
    exit 0
fi
echo "DuckDNS rechazo la actualizacion (respuesta: $respuesta). Revisar el token y el nombre del subdominio." >&2
exit 1
