#!/bin/sh
set -eu

version=$(sed -n 's/^version = "\([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\)"$/\1/p' /Cargo.toml)
test -n "$version"
mkdir -p /out deb/DEBIAN
cat >deb/DEBIAN/control <<EOF
Package: systemcare
Version: $version-1
Section: admin
Priority: optional
Architecture: amd64
Maintainer: SystemCareAssistant <320479354+ar4y-dru@users.noreply.github.com>
Depends: tk, hicolor-icon-theme, libgtk-4-1
Homepage: https://github.com/ar4y-dru/systemcare-assistant
Description: SystemCareAssistant Linux diagnostics
 Check system and hardware health and manage diagnostic reports.
EOF
sh install-files.sh deb
dpkg-deb --root-owner-group --build deb "/out/systemcare_${version}-1_amd64.deb"

rpmbuild -bb --target x86_64 \
    --define "app_version $version" --define "package_source $PWD" \
    --define '_rpmdir /out' --define '_rpmfilename %{NAME}-%{VERSION}-%{RELEASE}.%{ARCH}.rpm' \
    systemcare.spec
