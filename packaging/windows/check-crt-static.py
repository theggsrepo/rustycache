#!/usr/bin/env python3
"""Fail if a Windows PE binary imports the MSVC/UCRT runtime DLLs.

RustyCache is built with `-C target-feature=+crt-static` (see .cargo/config.toml)
so the executable and installer must run without the Visual C++ Redistributable
(VCRUNTIME140.dll / api-ms-win-crt-*.dll / ucrtbase.dll).

Usage: check-crt-static.py <file.exe> [more.exe ...]
"""

import struct
import sys

# Runtime DLL names that must never be imported.
BAD_SUBSTRINGS = (
    "vcruntime",
    "msvcp",
    "ucrtbase",
    "api-ms-win-crt",
    "concrt",
    "vccorlib",
)


def rva_to_offset(sections, rva):
    for vaddr, size, rawptr in sections:
        if vaddr <= rva < vaddr + size:
            return rawptr + (rva - vaddr)
    return None


def import_dlls(path):
    data = open(path, "rb").read()
    if data[:2] != b"MZ":
        raise ValueError(f"{path}: not a PE file")
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    if data[pe:pe + 4] != b"PE\0\0":
        raise ValueError(f"{path}: missing PE signature")
    coff = pe + 4
    num_sections = struct.unpack_from("<H", data, coff + 2)[0]
    opt_size = struct.unpack_from("<H", data, coff + 16)[0]
    opt = coff + 20
    magic = struct.unpack_from("<H", data, opt)[0]
    if magic == 0x20B:  # PE32+
        data_dirs = opt + 112
    elif magic == 0x10B:  # PE32
        data_dirs = opt + 96
    else:
        raise ValueError(f"{path}: unknown optional header magic {magic:#x}")
    # Data directory entry 1 is the import table (entry 0 is exports).
    import_rva, import_size = struct.unpack_from("<II", data, data_dirs + 8)
    sections = []
    sec = opt + opt_size
    for i in range(num_sections):
        off = sec + i * 40
        vsize, vaddr, rawsize, rawptr = struct.unpack_from("<IIII", data, off + 8)
        sections.append((vaddr, max(vsize, rawsize), rawptr))

    names = []
    if import_rva == 0 or import_size == 0:
        return names
    desc = rva_to_offset(sections, import_rva)
    while desc is not None and desc + 20 <= len(data):
        ilt, timestamp, forwarder, name_rva, iat = struct.unpack_from(
            "<IIIII", data, desc
        )
        if name_rva == 0 and ilt == 0 and iat == 0:
            break
        name_off = rva_to_offset(sections, name_rva)
        if name_off is not None:
            end = data.find(b"\0", name_off)
            if end != -1:
                names.append(data[name_off:end].decode("ascii", "replace"))
        desc += 20
    return names


def main(argv):
    if len(argv) < 2:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    failed = False
    for path in argv[1:]:
        imports = import_dlls(path)
        bad = [
            name
            for name in imports
            if any(b in name.lower() for b in BAD_SUBSTRINGS)
        ]
        if bad:
            failed = True
            print(f"{path}: FAIL — imports runtime DLLs: {', '.join(bad)}")
        else:
            print(f"{path}: OK — static CRT ({len(imports)} system DLL imports)")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
