#!/bin/sh
set -eu

version=$(sed -n 's/^version = "\([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\)"$/\1/p' /Cargo.toml)
test -n "$version"

deb_arch=$(dpkg --print-architecture)
case "$deb_arch" in
    amd64) rpm_arch=x86_64 ;;
    arm64) rpm_arch=aarch64 ;;
    *)
        echo "Unsupported Debian architecture: $deb_arch" >&2
        exit 1
        ;;
esac

rm -rf deb
mkdir -p /out deb/DEBIAN
cat >deb/DEBIAN/control <<EOF
Package: systemcare
Version: $version-1
Section: admin
Priority: optional
Architecture: $deb_arch
Maintainer: SystemCareAssistant <320479354+ar4y-dru@users.noreply.github.com>
Depends: tk, hicolor-icon-theme, libgtk-4-1
Homepage: https://github.com/ar4y-dru/systemcare-assistant
Description: SystemCareAssistant Linux diagnostics
 Check system and hardware health and manage diagnostic reports.
EOF
sh install-files.sh deb
dpkg-deb --root-owner-group --build deb "/out/systemcare_${version}-1_${deb_arch}.deb"

rpmbuild -bb --target "$rpm_arch" \
    --define "app_version $version" --define "package_source $PWD" \
    --define '_rpmdir /out' --define '_rpmfilename %{NAME}-%{VERSION}-%{RELEASE}.%{ARCH}.rpm' \
    systemcare.spec
