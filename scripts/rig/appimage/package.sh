#!/usr/bin/env bash
# Installs or removes featherplay's .deb or .rpm, as root inside a distribution's container
# (container.sh), the way a user would: with the system's package manager, its dependencies
# and what it recommends. Writes one PASS/FAIL line per step to $OUT/package-results.txt
# (container.sh adds them to results.txt), and the details to $OUT/package-*.txt.
#
#   install  before: every path outside /home, /tmp, /proc, /sys and the rig whose name holds
#            "featherplay" (there should be none); then apt-get or dnf installs the package
#            (online). Checks: the package is installed, each package it recommends too (a
#            misspelt name is skipped silently by both managers), the files are where they
#            belong, the package marker names the format (the updater reads it:
#            updates/install.rs, `package_at`), and the desktop database, where the system
#            has one, maps featherplay:// to its desktop entry (the triggers ran).
#   remove   dpkg --purge or rpm -e (offline), then the same search as before: nothing of
#            featherplay may be left but the user's own folders.
#
# Usage: package.sh install|remove <package file>
set -uo pipefail

action=${1:?usage: package.sh install|remove <package file>}
file=${2:?usage: package.sh install|remove <package file>}
out=${OUT:-/rig/out}
results=$out/package-results.txt
app_id=dev.candygoogy.featherplay
# shellcheck disable=SC1091
. /etc/os-release
failed=0

result() {
    echo "$1 package-$action: $2" | tee -a "$results"
    if [ "$1" = FAIL ]; then failed=1; fi
}

# Every path of featherplay's on the system, the user's own folders and the rig left out.
leftovers() {
    find / -xdev \( -path /proc -o -path /sys -o -path /home -o -path /tmp -o -path /rig \
        -o -path /var/tmp \) -prune -o -name '*featherplay*' -print 2>/dev/null | sort
}

case $ID in
ubuntu | debian) format=deb ;;
fedora) format=rpm ;;
*)
    result FAIL "no package for $ID"
    exit 1
    ;;
esac

if [ "$action" = install ]; then
    leftovers >"$out/package-before.txt"
    if [ -s "$out/package-before.txt" ]; then
        result FAIL "featherplay's files before the install: $(tr '\n' ' ' <"$out/package-before.txt")"
    fi
    if [ $format = deb ]; then
        export DEBIAN_FRONTEND=noninteractive
        # Recommends on, as apt's default is (a container's may not be).
        apt-get install -y -q -o Acquire::Retries=3 -o APT::Install-Recommends=true "$file" \
            >"$out/package-install.txt" 2>&1
        code=$?
        installed=$(dpkg-query -W -f '${Status} ${Version}' featherplay 2>/dev/null)
        recommends=$(dpkg-deb -f "$file" Recommends | tr ',' '\n' | sed 's/|.*//; s/(.*//; s/ //g')
        is_installed() { dpkg-query -W -f '${Status}' "$1" 2>/dev/null | grep -q 'install ok installed'; }
    else
        # Weak dependencies on, as dnf's default is (Fedora's container image turns them off).
        dnf -y install --setopt=install_weak_deps=True "$file" >"$out/package-install.txt" 2>&1
        code=$?
        installed=$(rpm -q featherplay 2>/dev/null)
        recommends=$(rpm -qp --recommends "$file" 2>/dev/null | sed 's/ .*//')
        is_installed() { rpm -q --whatprovides "$1" >/dev/null 2>&1; }
    fi
    if [ "$code" != 0 ] || [ -z "$installed" ]; then
        result FAIL "the $format didn't install (exit $code; package-install.txt)"
        exit 1
    fi
    missing=
    for r in $recommends; do
        is_installed "$r" || missing="$missing $r"
    done
    [ -z "$missing" ] || result FAIL "recommended but not installed:$missing"
    absent=
    for f in /usr/bin/featherplay /usr/share/applications/$app_id.desktop \
        /usr/share/metainfo/$app_id.metainfo.xml /usr/share/icons/hicolor/256x256/apps/$app_id.png \
        /usr/share/icons/hicolor/scalable/apps/$app_id.svg /usr/share/doc/featherplay/THIRD_PARTY.md; do
        [ -e "$f" ] || absent="$absent $f"
    done
    [ -z "$absent" ] || result FAIL "missing after the install:$absent"
    marker=$(cat /usr/share/featherplay/package 2>/dev/null)
    [ "$marker" = $format ] || result FAIL "the package marker says '$marker', not $format"
    handler=skipped
    if command -v update-desktop-database >/dev/null; then
        if grep -q "^x-scheme-handler/featherplay=$app_id.desktop" /usr/share/applications/mimeinfo.cache 2>/dev/null; then
            handler="featherplay:// registered"
        else
            result FAIL "the desktop database has no featherplay:// handler (the trigger didn't run)"
        fi
    fi
    [ $failed = 1 ] || result PASS "$(basename "$file"): $installed; recommends installed; files in place; marker $marker; $handler"
else
    if [ $format = deb ]; then
        dpkg --purge featherplay >"$out/package-remove.txt" 2>&1
    else
        rpm -e featherplay >"$out/package-remove.txt" 2>&1
    fi
    code=$?
    leftovers >"$out/package-after.txt"
    if [ "$code" != 0 ]; then
        result FAIL "removing it failed (exit $code; package-remove.txt)"
    elif [ -s "$out/package-after.txt" ]; then
        result FAIL "left behind: $(tr '\n' ' ' <"$out/package-after.txt")"
    elif grep -q featherplay /usr/share/applications/mimeinfo.cache 2>/dev/null; then
        result FAIL "the desktop database still names featherplay"
    else
        result PASS "removed; nothing of featherplay left outside the user's home"
    fi
fi
exit $failed
