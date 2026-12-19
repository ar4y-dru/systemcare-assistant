#!/usr/bin/env python3
"""Package a Linux release executable with Unix permissions."""

import argparse
import stat
import tempfile
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo


def package(binary: Path, output: Path, license_file: Path | None = None) -> None:
    if binary.resolve() == output.resolve():
        raise ValueError("the ELF input and ZIP output must be different files")
    data = binary.read_bytes()
    license_data = license_file.read_bytes() if license_file is not None else None
    machines = {0x003E: "x86-64", 0x00B7: "AArch64"}
    if len(data) < 64 or data[:7] != b"\x7fELF\x02\x01\x01":
        raise ValueError(f"expected a 64-bit little-endian ELF: {binary}")
    if int.from_bytes(data[18:20], "little") not in machines:
        raise ValueError(f"expected an x86-64 or AArch64 ELF: {binary}")

    entry = ZipInfo("systemcare", date_time=(1980, 1, 1, 0, 0, 0))
    entry.create_system = 3  # Unix
    entry.external_attr = (stat.S_IFREG | 0o755) << 16

    pending = None
    try:
        with tempfile.NamedTemporaryFile(dir=output.parent, suffix=".zip.tmp", delete=False) as stream:
            pending = Path(stream.name)
            with ZipFile(stream, "w") as archive:
                archive.writestr(entry, data, compress_type=ZIP_DEFLATED, compresslevel=9)
                if license_data is not None:
                    license_entry = ZipInfo("LICENSE", date_time=(1980, 1, 1, 0, 0, 0))
                    license_entry.create_system = 3
                    license_entry.external_attr = (stat.S_IFREG | 0o644) << 16
                    archive.writestr(
                        license_entry,
                        license_data,
                        compress_type=ZIP_DEFLATED,
                        compresslevel=9,
                    )
        pending.replace(output)
    finally:
        if pending is not None:
            pending.unlink(missing_ok=True)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, help="compiled Linux x86-64 or AArch64 ELF")
    parser.add_argument("output", type=Path, help="destination ZIP file")
    parser.add_argument("--license", dest="license_file", type=Path, help="optional LICENSE file")
    args = parser.parse_args()
    try:
        package(args.binary, args.output, args.license_file)
    except (OSError, ValueError) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


if __name__ == "__main__":
    main()
