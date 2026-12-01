"""Generate a disposable instrumented capture harness. Never mutate product assets."""
import argparse
from pathlib import Path

ANCHOR = "      const workspace = await styles(['#rail', '.workspace']);"
PROBE = r'''      if (width === 960) {
        report.svgProbe = await js(`(() => {
          const e = document.elementFromPoint(75,758);
          if (!(e instanceof SVGRectElement)) throw Error('Expected SVG rect at recorded coordinate');
          window.__svgProbe = e;
          return {outer:e.outerHTML, bounds:e.getBoundingClientRect().toJSON(), prior:e.getAttribute('style')};
        })()`);
        try {
          await js(`window.__svgProbe.style.setProperty('visibility','hidden','important')`);
          await shot('probe-960-hidden', width, false);
        } finally {
          await js(`(() => {const e=window.__svgProbe, s=${JSON.stringify(report.svgProbe.prior)};
            if(s===null)e.removeAttribute('style');else e.setAttribute('style',s);delete window.__svgProbe;})()`);
        }
        await shot('probe-960-restored', width, false);
      }
      for(const view of views.filter(v => v!=='workspace' && v!=='skills')) {
        await select(view); await shot(`extra-${view}-${width}`, width, true);
      }
      await select('workspace'); await settle();
'''

def create(dest):
    here = Path(__file__).resolve().parent
    src = (here/'capture.mjs').read_text(encoding='utf-8')
    guard = "realpath(fileURLToPath(new URL('../..', import.meta.url)))"
    assert src.count(ANCHOR) == src.count(guard) == 1
    import json
    dest.mkdir(exist_ok=False)
    (dest/'capture.mjs').write_text(src.replace(guard,'realpath('+json.dumps(str(here.parents[1]))+')').replace(ANCHOR,PROBE+ANCHOR),encoding='utf-8')
    (dest/'test_desktop.py').write_bytes((here/'test_desktop.py').read_bytes())

if __name__ == '__main__':
    p=argparse.ArgumentParser();p.add_argument('new_harness_directory',type=Path);create(p.parse_args().new_harness_directory)
