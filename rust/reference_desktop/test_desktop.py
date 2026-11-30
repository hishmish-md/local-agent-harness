"""Exercise a relocated, QA-enabled Crew reference desktop shell."""
import argparse
import json
import os
from pathlib import Path
import socket
import subprocess
import time
from urllib.error import URLError
from urllib.request import urlopen

ENTRY = 'https://crew.local/index.html'


def run(args):
    exe = args.exe.resolve()
    assert exe.is_file(), f'Missing runnable desktop shell: {exe}'
    output = args.out.resolve()
    output.mkdir()
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        port = sock.getsockname()[1]
    endpoint = f'http://127.0.0.1:{port}'
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith('WEBVIEW2_')}
    if args.model is not None:
        env['CREW_GGUF_MODEL'] = str(args.model.resolve())
    env['CREW_GEMMA_TRACE'] = str(output / 'trace.log')
    with (output / 'desktop.log').open('w+', encoding='utf-8') as log:
        process = subprocess.Popen([
            str(exe), '--profile', str(output / 'profile'), '--qa-port', str(port),
        ], cwd=output, env=env, stdout=log, stderr=log)
        try:
            deadline = time.monotonic() + 20
            while True:
                if process.poll() is not None:
                    log.seek(0)
                    raise AssertionError(f'Desktop exited {process.returncode}: {log.read()}')
                try:
                    with urlopen(endpoint + '/json/list', timeout=0.5) as response:
                        pages = json.load(response)
                    if any(p.get('url') == ENTRY for p in pages):
                        break
                except (OSError, URLError):
                    pass
                assert time.monotonic() < deadline, 'Desktop target did not appear'
                time.sleep(.1)
            script = Path(__file__).resolve().with_name('capture.mjs')
            if args.reference is not None:
                command = [
                    'node', str(script), '--cdp', endpoint, '--url', ENTRY,
                    '--out', str(output / 'candidate'), '--compare', str(args.reference.resolve()),
                ]
                if args.controls:
                    command += ['--controls', 'yes']
                subprocess.run(command, check=True, timeout=95)
            if args.journey:
                subprocess.run([
                    'node', str(script.with_name('journey.mjs')), endpoint, args.journey,
                    str(output / 'profile' / 'last-receipt.json'), str(output / 'trace.log'),
                ], check=True, timeout=185)
        finally:
            if process.poll() is None:
                # Give the runtime time to shut down via its native window, then bound cleanup.
                subprocess.run(['taskkill.exe', '/PID', str(process.pid), '/T'], capture_output=True)
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    subprocess.run(['taskkill.exe', '/F', '/PID', str(process.pid), '/T'], capture_output=True)
                    process.wait(timeout=5)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--exe', type=Path, required=True)
    parser.add_argument('--reference', type=Path)
    parser.add_argument('--controls', action='store_true')
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--model', type=Path)
    parser.add_argument('--journey', choices=('stop', 'advance', 'missing', 'blocked'))
    args = parser.parse_args()
    if args.reference is None and args.journey is None:
        parser.error('Provide --reference, --journey, or both')
    if args.controls and args.reference is None:
        parser.error('--controls requires --reference')
    run(args)
