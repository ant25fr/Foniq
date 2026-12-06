#!/usr/bin/env python3
"""Fetch Microsoft's ONNX Runtime for the stem worker, and check it.

Usage: fetch_onnxruntime.py PLATFORM DEST
PLATFORM is linux-x86_64, windows-x86_64 or macos (universal: Intel and Apple
silicon). DEST receives the runtime library, ONNXRUNTIME-LICENSE.txt and
ONNXRUNTIME-ThirdPartyNotices.txt (named apart from FONIQ's own LICENSE).

The library comes from Microsoft's own wheel on PyPI, pinned by SHA-256 below.
Unlike the build `ort` downloads by default, it does not need AVX2, so the
stem separation runs on older processors too (docs/SEPARATEUR_STEMS.md).
Only the standard library is used.
"""
import hashlib
import os
import pathlib
import sys
import urllib.request
import zipfile

VERSION = "1.21.0"
WHEELS = {
    "linux-x86_64": (
        "https://files.pythonhosted.org/packages/8b/08/eead6895ed83b56711ca6c0d31d82f109401b9937558b425509e497d6fb4/onnxruntime-1.21.0-cp312-cp312-manylinux_2_27_x86_64.manylinux_2_28_x86_64.whl",
        "9a04aafb802c1e5573ba4552f8babcb5021b041eb4cfa802c9b7644ca3510eca",
    ),
    "windows-x86_64": (
        "https://files.pythonhosted.org/packages/77/39/e83d56e3c215713b5263cb4d4f0c69e3964bba11634233d8ae04fc7e6bf3/onnxruntime-1.21.0-cp312-cp312-win_amd64.whl",
        "7f801318476cd7003d636a5b392f7a37c08b6c8d2f829773f3c3887029e03f32",
    ),
    "macos": (
        "https://files.pythonhosted.org/packages/ff/21/593c9bc56002a6d1ea7c2236f4a648e081ec37c8d51db2383a9e83a63325/onnxruntime-1.21.0-cp312-cp312-macosx_13_0_universal2.whl",
        "893d67c68ca9e7a58202fa8d96061ed86a5815b0925b5a97aef27b8ba246a20b",
    ),
}
# What the worker looks for (is_runtime_library in foniq-stem-worker).
LIBRARIES = ("libonnxruntime.so.", "onnxruntime.dll", "libonnxruntime.")
EXTRAS = {
    "onnxruntime/LICENSE": "ONNXRUNTIME-LICENSE.txt",
    "onnxruntime/ThirdPartyNotices.txt": "ONNXRUNTIME-ThirdPartyNotices.txt",
}


def wanted(name: str) -> bool:
    if not name.startswith("onnxruntime/capi/"):
        return False
    file = name.rsplit("/", 1)[1]
    if "providers" in file:
        return False
    return file.startswith(LIBRARIES) and (
        file.endswith(".dylib") or ".so." in file or file == "onnxruntime.dll"
    )


def main() -> int:
    if len(sys.argv) != 3 or sys.argv[1] not in WHEELS:
        print(__doc__, file=sys.stderr)
        return 2
    url, sha256 = WHEELS[sys.argv[1]]
    dest = pathlib.Path(sys.argv[2])
    dest.mkdir(parents=True, exist_ok=True)
    wheel = dest / "onnxruntime.whl"
    with urllib.request.urlopen(url, timeout=120) as response:
        data = response.read()
    if hashlib.sha256(data).hexdigest() != sha256:
        print(f"{url}: SHA-256 differs from the pinned one", file=sys.stderr)
        return 1
    wheel.write_bytes(data)
    taken = []
    with zipfile.ZipFile(wheel) as archive:
        for name in archive.namelist():
            if wanted(name) or name in EXTRAS:
                target = dest / EXTRAS.get(name, name.rsplit("/", 1)[1])
                target.write_bytes(archive.read(name))
                taken.append(target.name)
    wheel.unlink()
    libraries = [name for name in taken if name not in EXTRAS.values()]
    if len(libraries) != 1:
        print(f"expected one runtime library, got {libraries}", file=sys.stderr)
        return 1
    # In CI the tests of the worker find the library through this variable.
    env_file = os.environ.get("GITHUB_ENV")
    if env_file:
        with open(env_file, "a", encoding="utf-8") as env:
            env.write(f"ORT_DYLIB_PATH={(dest / libraries[0]).resolve()}\n")
    print(f"ONNX Runtime {VERSION}: {', '.join(sorted(taken))} -> {dest}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
