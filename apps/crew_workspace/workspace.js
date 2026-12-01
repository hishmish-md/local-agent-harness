'use strict';
const $=id=>document.getElementById(id), names=['Coder','Chief','Researcher','Auditor'];
const tasks=[['Workspace cleanup','Find stale fixtures and draft a cleanup summary.','Read workspace','Inspect fixtures','Draft summary','Check cleanup plan'],['Shift handoff','Prepare a handoff from the sample activity log.','Read brief','Group events','Draft handoff','Review handoff'],['Source review','Compare the sources in this offline sample.','Read index','Group sources','Compare notes','Review findings'],['Evidence check','Check the sample report against its evidence.','Read report','Trace events','Compare evidence','Review exceptions']];
document.querySelectorAll('#wb-nav button[data-view]').forEach(b=>{if(['isolation','portable','home','readiness'].includes(b.dataset.view)&&!b.querySelector('.wb-nav-tag')){const t=document.createElement('span');t.className='wb-nav-tag';t.textContent='(in progress)';b.append(t)}b.title=Array.from(b.querySelectorAll('span')).map(x=>x.textContent).join(' ');b.setAttribute('aria-label',b.title)});
$('history').querySelector('h3').textContent='Log';
const progressMotion=matchMedia('(prefers-reduced-motion: reduce)');
function paintStep(row,elapsed,done,from=0.88){if(!row)return;row.style.position='relative';row.style.overflow='hidden';const fill=document.createElement('span');fill.setAttribute('aria-hidden','true');Object.assign(fill.style,{position:'absolute',bottom:'0',left:'0',width:'100%',height:'3px',background:done?'var(--status-done)':'var(--accent)',transformOrigin:'left',transform:`scaleX(${done?1:0.12})`});row.append(fill);if(progressMotion.matches)return;const anim=fill.animate([{transform:`scaleX(${done?from:0.02})`},{transform:`scaleX(${done?1:0.88})`}],{duration:done?340:3600,easing:'cubic-bezier(.45,0,.25,1)',fill:'forwards'});anim.currentTime=Math.max(0,elapsed);}
// Imported reports are untrusted data. Never call CrewModel from this reader.
function readControllerReceipt(r){
 const keys=(obj,list)=>obj && typeof obj==='object' && !Array.isArray(obj) && Object.keys(obj).sort().join('|')===list.split(' ').sort().join('|') && list.split(' ').every(k=>Object.hasOwn(obj,k));
 const first=a=>Array.isArray(a)&&a.length===1&&a[0]==='first';
 const base='simulated status initial_queued dispatches completed';
 if(!r || r.simulated!==true || r.completed!==null)return null;
 if(keys(r,base+' code') && typeof r.code==='string' && r.status==='blocked' && r.initial_queued===0 && Array.isArray(r.dispatches)&&!r.dispatches.length)return 'Nothing was queued or dispatched.';
 if(keys(r,base) && r.initial_queued===2 && Array.isArray(r.dispatches)){
   if(r.status==='dispatched' && r.dispatches.length===2 && r.dispatches[0]==='first' && r.dispatches[1]==='second')return 'First and second steps were dispatched in order. Completion not reported.';
   if(first(r.dispatches) && ['stop_requested','stop_confirmed'].includes(r.status))return (r.status==='stop_requested'?'Stop requested; not confirmed.':'Stop confirmed.')+' Only the first step was dispatched. Completion not reported.';
   return null;
 }
 if(r.initial_queued!==2 || !first(r.dispatches) || r.current_in_flight!==null)return null;
 const observed=base+' contact last_reported_in_flight current_in_flight';
 if(keys(r,observed) && r.contact==='lost' && r.status==='stop_requested'){
   const n=r.last_reported_in_flight;
   if(n!==null && !(Number.isSafeInteger(n)&&n>=0))return null;
   return 'Contact lost. Stop requested; not confirmed. Only the first step was dispatched. Current activity unknown. Completion not reported. '+(n===null?'No in-flight count reported.':`Last reported in flight: ${n}.`);
 }
 if(keys(r,observed) && r.contact==='connected' && r.last_reported_in_flight===1 && ['stop_requested','stop_confirmed'].includes(r.status)){
   const stop=r.status==='stop_confirmed'?'Stop confirmed.':'Stop requested; not confirmed.';
   return `Contact restored. ${stop} Only the first step was dispatched. Current activity unknown. Completion not reported. Last reported in flight: 1.`;
 }
 if(!keys(r,observed+' observations') || r.contact!=='connected' || r.status!=='stop_confirmed' || r.last_reported_in_flight!==1 || !Array.isArray(r.observations)||r.observations.length!==2)return null;
 const statuses=['stop_requested','stop_confirmed'],events=['preloss_ack','fresh_ack'];
 if(!r.observations.every((f,i)=>keys(f,'event status dispatches current_in_flight completed')&&f.event===events[i]&&f.status===statuses[i]&&first(f.dispatches)&&f.current_in_flight===null&&f.completed===null))return null;
 return ['Stop requested; not confirmed.','Stop confirmed.'].map((s,i)=>`${i+1}. ${s} Only the first step was dispatched. Current activity unknown. Completion not reported.`).join('\n');
}
let receiptRead=0;
$('receipt-file').onchange=async e=>{
 const version=++receiptRead, file=e.target.files[0], output=$('controller-receipt');
 output.textContent=file?'Reading receipt…':'No receipt selected.';
 if(!file)return;
 let result=null;
 try{if(file.size<=32768)result=readControllerReceipt(JSON.parse(await file.text()));}catch{/* Do not display file contents or parser diagnostics. */}
 if(version===receiptRead)output.textContent=result??'Unsupported receipt. No result shown.';
};
const sessions=names.map(()=>CrewModel.create()), history=[];let selected=0,seq=0;
const lossButton=document.createElement('button');lossButton.type='button';lossButton.textContent='Simulate contact loss';$('log').after(lossButton);lossButton.onclick=()=>{const r=sessions[selected];if(!['running','pending'].includes(r.state))return;CrewModel.contactLost(r,r.id,performance.now());finish(selected);$('status').focus()};
const words={lost:'Contact lost',idle:'Ready',running:'Running',pending:'Stop requested',stopped:'Stop confirmed',complete:'Run complete'};
function row(parent,text,cls='line',tag='div'){let e=document.createElement(tag);e.className=cls;e.textContent=text;parent.append(e);return e;}
names.forEach((name,i)=>{const b=document.createElement('button');b.innerHTML=`<span class="avatar" aria-hidden="true">${botArt(name)}</span><span class="label">${name}</span><span class="state"></span>`;b.onclick=()=>{selected=i;$('log').open=false;render()};$('bots').append(b)});
function render(){const r=sessions[selected],name=names[selected],task=tasks[selected],s=r.state,pend=s==='pending',active=s==='running';
 [...$('bots').children].forEach((b,i)=>{const w=words[sessions[i].state];b.setAttribute('aria-label',`${names[i]} · ${w}`);b.setAttribute('aria-pressed',String(i===selected));b.classList.toggle('active',i===selected);b.querySelector('.state').textContent=({idle:'·',running:'▶',pending:'◌',complete:'✓',stopped:'■',lost:'?'})[sessions[i].state];b.title=b.getAttribute('aria-label')});
 $('crumb').textContent=name;$('title').textContent=task[0];$('prompt').textContent=task[1];$('runid').textContent=r.id?`Run ${String(r.id).padStart(3,'0')}  /  Simulation`:'New run  /  Simulation';$('status').textContent=`Demo mode · ${words[s]}.`;
 const c=$('companion');if(c.dataset.name!==name){c.innerHTML=botArt(name);c.dataset.name=name}c.dataset.state=s;c.setAttribute('aria-label',`Poke ${name}`);$('name').textContent=name;$('mode').textContent='Simulated companion · '+words[s];$('primary').disabled=pend;$('primary').dataset.state=s;$('primary').textContent=pend?'◌ Stop requested…':active?'Stop run':'Start demo run';
 $('known').textContent=r.done.length?`${r.done.length} ${r.done.length===1?'action finished':'actions finished'}. ${r.unresolved?'Earlier results were not undone.':'Results are listed in Activity.'}`:s==='idle'?'No run has started.':'No action has been reported complete.';
 if(s==='complete')$('known').textContent='All planned steps finished.';
 $('unknown').textContent=pend?'No new steps will start. Stop is not yet confirmed.':s==='stopped'?'No new steps will start. The step that already started has no confirmed result. Stop does not undo earlier actions.':active?'The current step has not reported a result.':s==='idle'?'No pending actions.':'No outstanding simulated steps.';
 lossButton.hidden=!active&&!pend;if(s==='lost'){ $('known').textContent=r.lastReportedCompleted===null?'No count reported.':`Last reported: ${r.lastReportedCompleted} completed.`;$('unknown').textContent='Current activity is unknown.'+(r.request?' Stop is not confirmed.':'');$('primary').disabled=true;$('primary').textContent='Contact lost';}
 if(s==='lost'&&r.lastReportedInFlight!==null){const completed=r.lastReportedCompleted===null?'No completed count reported.':$('known').textContent;$('known').textContent=`${completed} Last reported: ${r.lastReportedInFlight} in flight.`;}
 const a=$('activity');a.replaceChildren();if(!r.id)row(a,'No events yet. Start a demo run to see each step here.');else{row(a,'Demo run started');r.done.forEach((sec,i)=>row(a,`✓  ${task[i+2]}   ·   ${sec.toFixed(1)}s`,'action done'));if(r.unresolved)row(a,'⚑  Stop requested by tester');if(active||r.unresolved||s==='lost')row(a,`${active?'▶':'◌'}  ${task[r.done.length+2]}   ·   ${active?'In progress':pend?'In flight · outcome unknown':'Outcome not reported'}`,'action '+(active?'':'pending'));if(s==='stopped'||s==='complete'||s==='lost')row(a,words[s]);}
 let stamp=r.since;Array.from(a.querySelectorAll('.action.done')).forEach((item,i)=>{stamp+=r.done[i]*1000;paintStep(item,performance.now()-stamp,true,r.fillStarts?.[i]??0.02)});if(active)paintStep(a.querySelector('.action:last-child'),performance.now()-r.last,false);
 const log=$('log');log.querySelector('summary').textContent=`Worked for ${r.id?Math.floor(((r.end??performance.now())-r.since)/1000):0} sec · ${r.events.length} events`;let ol=log.querySelector('ol');ol.replaceChildren();r.events.forEach(e=>row(ol,`+${((e.t-r.since)/1000).toFixed(1)}s · ${e.text}`,'line','li'));const h=$('history').querySelector('ul');h.replaceChildren();if(!history.length)row(h,'No recent runs','','li');history.slice(-4).reverse().forEach(x=>row(h,x,'','li'));}
function finish(i){const r=sessions[i];history.push(`#${String(r.id).padStart(3,'0')} · ${names[i]} · ${words[r.state]}`);render()}
$('primary').onclick=()=>{const i=selected,r=sessions[i],t=performance.now();if(r.state==='running'){CrewModel.stop(r,t);const {id,request}=r;render();$('status').focus();setTimeout(()=>{CrewModel.ack(r,id,request,performance.now());if(r.state==='stopped'&&r.id===id){finish(i);if(selected===i&&document.activeElement===$('status'))$('primary').focus()}},4500);return}if(r.state==='pending')return;CrewModel.start(r,String(++seq),t);const id=r.id;render();/* Fixed demo event: the simulated worker explicitly reports zero before step one. */setTimeout(()=>CrewModel.reportCompleted(r,id,0),650);/* Separate synthetic telemetry, not inferred from the completed list. */setTimeout(()=>CrewModel.reportInFlight(r,id,1),1200);[1600,3600,6200,10000].forEach(delay=>setTimeout(()=>{if(r.state!=='running'||r.id!==id)return;const activeFill=selected===i?$('activity').querySelector('.action:not(.done) span'):null;r.fillStarts??=[];r.fillStarts[r.done.length]=activeFill?new DOMMatrixReadOnly(getComputedStyle(activeFill).transform==='none'?undefined:getComputedStyle(activeFill).transform).a:0.02;CrewModel.step(r,id,performance.now());if(r.state==='complete')finish(i);else render()},delay))};
$('collapse').onclick=()=>{const mini=document.body.classList.toggle('mini');$('collapse').setAttribute('aria-expanded',String(!mini));$('collapse').setAttribute('aria-label',`${mini?'Expand':'Collapse'} bot rail`)};$('companion').onclick=()=>{const c=$('companion');c.classList.remove('poke');void c.offsetWidth;c.classList.add('poke');setTimeout(()=>c.classList.remove('poke'),600)};render();
