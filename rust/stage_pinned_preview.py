"""Package a native preview using reviewed runtime bytes, without a compiler SDK or download."""
import argparse
import hashlib
import os
from pathlib import Path
from tempfile import TemporaryDirectory

# Match every distributed non-EXE file, including adapter and legal notices.
PINS = {'MODEL-PIN.json': 'c327cc69712c45d6b70f7d40c44aa76b7db198cda185731120df806aa21a09f8', 'START-HERE.txt': '7c9405efd844c7033985d66ae26cbcc3789e153f7a955925be9bc988cf3af12b', 'runtime/LICENSE-llama.cpp.txt': '94f29bbed6a22c35b992c5c6ebf0e7c92f13b836b90f36f461c9cf2f0f1d010d', 'runtime/RELEASE.txt': '18f115fa4039a13fce82a22c928659b4c3ffd05073045451e90c1ba4b562d64e', 'runtime/THIRD_PARTY_LICENSES.txt': '7805c5bad818f6612c87c610e1b506d4191e21befd706716012f93ebb092c824', 'runtime/crew_qat_adapter.dll': '9da1f89ee481865244b91f16bd8b3b02cf1318be72e94bcf53b73c451c26f16c', 'runtime/ggml-base.dll': 'db504cedab747c4d6e5d626fc64300e1292f3429c2df84de75ae6733824ccc43', 'runtime/ggml-cpu-x64.dll': '7315f72514eee6cadbc4ef1cd8110fb68ce9070685f3c996a9aeb4607541013d', 'runtime/ggml.dll': 'ed42629aaa4a49f7b40b829c99a7e5f66c3ef19de2f0f45362e8569dc8ce3b20', 'runtime/llama.dll': '5cd75dd1590f694c8b436058d8e3657f9eb0268a2471efb19ae7cf55fd19e1d4'}

def stage(exe, source, dest):
    if dest.exists() or source == dest or dest.is_relative_to(source):
        raise ValueError('destination must be new and outside the approved package')
    if not dest.parent.is_dir():
        raise ValueError('destination parent missing')
    with TemporaryDirectory(dir=dest.parent) as scratch:
        tmp=Path(scratch)/'package'; tmp.mkdir(); inventory={}
        for name, expected in {**PINS, 'crew-native.exe': None}.items():
            path=exe if expected is None else source/name
            data=path.read_bytes(); actual=hashlib.sha256(data).hexdigest()
            if expected is not None and actual != expected:
                raise ValueError('unapproved payload: '+name)
            if expected is None and data[:2]!=b'MZ':
                raise ValueError('expected a Windows executable')
            target=tmp/name;target.parent.mkdir(exist_ok=True,parents=True);target.write_bytes(data);inventory[name]=actual
        (tmp/'SHA256SUMS').write_bytes(''.join(f'{inventory[n]}  {n}\n' for n in sorted(inventory)).encode('ascii'))
        tmp.rename(dest)
    print(f'Packaged {len(inventory)} files. Existing pinned runtime reused; not rebuilt or release-signed.')

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('exe','approved-package','destination'):p.add_argument('--'+name,type=Path,required=True)
    a=p.parse_args()
    try:stage(a.exe.resolve(strict=True),a.approved_package.resolve(strict=True),a.destination.resolve())
    except (OSError,ValueError) as error:p.exit(2,f'Staging refused: {error}\n')
