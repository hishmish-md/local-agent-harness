"""Verify the built EXE's activation manifest on Windows (requires pywin32)."""
from pathlib import Path
import sys
import xml.etree.ElementTree as ET

import win32api


def verify(exe):
    # LOAD_LIBRARY_AS_DATAFILE: inspect PE resources without executing the EXE.
    module = win32api.LoadLibraryEx(str(exe.resolve(strict=True)), 0, 2)
    try:
        xml = win32api.LoadResource(module, 24, 1, 0)  # RT_MANIFEST, process default
    finally:
        win32api.FreeLibrary(module)
    ns = {"a": "urn:schemas-microsoft-com:asm.v1"}
    dependencies = ET.fromstring(xml).findall(
        "a:dependency/a:dependentAssembly/a:assemblyIdentity", ns)
    expected = {"type": "win32", "name": "Microsoft.Windows.Common-Controls",
                "version": "6.0.0.0", "publicKeyToken": "6595b64144ccf1df",
                "language": "*", "processorArchitecture": "*"}
    if not any(all(dep.get(k) == v for k, v in expected.items()) for dep in dependencies):
        raise ValueError("missing Common Controls v6 assembly dependency")
    print(f"{exe.name}: RT_MANIFEST #1, Microsoft.Windows.Common-Controls 6.0.0.0")


if __name__ == "__main__":
    verify(Path(sys.argv[1]))
