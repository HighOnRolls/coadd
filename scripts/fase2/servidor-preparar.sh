#!/usr/bin/env bash
# T2.8 - Prepara el servidor de la fase 2 (Ubuntu 24.04 x86_64). Idempotente: se puede correr de nuevo.
# Se corre por SSH desde la PC (la PC sube antes ~/dei-fase2/dei-repo.tar.gz con subir-al-servidor.ps1).
# Qué hace: instala dependencias, compila `dei` en release desde el .tar.gz (el repo es privado: no se clona),
# baja Qwen3-30B-A3B Q6_K, verifica su sha256 y corta los bloques 36-47 y 18-47 (escribe sus sha256).
set -euo pipefail

BASE="${DEI_BASE:-$HOME/dei-fase2}"
TAR="$BASE/dei-repo.tar.gz"
SRC="$BASE/src"
BIN="$BASE/bin"
MOD="$BASE/modelos"
BLO="$BASE/bloques"
# Modelo: Qwen3-30B-A3B Q6_K oficial de Qwen. Mismo archivo que usa la PC (sha256 anotado en T1.22; el tamano y
# el sha256 coinciden con el oid LFS que publica la API de Hugging Face, verificado el 2026-12-03).
URL="https://huggingface.co/Qwen/Qwen3-30B-A3B-GGUF/resolve/main/Qwen3-30B-A3B-Q6_K.gguf"
SHA_Q6="0c1754eaf4514d9cb6aaf1a6a2c15cd496d56b8413843b2ea9328f215a5eb8ff"
TAM_Q6=25092531712
GGUF="$MOD/Qwen3-30B-A3B-Q6_K.gguf"
# Para el ensayo en seco con otro modelo (por ejemplo Qwen3-0.6B) se puede cambiar, pero sin tocar el sha de Q6.

log() { echo "[$(date +%H:%M:%S)] $*"; }
SUDO=""; [ "$(id -u)" -ne 0 ] && SUDO="sudo"

mkdir -p "$BASE" "$SRC" "$BIN" "$MOD" "$BLO"
[ -f "$TAR" ] || { echo "falta $TAR (subilo con subir-al-servidor.ps1)"; exit 1; }

# 0. Espacio: Q6 (25 GB) + bloque 18-47 (~19 GB) + 36-47 (~6 GB) + compilacion (~3 GB)
LIBRE_GB=$(df -BG --output=avail "$BASE" | tail -1 | tr -dc 0-9)
log "espacio libre: ${LIBRE_GB} GB"
[ "$LIBRE_GB" -ge 60 ] || { echo "hacen falta 60 GB libres, hay $LIBRE_GB"; exit 1; }

# 1. Paquetes
log "paquetes"
export DEBIAN_FRONTEND=noninteractive
$SUDO apt-get update -qq
$SUDO apt-get install -y -qq build-essential cmake clang libclang-dev git curl pkg-config ca-certificates

# 2. Rust (el toolchain exacto lo fija rust-toolchain.toml del repo)
if ! command -v cargo >/dev/null 2>&1 && [ ! -x "$HOME/.cargo/bin/cargo" ]; then
  log "rustup"
  curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain none
fi
export PATH="$HOME/.cargo/bin:$PATH"

# 3. Compilar dei desde el tar.gz (se recompila solo si el tar.gz cambio)
SHA_TAR=$(sha256sum "$TAR" | cut -d' ' -f1)
if [ -x "$BIN/dei" ] && [ "$(cat "$BASE/compilado.sha256" 2>/dev/null || true)" = "$SHA_TAR" ]; then
  log "dei ya compilado para este tar.gz"
else
  log "compilando dei (release)"
  rm -rf "$SRC"; mkdir -p "$SRC"
  tar -xzf "$TAR" -C "$SRC"
  ( cd "$SRC" && cargo build --release -p dei-cli )
  cp "$SRC/target/release/dei" "$BIN/dei"
  echo "$SHA_TAR" > "$BASE/compilado.sha256"
fi
"$BIN/dei" --help >/dev/null
sha256sum "$BIN/dei" | tee "$BASE/dei.sha256"

# 4. Modelo (curl -C - reanuda una descarga cortada)
verificar_q6() { [ -f "$GGUF" ] && [ "$(stat -c %s "$GGUF")" = "$TAM_Q6" ] && [ "$(sha256sum "$GGUF" | cut -d' ' -f1)" = "$SHA_Q6" ]; }
if verificar_q6; then
  log "Q6 ya descargado y verificado"
else
  log "bajando Q6 (25 GB)"
  curl -L --fail --retry 20 --retry-delay 5 -C - -o "$GGUF" "$URL"
  log "verificando sha256 de Q6"
  verificar_q6 || { echo "sha256/tamano de Q6 NO coincide con $SHA_Q6"; exit 1; }
fi

# 5. Bloques (sin --sin-cabeza: son el ultimo bloque del plan, llevan la cabeza de salida)
cortar() { # desde hasta nombre
  local out="$BLO/$3.gguf"
  if [ -f "$out.listo" ]; then log "$3 ya cortado"; return; fi
  log "cortando $3"
  rm -f "$out"
  "$BIN/dei" bloque cortar --modelo "$GGUF" --desde "$1" --hasta "$2" --salida "$out"
  touch "$out.listo"
}
cortar 36 47 q6-36-47
cortar 18 47 q6-18-47
( cd "$BLO" && sha256sum q6-36-47.gguf q6-18-47.gguf | tee "$BASE/bloques.sha256" )
# 6. PeerId de la clave fija (se crea la clave; el nodo escucha 5 s en local y se corta)
timeout 5 "$BIN/dei" nodo --escuchar /ip4/127.0.0.1/tcp/0 --clave "$BASE/servidor.key" 2>&1   | grep -m1 -o '/p2p/[A-Za-z0-9]*' | sed 's#/p2p/##' > "$BASE/peer_id.txt" || true
[ -s "$BASE/peer_id.txt" ] || { echo "no pude leer el PeerId"; exit 1; }
log "PeerId del servidor: $(cat "$BASE/peer_id.txt")"
log "LISTO. sha256 en $BASE/bloques.sha256 (el de q6-18-47 debe ser 6156304e... igual que en MELINA)"
