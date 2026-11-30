"""Stage a disposable Build 23 roadmap capture driver outside the checkout."""
import json, shutil, sys
from pathlib import Path


def stage(dest):
    here = Path(__file__).resolve().parent
    if dest.resolve().is_relative_to(here.parents[1]):
        raise ValueError('Use a new directory outside the checkout')
    dest.mkdir(exist_ok=False)
    text = (here/'capture.mjs').read_text(encoding='utf-8')
    anchor = "    assert.equal(report.views.home.cards.length, 6);"
    guard = "realpath(fileURLToPath(new URL('../..', import.meta.url)))"
    assert text.count(guard) == text.count(anchor) == 1
    text = text.replace(guard, 'realpath('+json.dumps(str(here.parents[1]))+')')
    probe = (here/'roadmap-input.js.inc').read_text(encoding='utf-8')
    (dest/'capture.mjs').write_text(text.replace(anchor,probe+anchor),encoding='utf-8')
    shutil.copyfile(here/'test_desktop.py',dest/'test_desktop.py')

if __name__=='__main__':
    stage(Path(sys.argv[1]))
