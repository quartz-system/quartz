#!/usr/bin/env bash
# Run after "cargo run --offline -- demo" on a desktop with KVM and VirGL.
set -euo pipefail
cd "$(dirname "$0")/.."
out=$(mktemp -d "$PWD/target/pixels.XXXXXX")
trap 'rm -rf -- "$out"' EXIT
flags=()
if [[ -n ${QUARTZ_SHADER_HEADER:-} ]]; then flags=(-include "$QUARTZ_SHADER_HEADER"); fi
cc "${flags[@]}" -ffreestanding -fPIC -fno-plt -fno-stack-protector -Os -Iuserspace/c -c tests/c/pixels.c -o "$out/pixels.o"
cp tests/c/pixels.imports "$out"
cargo run --offline -- c "$out/Pixels.gem" "$out/pixels.o"
cat "$out/Pixels.gem/assets/lib/"{start,module-0} > "$out/pixels.gem"
for renderer in gpu interactive; do
    printf 'screen video 1280x720 %s\nout console\n' "$renderer" > "$out/pixels.plan"
    display=(-display none -device virtio-gpu-pci)
    helper=()
    expected=software
    if [[ $renderer == gpu ]]; then
        display=(-display gtk,gl=on -device virtio-gpu-gl-pci)
        helper=(../quartz-framework/with-gpu 1280x720)
        expected=QG1
    fi
    status=0
    timeout 20 qemu-system-x86_64 -m 512 -machine q35 -accel kvm -cpu host \
        "${display[@]}" -nodefaults -no-reboot -device isa-debug-exit,iobase=0xf4,iosize=1 \
        -kernel target/proof/kernel.boot -initrd "$out/pixels.plan,$out/pixels.gem" \
        -debugcon stdio >"$out/native" || status=$?
    cat "$out/native"
    [[ $status == 1 ]] || { echo "QEMU status $status" >&2; exit 1; }
    grep -qx "quartz $expected" "$out/native"
    grep -qx "two color targets OK" "$out/native"
    grep -qx "depth texture OK" "$out/native"
    grep -qx "blit and pixel pack OK" "$out/native"
    grep -qx "render to texture OK" "$out/native"
    grep -qx "programmable pixels OK" "$out/native"
    grep -qx 'mip and pre-gamma pixels OK' "$out/native"
    timeout 20 "${helper[@]}" target/proof/runner "$out/pixels.plan" "$out/pixels.gem" >"$out/linux"
    diff -u "$out/native" "$out/linux"
done
