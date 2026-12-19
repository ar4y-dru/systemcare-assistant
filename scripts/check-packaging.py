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
require("Requires: tk, hicolor-icon-theme, gtk4" in spec, "RPM does not require the GUI runtime")
require("%license /usr/share/licenses/systemcare/LICENSE" in spec, "RPM does not package LICENSE")

pkgbuild = text("packaging/PKGBUILD")
require("license=('MIT')" in pkgbuild, "Arch license is not MIT")
require("depends=('tk' 'hicolor-icon-theme' 'gtk4')" in pkgbuild, "Arch dependencies are incomplete")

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
require("COPY --from=wayland-binary /systemcare ./systemcare" in dockerfile, "DEB/RPM are not built from the Wayland binary")
require("COPY --chown=packager:packager --from=wayland-binary /systemcare ./systemcare" in dockerfile, "Arch package is not built from the Wayland binary")
require("COPY --from=binary /systemcare /usr/local/bin/systemcare" in dockerfile, "portable binary stage is missing")

workflow = text(".github/workflows/release.yml")
require("gh release create" in workflow, "release workflow does not create a GitHub Release")
require("gh release upload" in workflow, "release workflow does not attach assets to a GitHub Release")
require("tags: ['v*']" in workflow, "release workflow is not tag-triggered")

schema = text("schemas/diagnostic-report-v1.schema.json")
require("diagnostic-report-v1.schema.json" in schema, "diagnostic schema identifier is missing")
trends_schema = text("schemas/health-trends-v1.schema.json")
require("health-trends-v1.schema.json" in trends_schema, "health trends schema identifier is missing")

print(f"Release metadata: OK (version {version}, MIT, Wayland packages, publishing, schemas)")
