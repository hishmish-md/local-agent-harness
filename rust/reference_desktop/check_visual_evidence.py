"""Verify Build 23 capture coverage and report strict pixel parity separately."""
import argparse
import hashlib
import json
from pathlib import Path

from compare import change_mask, load_png

VIEWS = ('home', 'workspace', 'readiness', 'skills', 'skill-creator', 'models',
         'isolation', 'portable', 'settings')
WIDTHS = (320, 600, 601, 860, 861, 960, 961)
CASES = dict.fromkeys(VIEWS, 1440) | {
    f'{page}-{width}': width for width in WIDTHS for page in ('workspace', 'skills')
}
CONTROLS = ('control-before', 'control-rail-220', 'control-stripe-hidden', 'control-restored')


def captures(folder, names):
    m = json.loads((folder / 'measurements.json').read_bytes())
    if not m['ok'] or set(m['views']) != set(VIEWS) or set(map(int, m['responsive'])) != set(WIDTHS):
        raise ValueError('Incomplete views or responsive matrix')
    if set(m['pngs']) != set(names) or {p.name for p in folder.glob('*.png')} != {f'{x}.png' for x in names}:
        raise ValueError('PNG inventory does not match required cases')
    if m['network']['externalPageRequests'] or m['runtimeExceptions']:
        raise ValueError('Unexpected requests or page exceptions')
    images = {}
    for case, width in names.items():
        path = folder / f'{case}.png'
        row = m['pngs'][case]
        image = load_png(path)
        if (row['file'] != path.name or image.size != (width, row['height']) or row['width'] != width
                or image.height < 1000 or row['sha256'] != hashlib.sha256(path.read_bytes()).hexdigest()):
            raise ValueError(f'PNG size or digest mismatch: {case}')
        images[case] = image
    return m, images


def delta(a, b, box=None):
    if a.size != b.size:
        return {'sizeMismatch': [a.size, b.size], 'pixels': None, 'bounds': None}
    mask = change_mask(a, b)
    if box is not None:
        mask = mask.crop(box)
    return {'pixels': sum(mask.histogram()[1:]), 'bounds': mask.getbbox()}


def check(reference, candidate):
    ref, before = captures(reference, CASES)
    got, after = captures(candidate, CASES | dict.fromkeys(CONTROLS, 1440))
    geometry = {key: ref[key] == got[key] for key in ('views', 'geometry', 'responsive')}
    reports = {name: delta(before[name], after[name]) for name in CASES}
    baseline = after['control-before']
    # Transition boundary between the original and deliberately narrowed rail.
    rail_box = (220, 0, 276, 1000)
    # Compare the rendered stripe's real CSS rectangle, measured at capture time.
    stripe_box = got['controlStripeBounds']
    controls = {
        'rail': delta(baseline, after['control-rail-220'], rail_box),
        'stripe': delta(baseline, after['control-stripe-hidden'], stripe_box),
        'railRestored': delta(baseline, after['control-restored'], rail_box),
        'stripeRestored': delta(baseline, after['control-restored'], stripe_box),
        'fullFrameRestored': delta(baseline, after['control-restored']),
    }
    control_passed = (controls['rail']['pixels'] > 0 and controls['stripe']['pixels'] > 0
                      and controls['railRestored']['pixels'] == controls['stripeRestored']['pixels'] == 0)
    return {'measurementsEqual': geometry, 'strictPixelParity': all(row['pixels'] == 0 for row in reports.values()),
            'screenshots': reports, 'controlRegionsPassed': control_passed, 'controls': controls,
            'pageNetworkOnly': True}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('reference', type=Path)
    parser.add_argument('candidate', type=Path)
    args = parser.parse_args()
    try:
        result = check(args.reference, args.candidate)
    except (AssertionError, KeyError, TypeError, ValueError, OSError) as error:
        parser.exit(2, f'Visual evidence rejected: {error}\n')
    print(json.dumps(result, indent=2))
    raise SystemExit(0 if (all(result['measurementsEqual'].values()) and result['strictPixelParity']
                           and result['controlRegionsPassed']) else 1)
