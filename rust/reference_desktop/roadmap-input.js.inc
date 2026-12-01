    // Build 23 roadmap acceptance: input events, not .click() or CrewRoadmap.open().
    report.roadmap = [];
    const ids = ['observer-consent','recording-replay','qualification-release','runtime-settings','vision','rollback'];
    assert.deepEqual(await js(`[...document.querySelectorAll('[data-roadmap-id]')].map(e=>e.dataset.roadmapId)`),ids);
    const key = async (key,code,vk,modifiers=0) => {for(const type of ['rawKeyDown','keyUp'])await send('Input.dispatchKeyEvent',{type,key,code,windowsVirtualKeyCode:vk,modifiers});await settle();};
    const snapshot = () => js(`JSON.stringify(Object.entries(localStorage).sort())`);
    for (const id of ids) {
      const sel=JSON.stringify(`[data-roadmap-id="${id}"]`), prior=await snapshot();
      await js(`document.querySelector(${sel}).scrollIntoView({block:'center',behavior:'instant'})`);await settle();
      const pt=await js(`(()=>{const e=document.querySelector(${sel}),r=e.getBoundingClientRect(),x=r.x+r.width/2,y=r.y+r.height/2;return {x,y,hit:e.contains(document.elementFromPoint(x,y))}})()`);assert(pt.hit,id);
      for(const type of ['mousePressed','mouseReleased'])await send('Input.dispatchMouseEvent',{type,x:pt.x,y:pt.y,button:'left',clickCount:1});await settle();
      const row=await js(`(()=>{const d=document.querySelector('#wb-roadmap-dialog'),e=document.querySelector(${sel});return {id:e.dataset.roadmapId,title:d.querySelector('h2').textContent,text:d.innerText,open:d.open,focused:document.activeElement===d.querySelector('h2'),expanded:e.getAttribute('aria-expanded'),controls:[...d.querySelectorAll('button,input,select,textarea')].map(e=>e.textContent.trim())}})()`);
      assert(row.open&&row.focused&&row.expanded==='true',id);assert(row.text.includes('Read-only roadmap reference'));assert.deepEqual(row.controls,['Close','Close']);
      await key('Tab','Tab',9,8);assert(await js(`document.activeElement===document.querySelector('.wb-roadmap-dialog-foot button')`));
      await key('Tab','Tab',9);assert(await js(`document.activeElement.id==='wb-roadmap-dialog-close'`));
      if(ids.indexOf(id)%2){
        const close=await js(`(()=>{const e=document.querySelector('#wb-roadmap-dialog-close');e.scrollIntoView({block:'nearest'});const r=e.getBoundingClientRect(),x=r.x+r.width/2,y=r.y+r.height/2;return {x,y,hit:e.contains(document.elementFromPoint(x,y))}})()`);
        assert(close.hit,id+' close hit');for(const type of ['mousePressed','mouseReleased'])await send('Input.dispatchMouseEvent',{type,x:close.x,y:close.y,button:'left',clickCount:1});
      }else await key('Escape','Escape',27);
      await until('dialog close and restore focus',()=>js(`!document.querySelector('#wb-roadmap-dialog').open && document.activeElement===document.querySelector(${sel}) && document.activeElement.getAttribute('aria-expanded')==='false'`));
      assert.equal(await snapshot(),prior,id+' modified localStorage');report.roadmap.push(row);
    }
