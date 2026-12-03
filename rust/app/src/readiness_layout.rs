//! A scrollable readiness document above the existing category/detail inspector.
use super::*;
use windows_sys::Win32::{
    Graphics::Gdi::{CreateRectRgn, DeleteObject, SetWindowRgn},
    UI::{Controls::SetScrollInfo, WindowsAndMessaging::*},
};
thread_local! {static Y:std::cell::RefCell<[(i32,i32);50]>=const{std::cell::RefCell::new([(0,0);50])};}
pub(super) fn original(id: i32) -> Option<(i32, i32)> {
    (450..500)
        .contains(&id)
        .then(|| Y.with(|v| v.borrow()[(id - 450) as usize]))
}
pub(super) unsafe fn arrange(parent: HWND, l: &Layout, controls: &[ViewControl]) {
    let policy = DocumentWidth::new(l.client.w, crate::dpi::window_dpi(parent), l.left);
    let wide = policy.wide;
    let x = l.left + if wide { 28 } else { 18 };
    let w = (l.client.w - x - if wide { 28 } else { 33 }).max(100);
    let cols = DocumentWidth::cols(policy.content, 4);
    let cw = (w + 16) / cols - 16;
    let pitch = cw + 16;
    let top = l.top;
    let by = top + if wide { 101 } else { 95 };
    let bh = if w < 540 { 65 } else { 46 };
    let cy = by + bh + 20;
    let ch = if cols == 1 && cw >= 400 { 177 } else { 230 };
    let fixture = cy + (4 + cols - 1) / cols * (ch + 16) + 4;
    let start = fixture + 292;
    let chips = start + 54;
    let cap_y = chips + 52;
    let cat = crate::views::state::STATE.with(|s| {
        let st = s.borrow();
        if st.readiness_category == 1 {
            st.readiness_cap_filter
        } else {
            0
        }
    });
    let keys = [
        "all",
        "connected",
        "demo",
        "cli",
        "in_progress",
        "unavailable",
    ];
    let filtered: Vec<_> = crate::views::data::CAPABILITY_INVENTORY
        .iter()
        .enumerate()
        .filter(|(_, c)| cat == 0 || Some(&c.status) == keys.get(cat))
        .map(|(i, _)| i as i32)
        .collect();
    let gates = cap_y + (filtered.len() as i32 + cols - 1) / cols * 246;
    let inspect = gates + (6 + cols - 1) / cols * 220 + 12;
    let ly = inspect + 126;
    let stack = policy.content < 660;
    let dh = 225;
    let dy = if stack { ly + dh + 12 } else { ly };
    let end = dy + dh + 40;
    let scroll = HOME_SCROLL.get().clamp(0, (end - l.bottom).max(0));
    HOME_SCROLL.set(scroll);
    let bar = GetDlgItem(parent, 498);
    let si = SCROLLINFO {
        cbSize: std::mem::size_of::<SCROLLINFO>() as _,
        fMask: SIF_PAGE | SIF_RANGE | SIF_POS,
        nMin: 0,
        nMax: end - top - 1,
        nPage: (l.bottom - top).max(1) as _,
        nPos: scroll,
        ..Default::default()
    };
    SetScrollInfo(bar, SB_CTL, &si, 1);
    let mut document = Vec::new();
    for c in controls {
        let (xx, yy, ww, hh) = match c.id {
            458 => (x, top + 21, w, 32),
            459 => (x, top + 57, w, 36),
            450 => (x, by, w, bh),
            460..=463 => {
                let i = c.id - 460;
                (x + i % cols * pitch, cy + i / cols * (ch + 16), cw, ch)
            }
            464 => (x, fixture, w, 272),
            456 => (x, start, 150, 34),
            465..=470 => {
                let i = c.id - 465;
                let step = (w / 6).min(91);
                (x + i * step, chips, step - 4, 32)
            }
            471..=486 => {
                let i = c.id - 471;
                let Some(n) = filtered.iter().position(|k| *k == i) else {
                    ShowWindow(c.hwnd, SW_HIDE);
                    continue;
                };
                ShowWindow(c.hwnd, SW_SHOWNA);
                let n = n as i32;
                (x + n % cols * pitch, cap_y + n / cols * 246, cw, 230)
            }
            487..=492 => {
                let i = c.id - 487;
                (x + i % cols * pitch, gates + i / cols * 220, cw, 204)
            }
            457 => (x, inspect, w, 44),
            451 | 452 | 455 => {
                let k = match c.id {
                    451 => 0,
                    452 => 1,
                    _ => 2,
                };
                let step = (w / 3).min(200);
                (x + k * step, inspect + 62, step - 6, 32)
            }
            453 => (x, ly, if stack { w } else { w / 2 - 5 }, dh),
            454 => (
                if stack { x } else { x + w / 2 + 5 },
                dy,
                if stack { w } else { w - w / 2 - 5 },
                dh,
            ),
            950 => (x, end - 30, w, 22),
            498 => {
                place(
                    parent,
                    bar,
                    Rect::new(l.client.w - 16, top, 16, l.bottom - top),
                    Sizing::Fixed,
                );
                continue;
            }
            _ => continue,
        };
        // Stock controls may use CS_PARENTDC. Force a child-local clip so the
        // window region also constrains paint during a full parent invalidation.
        let style = GetWindowLongW(c.hwnd, GWL_STYLE) as u32;
        if style & WS_CLIPSIBLINGS == 0 {
            SetWindowLongW(c.hwnd, GWL_STYLE, (style | WS_CLIPSIBLINGS) as i32);
        }
        document.push((*c, Rect::new(xx, yy, ww, hh)));
    }
    let host=GetDlgItem(parent,497);
    SetWindowPos(host,null_mut(),l.left,top,l.client.w-16-l.left,l.bottom-top,SWP_NOACTIVATE|SWP_NOZORDER);
    let group=GetDlgItem(host,496);let group=if group.is_null(){GetDlgItem(parent,496)}else{group};
    if GetParent(group)!=host{SetParent(group,host);}
    let row=Rect::new(x,chips,6*(w/6).min(91)-4,32);
    for (c,r) in &document {let chip=(465..=470).contains(&c.id);let dest=if chip{group}else{host};if GetParent(c.hwnd)!=dest{SetParent(c.hwnd,dest);}if chip{place(group,c.hwnd,Rect::new(r.x-row.x,0,r.w,r.h),c.sizing);}}
    for (c,_) in &document {if passive(c.id){let style=GetWindowLongW(c.hwnd,GWL_STYLE);if c.id!=456 && style&31==13{SetWindowLongW(c.hwnd,GWL_STYLE,(style & !31)|0x80 /* SS_NOPREFIX */);}windows_sys::Win32::UI::Shell::SetWindowSubclass(c.hwnd,Some(text_surface),1,0);}}
    let sheet=Sheet::build(host,&document,l.left,top,l.client.w-16-l.left,end-top,None);
    let first=Sheet::build(host,&document,l.left,top,l.client.w-16-l.left,l.bottom-top,Some(l.bottom));
    let doc = Document {sheet,first,host,group,row,
        bar,
        viewport: RECT {
            left: l.left,
            top,
            right: l.client.w,
            bottom: l.bottom,
        },
        max: (end - l.bottom).max(0),
        rows: document,
    };
    doc.position(parent, scroll, None);
    DOCUMENT.with(|v| *v.borrow_mut() = Some(doc));
    windows_sys::Win32::Graphics::Gdi::RedrawWindow(host,null_mut(),null_mut(),RDW_INVALIDATE|RDW_ALLCHILDREN|RDW_UPDATENOW);
}

// Replaced on every full layout (including resize, DPI, and filter changes).
use windows_sys::Win32::Graphics::Gdi::*;
unsafe extern "system" fn text_surface(h:HWND,msg:u32,w:usize,l:isize,_id:usize,_data:usize)->isize {
    match msg { WM_ERASEBKGND=>1, WM_PAINT=>{let mut ps=PAINTSTRUCT::default();BeginPaint(h,&mut ps);EndPaint(h,&ps);0}, _=>windows_sys::Win32::UI::Shell::DefSubclassProc(h,msg,w,l) }
}
fn passive(id:i32)->bool {matches!(id,450|456..=464|471..=492|950)}
// Windows rasterizes antialiased text differently on bitmap DCs. Use an
// owned, zero-alpha, nonactivating tile while constructing the sheet. Native
// text/brushes generate every pixel; scrolling still uses one viewport blit.
struct RasterTile { hwnd: HWND, dc: HDC }
impl RasterTile {
    unsafe fn new(host: HWND, width:i32, height:i32)->Option<Self>{
        let _=host;
        let hwnd=CreateWindowExW(WS_EX_LAYERED|WS_EX_NOACTIVATE|WS_EX_TOOLWINDOW|WS_EX_TRANSPARENT,crate::w("STATIC").as_ptr(),std::ptr::null(),WS_POPUP,-24000,-24000,width,height,null_mut(),null_mut(),null_mut(),std::ptr::null());
        if hwnd.is_null(){return None;}
        if SetLayeredWindowAttributes(hwnd,0,0,LWA_ALPHA)==0{DestroyWindow(hwnd);return None;}
        SetWindowPos(hwnd,HWND_BOTTOM,-24000,-24000,width,height,SWP_NOACTIVATE|SWP_SHOWWINDOW);let dc=GetDC(hwnd);if dc.is_null(){DestroyWindow(hwnd);None}else{Some(Self{hwnd,dc})}
    }
}
impl Drop for RasterTile {fn drop(&mut self){unsafe{ReleaseDC(self.hwnd,self.dc);DestroyWindow(self.hwnd);}}}
struct Sheet { mem:HDC, bmp:HBITMAP, old:HGDIOBJ }
impl Drop for Sheet {fn drop(&mut self){unsafe{SelectObject(self.mem,self.old);DeleteObject(self.bmp);DeleteDC(self.mem);}}}
impl Sheet {unsafe fn build(host:HWND,rows:&[(ViewControl,Rect)],x:i32,y:i32,width:i32,height:i32,limit:Option<i32>)->Self {
    let dc=GetDC(host);let mem=CreateCompatibleDC(dc);let bmp=CreateCompatibleBitmap(dc,width,height);ReleaseDC(host,dc);let old=SelectObject(mem,bmp);
    let hc=crate::chrome::high_contrast();SetDCBrushColor(mem,if hc {GetSysColor(COLOR_WINDOW)}else{crate::chrome::CANVAS});
    FillRect(mem,&RECT{left:0,top:0,right:width,bottom:height},GetStockObject(DC_BRUSH));
    thread_local! {static RASTER:RefCell<Option<(RasterTile,i32,i32)>>=const{RefCell::new(None)};}
    RASTER.with(|cache|{let mut cache=cache.borrow_mut();
    if !cache.as_ref().is_some_and(|(_,w,h)|*w>=width && *h>=height){*cache=RasterTile::new(host,width,height).map(|t|(t,width,height));}
    let tile=cache.as_ref().map(|v|&v.0);
    if let Some(t)=&tile{SetDCBrushColor(t.dc,if hc{GetSysColor(COLOR_WINDOW)}else{crate::chrome::CANVAS});FillRect(t.dc,&RECT{left:0,top:0,right:width,bottom:height},GetStockObject(DC_BRUSH));}
    // Paint the ordinary labels on their established DC after the atlas transfer.
    for pass in 0..2 {
    for &(c,r) in rows {if !passive(c.id){continue;}let rect=RECT{left:0,top:0,right:r.w,bottom:limit.map_or(r.h,|bottom|(bottom-r.y).clamp(0,r.h))};if rect.bottom==0{continue;}
    let bitmap=mem;
    // Stock labels already match the native label renderer. Only owner-drawn
    // cards and the disabled action need window-DC glyph rasterization.
    let window_dc=matches!(c.id,450|456|460..=464|471..=492) && tile.is_some();
    if (pass==0)!=window_dc {continue;}
    let mem=if window_dc{tile.as_ref().unwrap().dc}else{bitmap};let save=SaveDC(mem);
    SetViewportOrgEx(mem,r.x-x,r.y-y,null_mut());
    IntersectClipRect(mem,0,0,r.w,rect.bottom);
    if c.id==456 { // Permanently disabled CLI-only action: retain BUTTON semantics, paint with the sheet.
        use windows_sys::Win32::UI::Controls::*;let draw=DRAWITEMSTRUCT{CtlID:456,CtlType:ODT_BUTTON,itemState:ODS_DISABLED,hDC:mem,hwndItem:c.hwnd,rcItem:rect,..Default::default()};let accent=crate::views::state::STATE.with(|s|crate::views::settings::active_accent(&s.borrow().prefs));crate::chrome::draw_button(&draw as *const _ as isize,2,crate::RAIL_COLLAPSED.get(),accent);
    }else if matches!(c.id,450|460..=464|471..=492){use windows_sys::Win32::UI::Controls::*;let draw=DRAWITEMSTRUCT{CtlID:c.id as _,CtlType:ODT_STATIC,hDC:mem,hwndItem:c.hwnd,rcItem:rect,..Default::default()};crate::views::isolation_cards::draw(&draw as *const _ as isize);} else {let font=SendMessageW(c.hwnd,WM_GETFONT,0,0);SelectObject(mem,font as _);SetBkMode(mem,TRANSPARENT as _);SetTextColor(mem,if hc{GetSysColor(COLOR_WINDOWTEXT)}else{0x00f6f0ee});let text=crate::w(&crate::views::get_text(host,c.id as _));let mut rt=rect;DrawTextW(mem,text.as_ptr(),-1,&mut rt,DT_WORDBREAK);}
    RestoreDC(mem,save);}
    if pass==0 {if let Some(t)=&tile {BitBlt(mem,0,0,width,height,t.dc,0,0,SRCCOPY);}}
    }
    });
    Self{mem,bmp,old}
}}
pub(crate) unsafe fn paint_readiness(host:HWND,dc:HDC){DOCUMENT.with(|d|{if let Some(doc)=d.borrow().as_ref().filter(|d|d.host==host){let mut r=RECT::default();GetClientRect(host,&mut r);let save=SaveDC(dc);
for &(c,_) in &doc.rows {if !passive(c.id) && !(465..=470).contains(&c.id) && IsWindowVisible(c.hwnd)!=0 {if let Some(ch)=child_rect(host,c.hwnd){ExcludeClipRect(dc,ch.x,ch.y,ch.right(),ch.bottom());}}}
if let Some(ch)=child_rect(host,doc.group){ExcludeClipRect(dc,ch.x,ch.y,ch.right(),ch.bottom());}
BitBlt(dc,0,0,r.right,r.bottom,if HOME_SCROLL.get()==0{doc.first.mem}else{doc.sheet.mem},0,HOME_SCROLL.get(),SRCCOPY);RestoreDC(dc,save);}});}
struct Document {
    group:HWND,
    row:Rect,
    sheet:Sheet,
    first:Sheet,
    host: HWND,
    bar: HWND,
    viewport: RECT,
    max: i32,
    rows: Vec<(ViewControl, Rect)>,
}
thread_local! { static DOCUMENT: RefCell<Option<Document>> = const { RefCell::new(None) }; }
impl Document {
    fn clipped(&self, r: Rect, offset: i32) -> (Rect, i32, i32) {
        let y = r.y - offset;
        let cut = (self.viewport.top - y).clamp(0, r.h);
        let bot = (self.viewport.bottom - y).clamp(0, r.h);
        if bot == 0 || cut == r.h {
            return (Rect::new(r.x, -r.h - 4, r.w, r.h), 0, 0);
        }
        (Rect::new(r.x, y, r.w, r.h), cut, bot)
    }
    unsafe fn position(&self, _parent: HWND, offset: i32, previous: Option<i32>) {
        let row=self.row;place_flags(self.host,self.group,Rect::new(row.x-self.viewport.left,row.y-self.viewport.top-offset,row.w,row.h),Sizing::Fixed,if previous.is_some(){SWP_NOREDRAW|SWP_NOCOPYBITS}else{0});
        for &(c, r) in &self.rows {
            if passive(c.id) {
                let local_y=r.y-self.viewport.top-offset; let height=self.viewport.bottom-self.viewport.top;
                let top=local_y.max(0);let bottom=(local_y+r.h).min(height);let visible=bottom>top;
                // One standard text control per document item. Its clipped bounds and
                // native visibility describe the presented portion to both accessibility APIs.
                if visible {SetWindowPos(c.hwnd,null_mut(),r.x-self.viewport.left,top,r.w,bottom-top,SWP_NOZORDER|SWP_NOACTIVATE|SWP_NOREDRAW|SWP_SHOWWINDOW);} else if GetWindowLongW(c.hwnd,GWL_STYLE) as u32 & WS_VISIBLE!=0 {ShowWindow(c.hwnd,SW_HIDE);}
                continue;
            }
            if (450..500).contains(&c.id) {
                Y.with(|v| v.borrow_mut()[(c.id - 450) as usize] = (r.y - offset, r.h));
            }
            if (465..=470).contains(&c.id){continue;}
            let (t, cut, bot) = self.clipped(r, offset);
            let old = previous.map(|p| self.clipped(r, p));
            if old.map(|v| v.0) != Some(t) {
                place_flags(
                    self.host,
                    c.hwnd,
                    Rect::new(t.x-self.viewport.left,t.y-self.viewport.top,t.w,t.h),
                    c.sizing,
                    if previous.is_some() {
                        SWP_NOREDRAW | SWP_NOCOPYBITS
                    } else {
                        0
                    },
                );
            }
            if old.map(|v| (v.1, v.2)) != Some((cut, bot)) {
                // A combo's native closed height need not equal its requested
                // height. Bound even a fully visible row to the document box.
                let rg = CreateRectRgn(0, cut, r.w, bot);
                if SetWindowRgn(c.hwnd, rg, 0) == 0 && !rg.is_null() {
                    DeleteObject(rg);
                }
            }
        }
    }
}
pub(super) unsafe fn scroll(parent: HWND, value: i32) -> bool {
    DOCUMENT.with(|v| {
        let v = v.borrow();
        let Some(doc) = v.as_ref() else { return false };
        if GetDlgItem(parent, 498) != doc.bar {
            return false;
        }
        let pos = value.clamp(0, doc.max);
        let prev = HOME_SCROLL.replace(pos);
        if pos != prev {
            doc.position(parent,pos,Some(prev));
            let si=SCROLLINFO{cbSize:std::mem::size_of::<SCROLLINFO>() as _,fMask:SIF_POS,nPos:pos,..Default::default()};
            SetScrollInfo(doc.bar,SB_CTL,&si,1);
            use windows_sys::Win32::Graphics::Gdi::*;
            RedrawWindow(doc.host,null_mut(),null_mut(),RDW_INVALIDATE|RDW_ERASE|RDW_ALLCHILDREN|RDW_UPDATENOW);
        } true
    })
}
