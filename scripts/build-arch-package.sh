#!/usr/bin/env bash
# Builds an Arch package of this folder, with the window and the search service, for /usr/bin.
# Arguments go to makepkg: -s installs what is missing for the build, -i installs the package.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
# in target/release, so that `cargo clean` removes it, and sync programs that skip that folder skip this too
work=$root/target/release/arch
mkdir -p "$work"
# makepkg writes the version into its PKGBUILD, so it gets a copy
cp "$root/dist/arch/PKGBUILD" "$root/dist/arch/grackle.install" "$work/"
rm -f "$work"/grackle-*.pkg.tar*

export GRACKLE_SOURCE=$root PKGDEST=$work
unset BUILDDIR
cd "$work"
makepkg --force "$@"

echo
echo "To install it:"
echo "  sudo pacman -U $(command ls "$work"/grackle-*.pkg.tar* | grep -v '\.sig$')"
