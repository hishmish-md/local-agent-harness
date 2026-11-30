"""Check a relocated preview against an independently retained executable hash and runtime pins."""
import argparse
import hashlib
from pathlib import Path
from stage_pinned_preview import PINS


def verify(root, executable_hash):
    expected = dict(PINS, **{'crew-native.exe': executable_hash})
    files = set()
    for entry in root.rglob('*'):
        if entry.is_symlink() or entry.is_junction():
            raise ValueError('linked package entry')
        if entry.is_file():
            files.add(entry.relative_to(root).as_posix())
    if files != set(expected) | {'SHA256SUMS'}:
        raise ValueError('unexpected or missing package file')
    for name, pinned in expected.items():
        with (root / name).open('rb') as stream:
            if hashlib.file_digest(stream, 'sha256').hexdigest() != pinned:
                raise ValueError('hash mismatch: ' + name)
    inventory = (root / 'SHA256SUMS').read_text(encoding='ascii').splitlines()
    if inventory != [f'{expected[n]}  {n}' for n in sorted(expected)]:
        raise ValueError('inventory mismatch')
    print(f'PASS: {len(expected)} payload hashes and exact inventory')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('package', type=Path)
    parser.add_argument('--exe-sha256', required=True)
    args = parser.parse_args()
    try:
        verify(args.package.resolve(strict=True), args.exe_sha256)
    except (ValueError, OSError) as exc:
        parser.exit(2, f'Preview verification refused: {exc}\n')
