#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
out=$(mktemp -d "$PWD/target/provider.XXXXXXXX")
trap 'rm -rf -- "$out"' EXIT
flags=()
if [[ -n ${QUARTZ_SHADER_HEADER:-} ]]; then flags=(-include "$QUARTZ_SHADER_HEADER"); fi
cc "${flags[@]}" -ffreestanding -fPIC -fno-plt -fno-stack-protector -Os -Iuserspace/c -c tests/c/provider.c -o "$out/provider.o"
cp tests/c/pixels.imports "$out/provider.imports"
cargo run --offline -- c "$out/Provider.gem" "$out/provider.o"
cat "$out/Provider.gem/assets/lib/"{start,module-0} >"$out/provider.gem"
printf 'screen video 640x480 gpu\nout console\n' >"$out/provider.plan"
QUARTZ_HOST_GL=1 timeout 30 ../quartz-framework/with-gpu 640x480 target/proof/runner "$out/provider.plan" "$out/provider.gem"
