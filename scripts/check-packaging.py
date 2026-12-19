#!/usr/bin/env python3
"""Validate release/package metadata without building platform packages."""

from __future__ import annotations

import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def require(condition: bool, message: str) -> None:
    if not condition:
        raise SystemExit(f"release metadata: {message}")


def text(relative: str) -> str:
    path = ROOT / relative
    require(path.is_file(), f"missing {relative}")
    return path.read_text(encoding="utf-8")


cargo = tomllib.loads(text("Cargo.toml"))
package = cargo["package"]
version = package["version"]
require(
    re.fullmatch(r"\d+\.\d+\.\d+", version) is not None,
    f"Cargo.toml version is not stable SemVer: {version!r}",
)
require(package.get("license") == "MIT", "Cargo.toml license must be MIT")

license_text = text("LICENSE")
require("MIT License" in license_text, "LICENSE does not contain the MIT license title")
require(
    "Permission is hereby granted, free of charge" in license_text,
    "LICENSE does not contain the MIT permission grant",
)

spec = text("packaging/systemcare.spec")
require(re.search(r"^License:\s*MIT$", spec, re.MULTILINE) is not None, "RPM License is not MIT")
require("BuildArch: %{_target_cpu}" in spec, "RPM build architecture is hard-coded")
require("Requires: tk, hicolor-icon-theme, gtk4" in spec, "RPM does not require the GUI runtime")
require("%license /usr/share/licenses/systemcare/LICENSE" in spec, "RPM does not package LICENSE")

pkgbuild = text("packaging/PKGBUILD")
require("license=('MIT')" in pkgbuild, "Arch license is not MIT")
require("depends=('tk' 'hicolor-icon-theme' 'gtk4')" in pkgbuild, "Arch dependencies are incomplete")
require("arch=('x86_64' 'aarch64')" in pkgbuild, "Arch package does not declare both supported architectures")

deb_rpm = text("packaging/build-deb-rpm.sh")
require(
    "Depends: tk, hicolor-icon-theme, libgtk-4-1" in deb_rpm,
    "DEB dependencies do not include the Wayland/GTK runtime",
)

install_files = text("packaging/install-files.sh")
require(
    "install -Dm644 LICENSE" in install_files,
    "installed packages do not include LICENSE",
)

dockerfile = text("Dockerfile")
require("COPY --from=wayland-binary /systemcare ./systemcare" in dockerfile, "installers are not built from the Wayland binary")
require("sh build-deb-rpm.sh" in dockerfile, "DEB/RPM builder is not invoked")
require("sh build-arch-package.sh" in dockerfile, "Arch package builder is not invoked")
require("libarchive-tools" in dockerfile, "Arch package builder lacks bsdtar support")
arch_builder = text("packaging/build-arch-package.sh")
require(".MTREE" in arch_builder, "Arch package builder does not create .MTREE metadata")
require("COPY --from=binary /systemcare /usr/local/bin/systemcare" in dockerfile, "portable binary stage is missing")

zip_script = text("scripts/package-linux-zip.py")
require("0x00B7" in zip_script, "portable ZIP packer does not accept AArch64 ELF")

workflow = text(".github/workflows/release.yml")
require("gh release create" in workflow, "release workflow does not create a GitHub Release")
require("gh release upload" in workflow, "release workflow does not attach assets to a GitHub Release")
require("tags: ['v*']" in workflow, "release workflow is not tag-triggered")
require("ubuntu-24.04-arm" in workflow, "release workflow has no native AArch64 runner")
require("--platform ${{ matrix.platform }}" in workflow, "release workflow does not use the matrix platform")
require("systemcare-linux-${{ matrix.arch }}.zip" in workflow, "release archive names are not architecture-specific")
require("merge-multiple: true" in workflow, "release job does not combine architecture artifacts")
require("  build:\n    needs: build-architectures" in workflow, "workflow lacks an aggregate build check")

schema = text("schemas/diagnostic-report-v1.schema.json")
require("diagnostic-report-v1.schema.json" in schema, "diagnostic schema identifier is missing")
trends_schema = text("schemas/health-trends-v1.schema.json")
require("health-trends-v1.schema.json" in trends_schema, "health trends schema identifier is missing")

print(f"Release metadata: OK (version {version}, MIT, Wayland packages, x86_64/AArch64, publishing, schemas)")
