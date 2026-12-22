#!/bin/sh
# Builds the probe renderer (render + measure in Rust) and runs a fit; resumable: finished
# samples are rows in the fits file and are skipped on restart.
# usage: voice-knobs/run.sh v4 [nproc]            per-sample v4 fits of all samples
#        voice-knobs/run.sh scheme NAME [nproc]   scheme NAME on the train singers (after v4)
#        voice-knobs/run.sh apply NAME [nproc]    scheme NAME's shared values, validation singers
# Each scheme works on its own copy, fits-NAME.jsonl, so several can run at once.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/.." && pwd)
if [ "$1" = v4 ]; then nproc=${2:-$(getconf _NPROCESSORS_ONLN)}; else nproc=${3:-$(getconf _NPROCESSORS_ONLN)}; fi
if [ ! -x "$root/target/release/examples/voice_serve" ]; then
  (cd "$root" && cargo build --release -p chiff --example voice_serve)
fi
if [ ! -x "$here/venv/bin/python" ]; then
  python3 -m venv "$here/venv" && "$here/venv/bin/pip" install -q numpy scipy
fi
export VOICE_SERVE_BIN="$root/target/release/examples/voice_serve"
export KNOBS_FR="$here/frames" KNOBS_RUST=1
py="$here/venv/bin/python -I"
cd "$here"
case "$1" in
  v4) $py scripts/fit5.py fits.jsonl v4 "$nproc" 100 18 all v4 2>&1 | tee -a v4.log ;;
  scheme)
    [ -f "fits-$2.jsonl" ] || cp fits.jsonl "fits-$2.jsonl"
    $py scripts/fit6.py "fits-$2.jsonl" schemes.json "$2" "$nproc" 2 25 12 40 16 60 2>&1 | tee -a "$2.log" ;;
  apply) $py scripts/fit6.py "fits-$2.jsonl" schemes.json "$2" "$nproc" 0 25 12 0 0 0 2>&1 | tee -a "$2-apply.log" ;;
  *) echo "usage: $0 v4|scheme NAME|apply NAME [nproc]" >&2; exit 2 ;;
esac
