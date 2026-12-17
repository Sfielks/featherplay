#!/usr/bin/env bash
# Runs the AppImage rig in a distribution's container with Docker: installs the runtime
# packages (packages.sh runtime), checks the AppImage finds its libraries with only those
# (libs.sh), adds the rig's own and a sound server (packages.sh rig, sound), installs
# featherplay's .deb (Ubuntu, Debian) or .rpm (Fedora) from <rig>/release with the system's
# package manager (package.sh install), takes the container off the network, runs the tests
# (run.sh; with the package, its `package` test too) as an unprivileged user, and removes the
# package again (package.sh remove). Everything they write ends up in <rig>/out. The
# container is removed afterwards.
#
# Usage: container.sh <image> <rig dir>
#   <image>    ubuntu:22.04, ubuntu:24.04, debian:stable, fedora:latest, archlinux:latest
#   <rig dir>  the layout run.sh describes, mounted at /rig
set -uo pipefail

image=${1:?usage: container.sh <image> <rig dir>}
rig=$(cd "${2:?rig dir}" && pwd)
name=fp-rig-appimage-$$
arch=$(uname -m)
mkdir -p "$rig/out"
# The test user writes here; its uid inside isn't ours outside.
chmod 777 "$rig/out"

trap 'docker rm -f "$name" >/dev/null 2>&1' EXIT
docker pull -q "$image" >/dev/null
docker run -d --name "$name" -v "$rig:/rig" -e OUT=/rig/out "$image" sleep infinity >/dev/null
in_box() { docker exec "$name" "$@"; }

status=0
if ! in_box bash /rig/scripts/packages.sh runtime; then
    echo "::error::$image: the runtime packages didn't install"
    exit 1
fi
if ! in_box bash /rig/scripts/libs.sh "/rig/release/featherplay-$arch.AppImage"; then
    echo "::error::$image: the AppImage misses libraries with the runtime packages alone (libs.txt)"
    status=1
fi
if ! in_box bash /rig/scripts/packages.sh rig; then
    echo "::error::$image: the rig's packages didn't install"
    exit 1
fi
# Without a sound server run.sh skips the playback test, and says so.
if ! in_box bash /rig/scripts/packages.sh sound; then
    echo "::warning::$image: no sound server installed; the playback test is skipped"
fi
# The package for this distribution and architecture, if the rig has one (Arch: none).
deb_arch=amd64
[ "$arch" = aarch64 ] && deb_arch=arm64
pkg=
case $image in
ubuntu:* | debian:*) pkg=$(cd "$rig/release" && ls featherplay_*_"$deb_arch".deb 2>/dev/null | head -1) ;;
fedora:*) pkg=$(cd "$rig/release" && ls featherplay-*."$arch".rpm 2>/dev/null | head -1) ;;
esac
tests="start play update"
if [ -n "$pkg" ]; then
    if ! in_box bash /rig/scripts/package.sh install "/rig/release/$pkg"; then
        echo "::error::$image: $pkg didn't install as it should (pkg-results.txt)"
        status=1
    fi
    # Installed, even with a check failed: run it and remove it.
    if in_box test -x /usr/bin/featherplay; then
        tests="$tests package"
    fi
fi
in_box sh -c 'mkdir -p /tmp/.X11-unix && chmod 1777 /tmp/.X11-unix'
in_box useradd -m tester
# Offline from here: the app starts signed out with no network, and the update server is
# on 127.0.0.1 inside the container.
docker network disconnect bridge "$name"
if ! docker exec -u tester -w /home/tester -e OUT=/rig/out -e RIG_OFFLINE=1 \
    -e RIG_TESTS="$tests" "$name" bash /rig/scripts/run.sh; then
    status=1
fi
if [[ " $tests " == *" package "* ]]; then
    if ! in_box bash /rig/scripts/package.sh remove "/rig/release/$pkg"; then
        echo "::error::$image: removing $pkg left something behind (pkg-results.txt)"
        status=1
    fi
fi
# run.sh starts results.txt afresh: the package's lines go after its own.
cat "$rig/out/pkg-results.txt" >>"$rig/out/results.txt" 2>/dev/null
exit $status
