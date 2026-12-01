"""Stage a text-only QAT test candidate from explicit local build inputs; no downloads."""
import argparse
from hashlib import file_digest
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parent
RUNTIME = {
    'llama.dll': '5cd75dd1590f694c8b436058d8e3657f9eb0268a2471efb19ae7cf55fd19e1d4',
    'ggml.dll': 'ed42629aaa4a49f7b40b829c99a7e5f66c3ef19de2f0f45362e8569dc8ce3b20',
    'ggml-base.dll': 'db504cedab747c4d6e5d626fc64300e1292f3429c2df84de75ae6733824ccc43',
    'ggml-cpu-x64.dll': '7315f72514eee6cadbc4ef1cd8110fb68ce9070685f3c996a9aeb4607541013d',
}
SOURCE_COMMIT = '41ac6318ba0dac214b10a3bcabe09567149d49ff'
RELEASE = 'b12823-mix-034de92'
MODEL = {
    'repository': 'unsloth/gemma-4-E4B-it-qat-GGUF',
    'snapshot': '8c5a9e4fd5482e2be20fe0bf013b4c262a8f4265',
    'file': 'gemma-4-E4B-it-qat-UD-Q2_K_XL.gguf',
    'bytes': 3219532192,
    'sha256': '79dde517866cfbb5c00230b530de17910fc7fc78f8827554d0e14281ce5faf03',
    'contains_weights': False,
    'verification_source': 'owner-host cache, byte hash; not an independent upstream signature',
}


def digest(path):
    with path.open('rb') as file:
        return file_digest(file, 'sha256').hexdigest()


def msvc_env(vcvars):
    out = subprocess.run([os.environ['COMSPEC'], '/d', '/c', 'call', str(vcvars), '>nul', '&&', 'set'],
                         capture_output=True, text=True, errors='replace', check=True, timeout=40)
    return dict(line.split('=', 1) for line in out.stdout.splitlines() if '=' in line and not line.startswith('='))


def stage(exe, sdk, vcvars, destination):
    if destination.exists():
        raise FileExistsError('destination already exists')
    if not exe.is_file() or not vcvars.is_file() or not destination.parent.is_dir():
        raise ValueError('missing executable, MSVC environment script or destination parent')
    sdk_info = json.loads((sdk / 'UNSLOTH_PREBUILT_INFO.json').read_bytes())
    if (sdk_info.get('source_commit'), sdk_info.get('binary_release_tag')) != (SOURCE_COMMIT, RELEASE):
        raise ValueError('unexpected local SDK revision')
    if digest(sdk / 'include/llama.h') != '8bd1431b349698958810c3c51182c612b874f356b7cd371eceb88b8503c1da30':
        raise ValueError('unexpected local SDK llama.h')
    runtime_src = sdk / 'build/bin/Release'
    for name, pin in RUNTIME.items():
        if digest(runtime_src / name) != pin:
            raise ValueError('runtime pin mismatch: ' + name)
    with tempfile.TemporaryDirectory(prefix='.crew-stage-', dir=destination.parent) as area:
        root = Path(area)
        payload = root / 'payload'
        runtime = payload / 'runtime'
        runtime.mkdir(parents=True)
        shutil.copyfile(exe, payload / 'crew-native.exe')
        for name in RUNTIME:
            shutil.copyfile(runtime_src / name, runtime / name)
        env = msvc_env(vcvars)
        compiler = shutil.which('cl.exe', path=next(v for k, v in env.items() if k.upper() == 'PATH'))
        if not compiler:
            raise ValueError('MSVC x64 compiler not found')
        subprocess.run([compiler, '/nologo', '/LD', '/std:c++17', '/EHsc', '/O2', '/MT', '/utf-8',
                        '/W4', '/WX', '/wd4191', '/wd4996', f'/I{sdk / "include"}',
                        f'/I{sdk / "ggml/include"}', str(ROOT / 'app/native/qat_adapter.cpp'),
                        f'/Fo{root / "adapter.obj"}', '/link', '/Brepro', '/INCREMENTAL:NO',
                        f'/IMPLIB:{root / "adapter.lib"}', f'/OUT:{runtime / "crew_qat_adapter.dll"}'],
                       env=env, cwd=root, check=True, timeout=120)
        shutil.copyfile(sdk / 'LICENSE', runtime / 'LICENSE-llama.cpp.txt')
        shutil.copyfile(sdk / 'THIRD_PARTY_LICENSES.txt', runtime / 'THIRD_PARTY_LICENSES.txt')
        (payload / 'MODEL-PIN.json').write_bytes((json.dumps(MODEL, indent=2) + '\n').encode('utf-8'))
        (runtime / 'RELEASE.txt').write_bytes((f'Unsloth llama.cpp {RELEASE}, {SOURCE_COMMIT}\n'
            'Text-only CPU backend; requires Windows x64 and Microsoft Visual C++ runtime including VCOMP140.\n'
            'No CUDA, browser, model server, Python or model weights are included.\n').encode('ascii'))
        (payload / 'START-HERE.txt').write_bytes((
            'Diagnostic candidate, not approved for cutover.\n'
            'Before launch, check runtime/RELEASE.txt: Windows x64 and the Microsoft Visual C++ x64 runtime\n'
            'including VCOMP140 are required. If the runtime is missing, stop here.\n'
            'Set CREW_GGUF_MODEL to the absolute path of the verified local file in MODEL-PIN.json.\n'
            'Launch crew-native.exe. Generate plan, verify the two displayed fixture rows, then choose whether to approve.\n'
            'All dispatch is simulated. The 16 GB legacy model is not supported.\n').encode('ascii'))
        items = sorted(p.relative_to(payload).as_posix() for p in payload.rglob('*') if p.is_file())
        listing = ''.join(f'{digest(payload / name)}  {name}\n' for name in items).encode('utf-8')
        (payload / 'SHA256SUMS').write_bytes(listing)
        payload.rename(destination)
    print(f'package inventory sha256={digest(destination / "SHA256SUMS")}')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for field in ('exe', 'sdk', 'vcvars', 'destination'):
        parser.add_argument('--' + field, type=Path, required=True)
    args = parser.parse_args()
    try:
        stage(*(getattr(args, field).resolve() for field in ('exe', 'sdk', 'vcvars', 'destination')))
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(2, f'Package staging failed: {error}\n')


if __name__ == '__main__':
    main()
