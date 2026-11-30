"""Paired Planner interaction test. Run directly on Windows with pywin32 and websockets.
Uses the canonical file entry, the pinned QA shell, and private desktops (never switched).
Writes a new evidence directory; no existing profile, port, or page can be supplied.
"""
import base64
import argparse
import ctypes as ct
import hashlib
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time
from urllib.request import urlopen
import uuid

import win32event
import win32api
import win32process
from websockets.sync.client import connect

ENTRY = 'https://crew.local/index.html'
AGENT, RENAMED, TITLE = 'Wren QA', 'Wren Edited', 'Review QA checklist'


def sha(p):
    with p.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()


def save(p, data):
    p.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding='utf8')


def pins():
    inventory, manifest = CAN / 'INVENTORY.json', QA / 'SHA256SUMS'
    assert sha(inventory) == '88902c262096cfe32005ad37ecb6860a204918889c7c49c34ede984bb7252f28'
    assert sha(manifest) == '41ba398a52bb06c5b7d10d3635a419d5b83f3f9a4912506d88d095306c0ccb8c'
    assert sha(EXE) == '00f96e5be395bdfb5a247e2a77d74acb3deb4db99967b8c6322a4e7824b964f2'
    files = json.loads(inventory.read_text())['files']
    for item in files:
        assert sha(CAN / item['path']) == item['sha256'], item
    lines = manifest.read_text().splitlines()
    for line in lines:
        digest, path = line.split(maxsplit=1)
        assert sha(QA / path.lstrip('*')) == digest, path
    return dict(canonicalInventory=sha(inventory), canonicalFiles=len(files), exe=sha(EXE), manifest=sha(manifest), packageFiles=len(lines), test=sha(Path(__file__)))


class Driver:
    def __init__(self, ws, folder):
        self.ws, self.folder, self.n = ws, folder, 0
        self.states = {}

    def rpc(self, method, **params):
        self.n += 1
        msg = dict(id=self.n, method=method, params=params)
        self.log(msg)
        self.ws.send(json.dumps(msg))
        while True:
            r = json.loads(self.ws.recv(timeout=8))
            if r.get('id') == self.n:
                assert 'error' not in r, r
                return r['result']
            if r.get('method') == 'Runtime.exceptionThrown':
                self.log(r)
                raise AssertionError(r)

    def log(self, msg):
        with (self.folder/'events.jsonl').open('a', encoding='utf8') as f:
            print(json.dumps(msg, ensure_ascii=False), file=f)

    def val(self, expr):
        r = self.rpc('Runtime.evaluate', expression=expr, returnByValue=True)
        assert 'exceptionDetails' not in r, r
        return r['result'].get('value')

    def wait(self, expr):
        for _ in range(100):
            if self.val(expr):
                return
            time.sleep(.05)
        raise AssertionError('Timeout: '+expr)

    def key(self, key, code, vk, modifiers=0):
        for typ in ('rawKeyDown','keyUp'):
            self.rpc('Input.dispatchKeyEvent', type=typ,key=key,code=code,windowsVirtualKeyCode=vk,modifiers=modifiers)

    def hit(self, el):
        self.wait(f'Boolean({el})')
        self.val(f'({el}).scrollIntoView({{block:"nearest",behavior:"instant"}})')
        time.sleep(.12)
        p = self.val(f'(()=>{{const e={el},r=e.getBoundingClientRect(),x=r.x+r.width/2,y=r.y+r.height/2;return {{x,y,ok:e.contains(document.elementFromPoint(x,y))}}}})()')
        assert p.pop('ok'), (el,p)
        for typ in ('mousePressed','mouseReleased'):
            self.rpc('Input.dispatchMouseEvent',type=typ,button='left',clickCount=1,**p)

    def field(self, label, value):
        el = bylabel(label)
        self.hit(el)
        assert self.val(f'document.activeElement===({el})')
        self.key('a','KeyA',65,2)
        self.rpc('Input.insertText',text=value)
        assert self.val(f'({el}).value') == value

    def state(self, name):
        raw = self.val('''(()=>{const d=document.querySelector('.crew-planner');return {storage:JSON.parse(localStorage.getItem('crew.planner.v1')), dialog:d.open,heading:d.querySelector('h2').textContent,controls:[...d.querySelectorAll('input,select,button[aria-pressed]')].map(e=>[e.getAttribute('aria-label'),e.value,e.checked??null,e.getAttribute('aria-pressed')]),text:d.innerText,roster:document.querySelector('.crew-planner-nav').innerText}})()''')
        save(self.folder/(name+'.json'),raw)
        (self.folder/(name+'.png')).write_bytes(base64.b64decode(self.rpc('Page.captureScreenshot')['data']))
        data = raw['storage'] or {'tasks':[], 'agents':[]}
        self.states[name] = {**raw,'storage':{**data,'tasks':[{k:v for k,v in task.items() if k!='id'} for task in data['tasks']]}}
        return raw


def bylabel(s):
    return f'document.querySelector({json.dumps("[aria-label="+json.dumps(s)+"]")})'


def button(s):
    return f'[...document.querySelectorAll(".crew-planner button,.crew-planner-nav button")].find(e=>e.textContent.trim()==={json.dumps(s)})'


def intl(d, stage):
    row=d.val('''(()=>{const opts={weekday:'long',month:'long',day:'numeric'},
      instant=new Date('2026-01-15T23:30:00Z'),now=new Date();
      const formats=Object.fromEntries([undefined,'en-US','en-GB','fr-FR','sv-SE'].map(loc=>{
        const f=new Intl.DateTimeFormat(loc,opts), utc=new Intl.DateTimeFormat(loc,{...opts,timeZone:'UTC'});
        return [loc??'default',{resolved:f.resolvedOptions(),parts:f.formatToParts(instant),today:now.toLocaleDateString(loc,opts),local:instant.toLocaleDateString(loc,opts),utc:utc.format(instant),utcResolved:utc.resolvedOptions()}]}));
      return {url:location.href,nav:navigator.language,languages:navigator.languages,number:Intl.NumberFormat().resolvedOptions(),collator:Intl.Collator().resolvedOptions(),instant:instant.toISOString(),now:now.toISOString(),offset:instant.getTimezoneOffset(),day:instant.toLocaleDateString('sv-SE'),dayUTC:instant.toLocaleDateString('sv-SE',{timeZone:'UTC'}),formats}})()'''); save(d.folder/('intl-'+stage+'.json'),row);return row


def journey(d, url, locale):
    d.rpc('Runtime.enable'); d.rpc('Page.enable')
    intl(d,'before')
    if locale:
        save(d.folder/'locale-ack.json',d.rpc('Emulation.setLocaleOverride', locale=locale))
    intl(d,'configured')
    d.rpc('Emulation.setDeviceMetricsOverride',width=1440,height=1000,deviceScaleFactor=1,mobile=False)
    if url == FILE:
        d.rpc('Page.navigate',url=FILE)
    d.wait('document.readyState==="complete" && '+f'location.href==={json.dumps(url)} && !!({bylabel("Add agent")})')
    save(d.folder/'engine.json', d.rpc('Browser.getVersion'))
    intl(d,'loaded')
    assert d.state('initial')['storage'] is None
    d.hit(bylabel('Add agent')); d.field('Agent name', AGENT); d.field('Role','QA reviewer'); d.hit(bylabel('Icon 7')); d.hit(button('Create agent'))
    assert d.state('create')['storage']['agents']==[dict(name=AGENT,role='QA reviewer',icon=6)]
    d.hit(bylabel('Tasks')); observed=intl(d,'tasks'); assert d.val("document.querySelector('.crew-planner form').previousElementSibling.textContent")==observed['formats']['default']['today']; d.field('Task',TITLE)
    select=bylabel('Assign to'); assert d.val(f'({select}).value')=='Auditor'
    # Tab from the title into the native select, then choose the last option without opening a popup.
    d.key('Tab','Tab',9); assert d.val(f'document.activeElement===({select})'); d.key('End','End',35)
    assert d.val(f'({select}).value')==AGENT
    d.hit(button('Add task')); check=bylabel(TITLE); owner=bylabel('Assignee for '+TITLE)
    assert d.val(f'({owner}).value')==AGENT and not d.val(f'({check}).checked')
    d.hit(check); state=d.state('assigned'); task,=state['storage']['tasks']; assert task['title']==TITLE and task['owner']==AGENT and task['done'] is True
    d.hit(button('Close')); d.hit(button(AGENT)); d.field('Agent name',RENAMED); d.field('Role','QA editor'); d.hit(bylabel('Icon 3')); d.hit(button('Save agent'))
    d.hit(bylabel('Tasks')); assert d.val(f'({owner}).value')==RENAMED
    assert d.state('edited')['storage']['tasks']==[{**task,'owner':RENAMED}]
    epoch=d.val('performance.timeOrigin'); d.rpc('Page.reload',ignoreCache=True); d.wait(f'performance.timeOrigin!== {epoch} && document.readyState==="complete" && !!({button(RENAMED)})'); d.hit(button(RENAMED))
    intl(d,'reloaded')
    assert d.val(f'({bylabel("Role")}).value')=='QA editor' and d.val(f'({bylabel("Icon 3")}).getAttribute("aria-pressed")')=='true'; d.state('reloaded-profile'); d.hit(button('Close')); d.hit(bylabel('Tasks'))
    assert d.val(f'({owner}).value')==RENAMED and d.val(f'({check}).checked'); assert d.state('reloaded-task')['storage']['tasks']==[{**task,'owner':RENAMED}]
    # Checkbox then Tab focuses this existing task's assignee, without invoking its Delete button.
    d.hit(check); d.key('Tab','Tab',9); assert d.val(f'document.activeElement===({owner})'); d.key('Home','Home',36)
    assert d.val(f'({owner}).value')=='Unassigned' and not d.val(f'({check}).checked'); assert d.state('unassigned')['storage']['tasks']==[{**task,'owner':'Unassigned','done':False}]
    return d.states


def run(side,root,locale):
    out=root/side; out.mkdir(); url=FILE if side=='canonical' else ENTRY
    with tempfile.TemporaryDirectory(prefix='b23-planner-',dir=os.environ['TMPDIR'],ignore_cleanup_errors=False) as tmp:
        profile=Path(tmp)/'profile'
        with socket.socket() as s:
            s.bind(('127.0.0.1',0)); port=s.getsockname()[1]
        name='CrewPlannerQA'+uuid.uuid4().hex; u=ct.WinDLL('user32',use_last_error=True)
        u.CreateDesktopW.argtypes=[ct.c_wchar_p,ct.c_void_p,ct.c_void_p,ct.c_uint,ct.c_uint,ct.c_void_p];u.CreateDesktopW.restype=ct.c_void_p
        desk=u.CreateDesktopW(name,None,None,0,0x1ff,None); assert desk
        si=win32process.STARTUPINFO(); si.lpDesktop='winsta0\\'+name
        args=([str(Path(os.environ['PROGRAMFILES'])/'Google/Chrome/Application/chrome.exe'),'--headless=new','--no-first-run','--disable-background-networking','--disable-sync','--disable-extensions','--host-resolver-rules=MAP * ~NOTFOUND',f'--user-data-dir={profile}',f'--remote-debugging-port={port}','about:blank'] if side=='canonical' else [str(EXE),'--profile',str(profile),'--qa-port',str(port)])
        env={k:v for k,v in os.environ.items() if not k.upper().startswith(('WEBVIEW2_','CREW_'))}; env['CREW_GGUF_MODEL']=str(Path(tmp)/'absent.gguf')
        try:
            hp,ht,pid,_=win32process.CreateProcess(args[0],subprocess.list2cmdline(args),None,None,False,0,env,str(out),si)
            try:
                save(out/'run.json',dict(pid=pid,desktop=si.lpDesktop,profile=str(profile),args=args))
                target=None
                for _ in range(140):
                    assert win32event.WaitForSingleObject(hp,0)==258, 'owned process exited'
                    try:
                        with urlopen(f'http://127.0.0.1:{port}/json/list',timeout=.4) as r:
                            target=next((t for t in json.load(r) if t['type']=='page' and t['url']==('about:blank' if side=='canonical' else ENTRY)),None)
                    except OSError: pass
                    if target: break
                    time.sleep(.1)
                assert target, 'owned target missing'; save(out/'target.json',target)
                with connect(target['webSocketDebuggerUrl'],max_size=16*1024*1024,open_timeout=5) as ws:
                    return journey(Driver(ws,out),url,locale)
            finally:
                if win32event.WaitForSingleObject(hp,0)==258:
                    subprocess.run(['taskkill.exe','/F','/T','/PID',str(pid)],capture_output=True,check=True)
                assert win32event.WaitForSingleObject(hp,5000)==0
                win32api.CloseHandle(hp); win32api.CloseHandle(ht)
        finally:
            assert u.CloseDesktop(ct.c_void_p(desk))


if __name__=='__main__':
    cli=argparse.ArgumentParser(description=__doc__); cli.add_argument('--locale', choices=['en-US','en_US','fr_FR','en_GB','match-candidate'], help='CDP control or match canonical QA session to measured candidate date locale'); cli.add_argument('--canonical', type=Path, required=True); cli.add_argument('--package', type=Path, required=True); cli.add_argument('--evidence-parent', type=Path, required=True); opts=cli.parse_args(); locale=opts.locale
    CAN=opts.canonical.resolve(strict=True); QA=opts.package.resolve(strict=True); BUILDS=opts.evidence_parent.resolve(strict=True); EXE=QA/'crew-reference-desktop.exe'; FILE=(CAN/'apps/crew_workspace/index.html').as_uri()
    root=Path(tempfile.mkdtemp(dir=BUILDS,prefix='b23-planner-'));print(root,flush=True);save(root/'pins.json',pins()); results={}; failures={}
    for side in (('candidate','canonical') if locale=='match-candidate' else ('canonical','candidate')):
        try:
            requested=locale
            if locale=='match-candidate':
                requested=None if side=='candidate' else json.loads((root/'candidate/intl-tasks.json').read_text(encoding='utf8'))['formats']['default']['resolved']['locale'].replace('-','_')
            results[side]=run(side,root,requested)
            if requested:
                observed=json.loads((root/side/'intl-tasks.json').read_text(encoding='utf8'))['formats']['default']['resolved']['locale']
                assert observed==requested.replace('_','-'), f'CDP requested {requested}, effective Planner date locale {observed}'
        except Exception:
            import traceback
            failures[side]=traceback.format_exc();print(failures[side],flush=True)
    match=not failures and results['canonical']==results['candidate'];save(root/'verdict.json',dict(equal=match,locale=locale,failures=failures,states=results));raise SystemExit(0 if match else 1)
