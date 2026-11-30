"""Exercise the staging CLI against the local canonical inputs without starting a shell."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


STAGE = Path(__file__).with_name('stage.py')


def inventory(root):
    return {path.relative_to(root).as_posix(): sha256(path.read_bytes()).hexdigest()
            for path in root.rglob('*') if path.is_file()}


def run(reference, exe, runtime, destination):
    return subprocess.run(
        [sys.executable, '-I', '-B', str(STAGE), '--reference', str(reference),
         '--exe', str(exe), '--runtime', str(runtime), '--destination', str(destination)],
        capture_output=True, text=True, check=False,
    )


def rejected(reference, exe, runtime, destination, message):
    result = run(reference, exe, runtime, destination)
    assert result.returncode == 2, result
    assert message in result.stderr and not result.stdout, result


def flip_byte(path):
    data = path.read_bytes()
    path.write_bytes(bytes([data[0] ^ 1]) + data[1:])


def verify(reference, runtime, scratch):
    before = inventory(reference), inventory(runtime.parent)
    with tempfile.TemporaryDirectory(prefix='build23-package-', dir=scratch) as temp:
        root = Path(temp)
        exe = root / 'SYNTHETIC-NOT-RUNNABLE.exe'
        exe.write_bytes(b'SYNTHETIC EXE - BUILD23-PACKAGE staging test only; not executable.\n')
        destination = root / 'staged'
        result = run(reference, exe, runtime, destination)
        assert result.returncode == 0 and not result.stderr, result
        print(f'EXE fixture: {exe.name} (not launched)')
        print(result.stdout, end='')

        reference_rows = json.loads((reference / 'INVENTORY.json').read_bytes())['files']
        expected = {'ui/' + Path(row['path']).name: row['sha256'] for row in reference_rows
                    if row['path'].startswith('apps/crew_workspace/')}
        assert len(expected) == 14
        for row in (runtime.parent / 'SHA256SUMS').read_text(encoding='ascii').splitlines():
            digest, name = row.split('  ', 1)
            if name == 'MODEL-PIN.json' or name.startswith('runtime/'):
                expected[name] = digest
        expected['crew-reference-desktop.exe'] = sha256(exe.read_bytes()).hexdigest()
        assert len(expected) == 24
        installed = inventory(destination)
        listing = (destination / 'SHA256SUMS').read_bytes()
        assert installed.pop('SHA256SUMS') == sha256(listing).hexdigest()
        assert installed == expected
        assert listing == ''.join(f'{expected[name]}  {name}\n' for name in sorted(expected)).encode('ascii')
        print('PASS: all 24 staged hashes match; exact payload, including 14 canonical UI files')

        second = root / 'staged-again'
        repeated = run(reference, exe, runtime, second)
        assert repeated.returncode == 0 and repeated.stdout == result.stdout, repeated
        assert (second / 'SHA256SUMS').read_bytes() == listing
        rejected(reference, exe, runtime, destination, 'destination already exists')
        assert inventory(destination) == inventory(second)
        empty = root / 'existing-empty'
        empty.mkdir()
        rejected(reference, exe, runtime, empty, 'destination already exists')
        assert not list(empty.iterdir())
        print('PASS: deterministic inventory; existing destinations left unchanged')

        bad_reference = root / 'reference-copy'
        shutil.copytree(reference, bad_reference)
        bad_qat = root / 'qat-copy'
        shutil.copytree(runtime.parent, bad_qat)
        never = root / 'must-not-exist'
        for reference_root, runtime_root, damaged, message in (
            (bad_reference, runtime, bad_reference / 'INVENTORY.json', 'SHA-256 mismatch'),
            (bad_reference, runtime, bad_reference / 'apps/crew_workspace/index.html', 'SHA-256 mismatch'),
            (bad_reference, runtime, bad_reference / 'apps/crew_workspace/index.html', 'byte size mismatch'),
            (reference, bad_qat / 'runtime', bad_qat / 'SHA256SUMS', 'SHA-256 mismatch'),
            (reference, bad_qat / 'runtime', bad_qat / 'runtime/crew_qat_adapter.dll', 'SHA-256 mismatch'),
            (reference, bad_qat / 'runtime', bad_qat / 'MODEL-PIN.json', 'SHA-256 mismatch'),
        ):
            original = damaged.read_bytes()
            if message == 'byte size mismatch':
                damaged.write_bytes(original[:-1])
            else:
                flip_byte(damaged)
            rejected(reference_root, exe, runtime_root, never, message)
            assert not never.exists()
            damaged.write_bytes(original)
        print('PASS: changed reference inventory/UI and QAT inventory/runtime/model pin refused before staging')

        for inside in (reference / 'must-not-exist', runtime.parent / 'must-not-exist'):
            rejected(reference, exe, runtime, inside, 'destination must be outside the input bundles')
            assert not inside.exists()
        assert before == (inventory(reference), inventory(runtime.parent))
        print('PASS: both original input bundles unchanged')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    for field in ('reference', 'runtime', 'scratch'):
        parser.add_argument('--' + field, type=Path, required=True)
    args = parser.parse_args()
    verify(args.reference, args.runtime, args.scratch)
