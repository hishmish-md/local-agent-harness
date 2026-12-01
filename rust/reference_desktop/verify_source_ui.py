"""Verify pinned canonical Build 23 UI bytes; no runtime or model required."""
import hashlib
from pathlib import Path
import sys

PINS = {'bots.css': 'c979e6f9520bde91bf8476ab7006fbcc9c1fc0aad3a90759afb76205eae76363', 'bots.js': 'f5571438922645f9fc9d1f8346c762c5a4f34d2671b99e807473cb82790bbd00', 'index.html': '2b266f27632864101fc0a7d7cda5ec057b4e6706afe4120709436a54dfd9fa71', 'model.js': '950f0dcef74e2f8f001c7f959b77192471623825c59d412ee3e69db1e45c2da5', 'planner.css': 'cb5f18dd83d0a185c1cbd312354191acbe724a711214f71cc2282dae00626eb2', 'planner.js': 'c59fafee8ebe5642df535116e549a2c00ef755dcd541ec8c865cde9e8282c68a', 'roadmap.js': 'b31bc09afa0d32177968c95cab406191402a5c2aa7928fdc4557ff929490a49e', 'sample-stop-receipt.html': '321b36ce92a5c4bc7db9a247ef77b172d42fabd5aa5b2700b6ee2e72d0d88207', 'shell.css': 'f7e07a45d90e81d754ee931e86016ce61c341b01b7473d2d3ce0ab79174e5819', 'tint.js': '457b3890a90b352ba8b2cfc914fa0feb81f70b86632b7cb2faf3c72df4acad02', 'workbench.css': 'bdbdf2d2d945c4396562047c5c70a3dcbb2f15b50ef6c3a1f1a16b98fac1a444', 'workbench.js': 'accf8bbd4cadfb674afd79b96a1d11a5090cce4735de9e6d350a21975c74c091', 'workbench_data.js': '6fe9ab3605e2fa78351fe873371f3143398f3a9d3a81ad3a08db8c7830c03524', 'workspace.js': '3457ec20b313814521976cfb2bdb0e61c0f4ca94ff3632828953e1484526fb39'}


def verify(root):
    root = Path(root)
    bad = []
    for name, wanted in PINS.items():
        path = root/name
        if path.is_symlink() or not path.is_file():
            bad.append(name + ': missing or not a regular payload')
        elif hashlib.sha256(path.read_bytes()).hexdigest() != wanted:
            bad.append(name + ': digest mismatch')
    return bad


if __name__ == '__main__':
    root = Path(sys.argv[1]) if len(sys.argv)>1 else Path(__file__).resolve().parents[2]/'apps/crew_workspace'
    errors = verify(root)
    print('\n'.join(errors) if errors else f'{len(PINS)} canonical UI payloads verified')
    raise SystemExit(bool(errors))
