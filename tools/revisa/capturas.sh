#!/bin/bash
# Fotos del juego sin pantalla ni tarjeta gráfica (Linux, con Xvfb).
#
#   tools/revisa/capturas.sh CARPETA [ARMA] [SEGUNDOS]
#
# Sin ARMA: menú, pueblo, soldados y todas las armas. Con ARMA (número en
# `sim::GUNS`), solo los soldados y las armas desde esa. Cada arma son seis fotos:
# cadera, apuntando, cerrojo atrás y tres momentos de la recarga.
# Variables: DEIA_RECARGA=1 (seis momentos de la recarga), DEIA_VISTAS=1 (menos
# fotos de soldados), DEIA_IDIOMA=eu|es|en…
# Sin tarjeta gráfica cada arma tarda unos 40 s; el arranque, otros 60.
set -e
cd "$(dirname "$0")/../.."
[ -n "$1" ] || { sed -n 2,14p "$0"; exit 1; }
cargo build --release
[ -n "$2" ] && export DEIA_SOLDADOS="$2"
DEIA_CAPTURA="$(realpath -m "$1")" timeout "${3:-900}" xvfb-run -a -s "-screen 0 1280x720x24" target/release/eginbeharraren-deia || true
ls "$1"
