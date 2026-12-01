"""Single offline Windows source-baseline gate. Not a packaged UI or release verdict."""
import argparse, hashlib, json, os, subprocess, sys, time
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[1]

def run(out):
    out.mkdir(parents=True, exist_ok=False)
    sha=subprocess.check_output(['git','rev-parse','HEAD'],cwd=ROOT,text=True).strip()
    env={k:v for k,v in os.environ.items() if k not in ('PYTHONPATH','PYTHONHOME')}
    base=[sys.executable,'-B']; jobs=[('ui-bytes',base+['rust/reference_desktop/verify_source_ui.py']),('ui-negative-controls',base+['rust/reference_desktop/test_source_ui.py'])]
    for tag,manifest,flags in [('native','app',[]),('fixture','gemma_fixture_gate',[]),('shared','parallel_wave',['--workspace']),('reference','reference_desktop',['--features','qa'])]:
        jobs.append((tag,['cargo','test','--locked','--offline','--manifest-path',f'rust/{manifest}/Cargo.toml',*flags]))
    jobs.append(('win32-release',['cargo','build','--release','--locked','--offline','--manifest-path','rust/app/Cargo.toml']))
    rows=[]
    with TemporaryDirectory(prefix='crew-source-check-') as scratch:
        env['CARGO_TARGET_DIR']=scratch
        for tag,cmd in jobs:
            path=out/(tag+'.log');start=time.monotonic()
            with path.open('wb') as f: result=subprocess.run(cmd,cwd=ROOT,env=env,stdout=f,stderr=subprocess.STDOUT,timeout=900)
            rows.append(dict(check=tag,exit=result.returncode,seconds=round(time.monotonic()-start,2),log_sha256=hashlib.sha256(path.read_bytes()).hexdigest()))
            print(tag,result.returncode,flush=True)
            (out/'verdict.json').write_text(json.dumps(dict(source_sha=sha,expected=len(jobs),checks=rows,passed=len(rows)==len(jobs) and all(not r['exit'] for r in rows),scope='source only; no GUI, model or clean-host verdict'),indent=2),encoding='utf8')
            if result.returncode:return 1
    return 0

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('new_evidence_dir',type=Path);args=p.parse_args();sys.exit(run(args.new_evidence_dir.resolve()))
