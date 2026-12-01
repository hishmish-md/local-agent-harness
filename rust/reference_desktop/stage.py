"""Stage the Crew-23 reference UI and QAT-06 runtime with a local shell EXE."""
import argparse
from hashlib import file_digest, sha256
import json
from pathlib import Path
import shutil
import stat

REFERENCE_INVENTORY = '88902c262096cfe32005ad37ecb6860a204918889c7c49c34ede984bb7252f28'
QAT_INVENTORY = '438d7817f066a7690d931fee7d84462aae1cdcd2f6fd3408c9d50d337b3c531a'
UI_ROOT = 'apps/crew_workspace/'
UI_FILES = (
    'bots.css', 'bots.js', 'index.html', 'model.js', 'planner.css', 'planner.js',
    'roadmap.js', 'sample-stop-receipt.html', 'shell.css', 'tint.js',
    'workbench.css', 'workbench.js', 'workbench_data.js', 'workspace.js',
)
QAT_FILES = {
    'MODEL-PIN.json', 'runtime/LICENSE-llama.cpp.txt', 'runtime/RELEASE.txt',
    'runtime/THIRD_PARTY_LICENSES.txt', 'runtime/crew_qat_adapter.dll',
    'runtime/ggml-base.dll', 'runtime/ggml-cpu-x64.dll', 'runtime/ggml.dll',
    'runtime/llama.dll',
}
SHELL_NAME = 'crew-reference-desktop.exe'


def require_plain(path, kind):
    info = path.lstat()
    if (not kind(info.st_mode)
            or getattr(info, 'st_file_attributes', 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT):
        raise ValueError(f'expected an ordinary local file or directory: {path}')
    return info


def read_pinned(path, digest, size=None):
    info = require_plain(path, stat.S_ISREG)
    if size is not None and info.st_size != size:
        raise ValueError(f'byte size mismatch: {path}')
    data = path.read_bytes()
    if (size is not None and len(data) != size) or sha256(data).hexdigest() != digest:
        raise ValueError(f'SHA-256 mismatch: {path}')
    return data


def reference_payload(reference):
    rows = json.loads(read_pinned(reference / 'INVENTORY.json', REFERENCE_INVENTORY))['files']
    ui_rows = [row for row in rows if row['path'].startswith(UI_ROOT)]
    expected = [UI_ROOT + name for name in UI_FILES]
    if [row['path'] for row in ui_rows] != expected or any(
        row.keys() != {'path', 'sha256', 'size_bytes'} for row in ui_rows
    ):
        raise ValueError('unexpected Crew-23 UI manifest rows')
    require_plain(reference / 'apps', stat.S_ISDIR)
    require_plain(reference / UI_ROOT, stat.S_ISDIR)
    return {
        f'ui/{name}': read_pinned(reference / row['path'], row['sha256'], row['size_bytes'])
        for name, row in zip(UI_FILES, ui_rows, strict=True)
    }


def qat_payload(runtime):
    # Pin the released inventory itself, not an inventory supplied by an untrusted runtime.
    manifest = read_pinned(runtime.parent / 'SHA256SUMS', QAT_INVENTORY)
    rows = [line.split('  ', 1) for line in manifest.decode('ascii').splitlines()]
    selected = [(digest, name) for digest, name in rows
                if name == 'MODEL-PIN.json' or name.startswith('runtime/')]
    if {name for _, name in selected} != QAT_FILES or len(selected) != len(QAT_FILES):
        raise ValueError('unexpected QAT-06 runtime or model pin manifest rows')
    return {
        name: read_pinned(runtime / name.removeprefix('runtime/')
                          if name.startswith('runtime/') else runtime.parent / name, digest)
        for digest, name in selected
    }


def stage(reference, exe, runtime, destination):
    require_plain(reference, stat.S_ISDIR)
    require_plain(runtime, stat.S_ISDIR)
    if exe.suffix.lower() != '.exe' or not require_plain(exe, stat.S_ISREG).st_size:
        raise ValueError('expected a nonempty shell .exe input')
    reference, runtime = reference.resolve(strict=True), runtime.resolve(strict=True)
    destination = destination.absolute()
    if destination.name in ('', '..'):
        raise ValueError('destination must be a new directory path')
    destination = destination.parent.resolve(strict=True) / destination.name
    if runtime.name != 'runtime':
        raise ValueError('expected the QAT-06 runtime directory')
    protected = [reference, runtime.parent]
    if reference.parent.name.casefold() == 'crew-23-canonical':
        protected.append(reference.parent)
    if any(destination.is_relative_to(source) for source in protected):
        raise ValueError('destination must be outside the input bundles')
    try:
        destination.lstat()
    except FileNotFoundError:
        pass
    else:
        raise FileExistsError(f'destination already exists: {destination}')

    payload = reference_payload(reference) | qat_payload(runtime)
    destination.mkdir()  # Exclusive, including if another process created it during validation.
    try:
        (destination / 'ui').mkdir()
        (destination / 'runtime').mkdir()
        for name, data in payload.items():
            (destination / name).write_bytes(data)
        shutil.copyfile(exe, destination / SHELL_NAME)
        names = sorted([*payload, SHELL_NAME])
        rows = []
        for name in names:
            with (destination / name).open('rb') as staged:
                rows.append(f'{file_digest(staged, "sha256").hexdigest()}  {name}\n')
        listing = ''.join(rows).encode('ascii')
        (destination / 'SHA256SUMS').write_bytes(listing)
    except BaseException:
        shutil.rmtree(destination)
        raise
    return len(names), sha256(listing).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for field in ('reference', 'exe', 'runtime', 'destination'):
        parser.add_argument('--' + field, type=Path, required=True)
    args = parser.parse_args()
    try:
        count, digest = stage(args.reference, args.exe, args.runtime, args.destination)
    except (OSError, ValueError) as error:
        parser.exit(2, f'Package staging failed: {error}\n')
    print(f'Staged {count} files; SHA256SUMS sha256={digest}')


if __name__ == '__main__':
    main()
