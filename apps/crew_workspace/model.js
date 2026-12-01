// Deterministic simulation only; no adapter, file access or host actions.
const CrewModel = (() => {
 const create=()=>({state:'idle',id:null,done:[],events:[],unresolved:false,request:null,lastReportedCompleted:null,lastReportedInFlight:null});
 const event=(r,t,text)=>r.events.push({t,text});
 // A delayed callback carries only the run ID; never recycle it on the same session.
 const startedIds = new WeakMap();
 function start(r,id,t){
  if(typeof id!=='string'||!id||!['idle','complete','stopped'].includes(r.state))return;
  let seen=startedIds.get(r);
  if(!seen){seen=new Set();startedIds.set(r,seen);}
  if(seen.has(id))return;
  seen.add(id);
  Object.assign(r,create(),{id,state:'running',since:t,last:t,end:null,stopAt:null,fillStarts:[]});event(r,t,'Demo run started');
 }
 function reportCompleted(r,id,count){if(r.id===id&&['running','pending'].includes(r.state)&&Number.isSafeInteger(count)&&count>=0)r.lastReportedCompleted=count;}
 function reportInFlight(r,id,count){if(r.id===id&&['running','pending'].includes(r.state)&&Number.isSafeInteger(count)&&count>=0)r.lastReportedInFlight=count;}
 function step(r,id,t){if(r.id!==id||r.state!=='running')return;r.done.push((t-r.last)/1000);reportCompleted(r,id,r.done.length);r.last=t;event(r,t,`Step ${r.done.length} completed`);if(r.done.length===4){r.state='complete';r.end=t;event(r,t,'Run complete');}}
 function stop(r,t){if(r.state!=='running')return;r.state='pending';r.request=`stop-${r.id}`;r.unresolved=true;r.stopAt=t;event(r,t,'Stop requested by tester');}
 function ack(r,id,request,t){if(r.state!=='pending'||r.id!==id||r.request!==request)return;r.state='stopped';r.end=t;event(r,t,'Matching simulated acknowledgment received');}
 function contactLost(r,id,t){if(r.id!==id||!['pending','running'].includes(r.state))return;r.state='lost';r.end=t;event(r,t,'Contact lost; current activity unknown');}
 return {create,start,step,reportCompleted,reportInFlight,stop,ack,contactLost};})();
if(typeof module!=='undefined')module.exports=CrewModel;
