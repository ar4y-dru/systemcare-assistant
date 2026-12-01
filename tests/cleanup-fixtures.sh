#!/bin/sh
set -eu

build_package() {
  name=$1
  depends=$2
  package="/tmp/$name"
  mkdir -p "$package/DEBIAN" "$package/usr/share/$name"
  printf 'fixture\n' >"$package/usr/share/$name/file"
  {
    printf 'Package: %s\nVersion: 1.0\nArchitecture: all\n' "$name"
    printf 'Installed-Size: 12\n'
    printf 'Maintainer: Test <test@example.invalid>\nDescription: Disposable cleanup test package\n'
    if [ -n "$depends" ]; then printf 'Depends: %s\n' "$depends"; fi
  } >"$package/DEBIAN/control"
  dpkg-deb --build "$package" "/tmp/$name.deb" >/dev/null
}

build_package systemcare-test-base ""
build_package systemcare-test-leaf systemcare-test-base
build_package systemcare-test-keep ""
dpkg -i /tmp/systemcare-test-*.deb >/dev/null
apt-mark auto systemcare-test-base systemcare-test-leaf >/dev/null
