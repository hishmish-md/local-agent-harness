"""Exercise real, pinned QAT generation in an isolated relocated Win32 app."""
import argparse
import ctypes
import json
import os
from pathlib import Path
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent / 'native_acceptance'))
sys.path.insert(0, str(Path(__file__).resolve().parent / 'app/src/receipt_view'))
from qa_readback import read_and_close  # pyright: ignore[reportMissingImports]
from win32_driver import CrewNativeApp
from win32_driver import user32

PLAN_ID = '9228b8a0a4de3277e36046df88878de83ad9aef6f60a710862f4b9bdc33a3aea'


def wait_preview(app):
    start = time.monotonic()
    while time.monotonic() - start < 300:
        exit_code = app.proc.poll()
        assert exit_code is None, f'GUI exited {exit_code} before preview'
        status = ' '.join(app.static_texts())
        if 'Plan ID:' in status:
            assert f'Plan ID: {PLAN_ID}' in status and 'Nothing dispatched until you approve.' in status, status
            assert 'first' in status and 'second' in status
            return time.monotonic() - start
        assert 'failed or suggestion refused' not in status, status
        time.sleep(0.12)
    raise AssertionError('timed out waiting for a fresh QAT preview')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('exe', type=Path)
    parser.add_argument('--model', type=Path, required=True)
    parser.add_argument('--trace', type=Path)
    parser.add_argument('--preview-only', action='store_true')
    outcome = parser.add_mutually_exclusive_group()
    outcome.add_argument('--advance', action='store_true', help='advance the simulation before Stop')
    outcome.add_argument('--contact', action='store_true', help='exercise simulated loss, stale and current ACK')
    outcome.add_argument('--blocked-receipt', action='store_true', help='exercise save failure without losing Stop protection')
    args = parser.parse_args()
    if not args.model.is_absolute() or not args.model.is_file():
        parser.error('--model must name an existing absolute local file')
    if args.trace and args.trace.exists():
        parser.error('--trace must not already exist')
    for key in ('PYTHONPATH', 'PYTHONHOME', 'CREW_MODEL_SUPPORT_DIR', 'CREW_GEMMA_CHECKPOINT', 'CREW_UNSLOTH_PYTHON_ROOT'):
        os.environ.pop(key, None)
    os.environ['CREW_GGUF_MODEL'] = str(args.model)
    app = CrewNativeApp(args.exe)
    trace = args.trace.resolve() if args.trace else app.session_dir / 'trace.log'
    os.environ['CREW_GEMMA_TRACE'] = str(trace)
    try:
        app.start()
        app.click_button(201)
        assert 'nothing dispatched' in ' '.join(app.static_texts()).lower()
        app.click_button(200)
        app.click_button(200)
        seconds = wait_preview(app)
        assert not list(app.session_dir.rglob('run-*.json'))
        events = trace.read_text(encoding='ascii')
        for code in ('model_hash_ok', 'native_runtime_ready', 'model_load_ok', 'model_generate_ok', 'native_validation_ok', 'ready_received'):
            assert any(line.split()[-1] == code for line in events.splitlines()), f'missing diagnostic {code}'
        assert events.count('generation_started') == 1 and 'duplicate_generation_refused' in events
        print(f'PASS fresh validated QAT preview in {seconds:.2f}s; no dispatch before consent', flush=True)
        if not args.preview_only:
            app.click_button(201)
            assert 'First simulated step dispatched' in ' '.join(app.static_texts())
            app.click_button(201)
            assert 'No validated preview to approve' in ' '.join(app.static_texts())
            if args.advance:
                app.click_button(204)
                assert 'Second simulated step dispatched' in ' '.join(app.static_texts())
            if args.contact:
                app.click_button(101)
                for control, expected in (
                    (931, 'No lost contact to restore'),
                    (933, 'No connected Stop request to acknowledge'),
                    (934, 'Last reported in flight: 0'),
                    (935, 'Last reported in flight: 1'),
                ):
                    app.click_button(control)
                    assert expected in ' '.join(app.static_texts()), expected
                assert not list(app.session_dir.rglob('run-*.json'))
            if args.blocked_receipt:
                block = app.session_dir / 'local_appdata' / 'CrewNative' / 'receipts'
                block.parent.mkdir(parents=True, exist_ok=True)
                block.write_bytes(b'existing non-directory sentinel')
                app.click_button(202)
                visible = ' '.join(app.static_texts())
                assert 'Stop requested; not confirmed' in visible and 'Could not save receipt' in visible, visible
                app.click_button(204)
                assert block.read_bytes() == b'existing non-directory sentinel'
                assert not list(app.session_dir.rglob('run-*.json'))
                observed = trace.read_text('ascii')
                assert 'receipt_save_failed' in observed and 'advance_no_dispatch' in observed
                assert 'second_simulated_dispatch' not in observed and 'receipt_saved' not in observed
                print('PASS Stop survives receipt save failure; existing sentinel preserved', flush=True)
                return
            app.click_button(202)
            if args.contact:
                saved = list(app.session_dir.rglob('run-*.json'))
                assert len(saved) == 1, saved
                stop_bytes = saved[0].read_bytes()
                for control, expected in (
                    (930, 'Contact lost. Stop requested; not confirmed'),
                    (933, 'No connected Stop request to acknowledge'),
                    (932, 'Pre-loss ACK ignored'),
                    (931, 'Contact restored; no restart'),
                    (932, 'Pre-loss ACK ignored'),
                    (933, 'Matching simulated ACK accepted'),
                    (930, 'Contact lost. Stop confirmed (simulated)'),
                ):
                    app.click_button(control)
                    actual = ' '.join(app.static_texts())
                    assert expected in actual, actual
                    assert 'Current activity unknown' in actual, actual
                    assert 'Could not save receipt' not in actual, actual
                assert saved[0].read_bytes() == stop_bytes, 'original Stop receipt changed'
            app.click_button(204)
            files = list(app.session_dir.rglob('run-*.json'))
            assert len(files) == (4 if args.contact else 1), files
            results = [(path, json.loads(path.read_bytes())) for path in files]
            if args.contact:
                assert all(result['dispatches'] == ['first'] and result['completed'] is None for _, result in results)
                assert any(r.get('contact') == 'lost' and r.get('last_reported_in_flight') == 1 for _, r in results)
                receipt_path, receipt = next((p, r) for p, r in results if r['status'] == 'stop_confirmed')
                assert [f['event'] for f in receipt['observations']] == ['preloss_ack', 'fresh_ack'], receipt
                assert receipt['current_in_flight'] is None
            else:
                receipt_path, receipt = results[0]
            assert receipt['dispatches'] == (['first', 'second'] if args.advance else ['first']), receipt
            assert receipt['completed'] is None and receipt['status'] == ('dispatched' if args.advance else 'stop_confirmed' if args.contact else 'stop_requested')
            app.click_button(203)
            rendered = read_and_close(app.proc.pid)
            expected = ('First and second steps were dispatched in order' if args.advance else
                        '2. Stop confirmed. Only the first step was dispatched.' if args.contact else
                        'Stop requested; not confirmed. Only the first step was dispatched.')
            assert expected in rendered and 'Unsupported receipt' not in rendered, rendered
            fresh = CrewNativeApp(args.exe)
            try:
                fresh.start()
                control = fresh.find_child_by_id(205)
                assert control is not None
                path = ctypes.create_unicode_buffer(str(receipt_path))
                user32.SendMessageW(control.hwnd, 0x000C, 0, ctypes.addressof(path))  # WM_SETTEXT
                fresh.click_button(203)
                assert expected in read_and_close(fresh.proc.pid)
                fresh.click_button(201)
                assert not list(fresh.session_dir.rglob('run-*.json'))
            finally:
                fresh.close()
            events = trace.read_text(encoding='ascii')
            assert events.count('first_simulated_dispatch') == 1
            assert events.count('second_simulated_dispatch') == int(args.advance)
            assert 'advance_no_dispatch' in events
            print('PASS consent, explicit simulation, saved receipt and fresh native readback', receipt)
    finally:
        if trace.is_file():
            print(trace.read_text(encoding='ascii'), flush=True)
        app.close()


if __name__ == '__main__':
    main()
