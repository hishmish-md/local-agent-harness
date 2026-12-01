//! Responsive layout for the existing native workbench controls.

use std::{cell::RefCell, ptr::null_mut, rc::Rc};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::MapWindowPoints,
    UI::WindowsAndMessaging::{
        GetClassNameW, GetClientRect, GetDlgCtrlID, GetDlgItem, GetWindow, GetWindowLongW,
        GetWindowRect, SendMessageW, SetWindowPos, CBS_DROPDOWN, CBS_DROPDOWNLIST, CB_ERR,
        CB_GETDROPPEDCONTROLRECT, ES_MULTILINE, GWL_STYLE, GW_CHILD, GW_HWNDNEXT, SWP_NOACTIVATE,
        SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER,
    },
};

// The workbench uses Win32's 96-DPI logical client space (not outer-window or
// physical monitor pixels). Windows virtualizes that space for this app at other DPIs.
const BASE_CLIENT_96_DPI: (i32, i32) = (824, 551);
const VIEW_LEFT: i32 = 195;
const VIEW_TOP: i32 = 150;
const RIGHT_MARGIN: i32 = 19;
const RAIL_X: i32 = 12;
const EXPANDED_RAIL: i32 = 165;
const COLLAPSED_RAIL: i32 = 80;
const TOGGLE_ID: i32 = 110;
const ACTION_MIN: [i32; 5] = [99, 118, 48, 65, 134];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Rect {
    const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    fn right(self) -> i32 {
        self.x + self.w
    }

    fn bottom(self) -> i32 {
        self.y + self.h
    }
}

#[derive(Clone, Copy)]
enum Sizing {
    Fixed,
    Scrollable,
    DropDown { extra_height: i32 },
}

#[derive(Clone, Copy)]
struct ViewControl {
    hwnd: HWND,
    id: i32,
    base: Rect,
    sizing: Sizing,
}

thread_local! {
    // The workbench has one parent per UI thread. A view render replaces the snapshot.
    static VIEW: RefCell<Option<(HWND, Rc<[ViewControl]>)>> = const { RefCell::new(None) };
}

struct Layout {
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
    rail_left: i32,
    rail_width: i32,
    rail_top: i32,
    rail_pitch: i32,
    client: Rect,
}

impl Layout {
    fn new(width: i32, height: i32, collapsed: bool) -> Self {
        let wide = width >= 1100;
        let rail_left = RAIL_X.min(width / 16);
        let rail_width = (if collapsed {
            COLLAPSED_RAIL
        } else if wide {
            251
        } else {
            EXPANDED_RAIL
        })
        .min(width / 3);
        let left = if collapsed {
            rail_left + rail_width + 10
        } else if wide {
            276
        } else {
            VIEW_LEFT
        }
        .min(width / 2);
        let right = width - RIGHT_MARGIN.min(width / 16);
        let top = VIEW_TOP.min(height);
        let rail_top = if wide && !collapsed && height >= 700 {
            68
        } else {
            12.min(height / 16)
        };
        let rail_pitch = ((height - rail_top - 46) / 9).clamp(1, 45);
        Self {
            left,
            right,
            top,
            bottom: height,
            rail_left,
            rail_width,
            rail_top,
            rail_pitch,
            client: Rect::new(0, 0, width, height),
        }
    }

    fn rail(&self, index: i32) -> Rect {
        self.clip(Rect::new(
            self.rail_left,
            self.rail_top + self.rail_pitch * index,
            self.rail_width,
            if index == 9 {
                34
            } else {
                (self.rail_pitch - 5).clamp(1, 40)
            },
        ))
    }

    fn chrome(&self) -> [(i32, Rect); 8] {
        let width = self.right - self.left;
        let gap = 6.min(width / 12);
        let action_width = width - 4 * gap;
        let min_total: i32 = ACTION_MIN.iter().sum();
        let mut x = self.left;
        let mut used_min = 0;
        let mut used_width = 0;
        let mut placements = [(0, Rect::new(0, 0, 0, 0)); 8];
        for (i, min) in ACTION_MIN.into_iter().enumerate() {
            used_min += min;
            let edge = if action_width >= min_total {
                used_min + proportional(i as i32 + 1, action_width - min_total, 5)
            } else {
                proportional(used_min, action_width, min_total)
            };
            let button_width = edge - used_width;
            placements[i] = (
                200 + i as i32,
                self.clip(Rect::new(x, 12, button_width, 34)),
            );
            x += button_width + gap;
            used_width = edge;
        }
        let label_width = 145.min(width / 2);
        placements[5] = (
            205,
            self.clip(Rect::new(
                self.left + label_width + 2,
                49,
                (width - label_width - 2).max(0),
                24,
            )),
        );
        placements[6] = (206, self.clip(Rect::new(self.left, 54, label_width, 19)));
        placements[7] = (207, self.clip(Rect::new(self.left, 78, width, 71)));
        placements
    }

    fn view(&self, base: Rect, rows: &Rows) -> Rect {
        let x_at = |x: i32| {
            self.left
                + proportional(
                    x - VIEW_LEFT,
                    self.right - self.left,
                    BASE_CLIENT_96_DPI.0 - RIGHT_MARGIN - VIEW_LEFT,
                )
        };
        let x = x_at(base.x);
        let y = self.top + rows.at(base.y);
        self.clip(Rect::new(
            x,
            y,
            x_at(base.right()) - x,
            self.top + rows.at(base.bottom()) - y,
        ))
    }

    fn clip(&self, rect: Rect) -> Rect {
        let x = rect.x.clamp(0, self.client.w);
        let y = rect.y.clamp(0, self.client.h);
        Rect::new(
            x,
            y,
            rect.right().clamp(x, self.client.w) - x,
            rect.bottom().clamp(y, self.client.h) - y,
        )
    }
}

fn proportional(offset: i32, span: i32, base_span: i32) -> i32 {
    ((i64::from(offset) * i64::from(span) + i64::from(base_span / 2)) / i64::from(base_span)) as i32
}

const BASE_ROWS: usize = (BASE_CLIENT_96_DPI.1 - VIEW_TOP) as usize;

struct Rows([i32; BASE_ROWS + 1]);

impl Rows {
    fn new(controls: &[ViewControl], target: i32) -> Self {
        let mut fixed = [false; BASE_ROWS];
        let mut pane = [false; BASE_ROWS];
        let row = |y: i32| (y - VIEW_TOP).clamp(0, BASE_ROWS as i32) as usize;
        for control in controls {
            let start = control.base.y;
            let end = control.base.bottom();
            if matches!(control.sizing, Sizing::Scrollable) {
                // Keep up to three text lines and the borders even at compact sizes.
                let keep = (start + 48).min(end);
                fixed[row(start)..row(keep)].fill(true);
                pane[row(keep)..row(end)].fill(true);
            } else {
                // Rigid rows include a pixel of breathing room at each edge.
                fixed[row(start - 1)..row(end + 1)].fill(true);
            }
        }
        let delta = target - BASE_ROWS as i32;
        let grow_panes = delta > 0 && (0..BASE_ROWS).any(|i| pane[i] && !fixed[i]);
        let elastic = |i: usize| !fixed[i] && (!grow_panes || pane[i]);
        let count = (0..BASE_ROWS).filter(|&i| elastic(i)).count() as i32;
        let mut edges = [0; BASE_ROWS + 1];
        let mut used = 0;
        for i in 0..BASE_ROWS {
            if count == 0 || delta < -count {
                // Only for a space too short to display every rigid row at full height.
                edges[i + 1] = proportional(i as i32 + 1, target, BASE_ROWS as i32);
            } else {
                used += i32::from(elastic(i));
                edges[i + 1] =
                    i as i32 + 1 + delta.signum() * proportional(used, delta.abs(), count);
            }
        }
        Self(edges)
    }

    fn at(&self, y: i32) -> i32 {
        self.0[(y - VIEW_TOP).clamp(0, BASE_ROWS as i32) as usize]
    }
}

unsafe fn child_rect(parent: HWND, hwnd: HWND) -> Option<Rect> {
    if hwnd.is_null() {
        return None;
    }
    let mut rect = RECT::default();
    if GetWindowRect(hwnd, &mut rect) == 0 {
        return None;
    }
    let mut corners = [
        POINT {
            x: rect.left,
            y: rect.top,
        },
        POINT {
            x: rect.right,
            y: rect.bottom,
        },
    ];
    // Zero is also a valid mapping (the origins can coincide).
    MapWindowPoints(null_mut(), parent, corners.as_mut_ptr(), 2);
    Some(Rect::new(
        corners[0].x,
        corners[0].y,
        corners[1].x - corners[0].x,
        corners[1].y - corners[0].y,
    ))
}

unsafe fn sizing(hwnd: HWND, closed_height: i32) -> Sizing {
    let mut name = [0; 16];
    let len = GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32).max(0) as usize;
    let class = String::from_utf16_lossy(&name[..len]);
    let style = GetWindowLongW(hwnd, GWL_STYLE);
    if class.eq_ignore_ascii_case("ComboBox")
        && matches!(style & 3, CBS_DROPDOWN | CBS_DROPDOWNLIST)
    {
        let mut dropped = RECT::default();
        if SendMessageW(
            hwnd,
            CB_GETDROPPEDCONTROLRECT,
            0,
            &mut dropped as *mut RECT as isize,
        ) != CB_ERR as isize
        {
            return Sizing::DropDown {
                extra_height: (dropped.bottom - dropped.top - closed_height).max(0),
            };
        }
    }
    if class.eq_ignore_ascii_case("ListBox")
        || (class.eq_ignore_ascii_case("Edit") && style & ES_MULTILINE != 0)
    {
        Sizing::Scrollable
    } else {
        Sizing::Fixed
    }
}

/// Prefer the desktop oracle viewport on large displays, bounded by the work area.
pub(crate) unsafe fn initial_size() -> (i32, i32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETWORKAREA};
    let mut area = RECT::default();
    if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0) == 0 {
        return (840, 590);
    }
    (
        (area.right - area.left).min(1456),
        (area.bottom - area.top).min(1039),
    )
}

/// Captures original view geometry after rendering and before the first layout.
/// Include hidden controls: e.g. Home's name editor can be shown without rendering again.
///
/// # Safety
/// `parent` must be the live workbench window on the calling UI thread. Call once
/// per fresh render, while the direct child controls are still at their authored positions.
pub(crate) unsafe fn reset_view(parent: HWND) {
    HOME_SCROLL.set(0);
    let mut controls = Vec::new();
    let mut hwnd = GetWindow(parent, GW_CHILD);
    while !hwnd.is_null() {
        let id = GetDlgCtrlID(hwnd);
        if id >= 400 && !crate::roadmap_ui::is_roadmap_cmd(id as usize) {
            if let Some(base) = child_rect(parent, hwnd) {
                controls.push(ViewControl {
                    hwnd,
                    id,
                    base,
                    sizing: sizing(hwnd, base.h),
                });
            }
        }
        hwnd = GetWindow(hwnd, GW_HWNDNEXT);
    }
    VIEW.with(|view| view.replace(Some((parent, controls.into()))));
}

unsafe fn place(parent: HWND, hwnd: HWND, target: Rect, sizing: Sizing) {
    let Some(current) = child_rect(parent, hwnd) else {
        return;
    };
    if target == current {
        return;
    }
    let mut flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER;
    let mut height = target.h;
    if target.w == current.w && target.h == current.h {
        flags |= SWP_NOSIZE;
    } else if let Sizing::DropDown { extra_height } = sizing {
        // SetWindowPos's height applies to the *whole* combo, including the popup.
        // Its visible closed portion is sized by the native control/font, not by us.
        height += extra_height;
    }
    SetWindowPos(
        hwnd,
        null_mut(),
        target.x,
        target.y,
        target.w,
        height,
        flags,
    );
}

/// Positions existing HWNDs without recreating controls or changing focus, text,
/// visibility, Z-order, or tab order. Repeat freely after WM_SIZE or a rail toggle.
///
/// # Safety
/// `parent` must be the live workbench window on the calling UI thread.
pub(crate) unsafe fn apply(parent: HWND, collapsed: bool) {
    let mut client = RECT::default();
    if GetClientRect(parent, &mut client) == 0 || client.right <= 0 || client.bottom <= 0 {
        return;
    }
    let layout = Layout::new(client.right, client.bottom, collapsed);
    for i in 0..=9 {
        let id = if i == 9 { TOGGLE_ID } else { 100 + i };
        place(
            parent,
            GetDlgItem(parent, id),
            layout.rail(i),
            Sizing::Fixed,
        );
    }
    let top = layout.rail(9).bottom() + 4;
    let h = ((client.bottom - top) / 3).clamp(1, 28);
    let w = (layout.rail_width - 4) / 2;
    for i in 0..6 {
        let hwnd = GetDlgItem(parent, crate::roadmap_ui::CMD_ROADMAP_BASE as i32 + i);
        if !hwnd.is_null() {
            place(parent, hwnd, layout.clip(Rect::new(layout.rail_left + (i % 2) * (w + 4), top + (i / 2) * h, w, (h - 2).max(1))), Sizing::Fixed);
        }
    }
    for (id, rect) in layout.chrome() {
        place(parent, GetDlgItem(parent, id), rect, Sizing::Fixed);
    }
    if crate::views::crew_run_panel::arrange(parent, layout.left, layout.top, layout.right, layout.bottom) {
        return;
    }
    let controls = VIEW.with(|view| {
        view.borrow()
            .as_ref()
            .filter(|(owner, _)| *owner == parent)
            .map(|(_, controls)| Rc::clone(controls))
    });
    if let Some(controls) = controls {
        if !GetDlgItem(parent, 448).is_null() {
            arrange_home(parent, &layout, &controls);
            return;
        }
        let rows = Rows::new(&controls, layout.bottom - layout.top);
        for control in controls.iter() {
            if GetDlgItem(parent, control.id) == control.hwnd {
                place(
                    parent,
                    control.hwnd,
                    layout.view(control.base, &rows),
                    control.sizing,
                );
            }
        }
    }
}

#[path = "home_layout.rs"]
mod home_layout;
use home_layout::{arrange_home, HOME_SCROLL};
pub(crate) use home_layout::{home_scroll, reveal_focus};

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::{
        Graphics::Gdi::{GetStockObject, DEFAULT_GUI_FONT},
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, GetWindowTextW, SetWindowTextW, CB_ADDSTRING,
            CB_GETCURSEL, CB_SETCURSEL, LB_ADDSTRING, LB_GETCURSEL, LB_SETCURSEL, SWP_NOMOVE,
            WM_SETFONT, WS_CHILD, WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
        },
    };

    fn overlaps(a: Rect, b: Rect) -> bool {
        a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
    }

    fn assert_fit(width: i32, height: i32, rects: &[Rect]) {
        for (i, &a) in rects.iter().enumerate() {
            assert!(a.x >= 0 && a.y >= 0 && a.w > 0 && a.h > 0, "{a:?}");
            assert!(
                a.right() <= width && a.bottom() <= height,
                "{a:?} in {width}x{height}"
            );
            for &b in &rects[..i] {
                assert!(!overlaps(a, b), "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn geometry_preserves_dense_rows_and_grows_the_scrollable_pane() {
        let control = |base, sizing| ViewControl {
            hwnd: null_mut(),
            id: 400,
            base,
            sizing,
        };
        let mut controls = (0..9)
            .map(|i| control(Rect::new(195, 150 + 27 * i, 610, 24), Sizing::Fixed))
            .collect::<Vec<_>>();
        controls.extend([
            control(Rect::new(195, 398, 610, 114), Sizing::Scrollable),
            control(Rect::new(195, 520, 610, 18), Sizing::Fixed),
        ]);
        for (w, h) in [(744, 481), BASE_CLIENT_96_DPI, (1024, 681)] {
            for collapsed in [false, true] {
                let layout = Layout::new(w, h, collapsed);
                let rows = Rows::new(&controls, h - VIEW_TOP);
                let view = controls
                    .iter()
                    .map(|c| layout.view(c.base, &rows))
                    .collect::<Vec<_>>();
                for (base, actual) in controls.iter().zip(&view) {
                    if matches!(base.sizing, Sizing::Fixed) {
                        assert_eq!(actual.h, base.base.h);
                    }
                    if (w, h) == BASE_CLIENT_96_DPI && !collapsed {
                        assert_eq!(*actual, base.base);
                    }
                }
                assert_eq!(layout.rail(0).w, if collapsed { 80 } else { 165 });
                assert_eq!(view[0].x, if collapsed { 102 } else { 195 });
                assert_eq!(view[0].right(), w - RIGHT_MARGIN);
                assert!(view[9].h >= 48);
                if h > BASE_CLIENT_96_DPI.1 {
                    assert!(view[9].h > controls[9].base.h);
                }
                let mut all = (0..=9).map(|i| layout.rail(i)).collect::<Vec<_>>();
                all.extend(layout.chrome().map(|(_, rect)| rect));
                all.extend(view);
                assert_fit(w, h, &all);
            }
        }
    }

    #[test]
    fn native_children_survive_resize_collapse_and_fresh_view() {
        // Standard edit messages, without enabling the Win32 UI Controls feature.
        const EM_GETSEL: u32 = 0xb0;
        const EM_SETSEL: u32 = 0xb1;

        fn wide(text: &str) -> Vec<u16> {
            text.encode_utf16().chain(Some(0)).collect()
        }

        unsafe fn create(parent: HWND, class: &str, id: i32, rect: Rect, style: u32) -> HWND {
            let hwnd = CreateWindowExW(
                0,
                wide(class).as_ptr(),
                wide("").as_ptr(),
                style,
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                parent,
                id as _,
                null_mut(),
                std::ptr::null(),
            );
            assert!(!hwnd.is_null(), "create {class}.{id}");
            if !parent.is_null() {
                SendMessageW(
                    hwnd,
                    WM_SETFONT,
                    GetStockObject(DEFAULT_GUI_FONT) as usize,
                    0,
                );
            }
            hwnd
        }

        struct TestWindow(HWND);
        impl Drop for TestWindow {
            fn drop(&mut self) {
                unsafe { DestroyWindow(self.0) };
            }
        }

        unsafe fn drop_height(hwnd: HWND) -> i32 {
            let mut rect = RECT::default();
            assert_ne!(
                SendMessageW(
                    hwnd,
                    CB_GETDROPPEDCONTROLRECT,
                    0,
                    &mut rect as *mut RECT as isize
                ),
                CB_ERR as isize
            );
            rect.bottom - rect.top
        }

        unsafe {
            let parent = TestWindow(create(
                null_mut(),
                "STATIC",
                0,
                Rect::new(20, 20, 840, 590),
                WS_OVERLAPPEDWINDOW,
            ));
            let p = parent.0;
            let child = WS_CHILD | WS_VISIBLE;
            let tab = child | WS_TABSTOP;
            let mut handles = (100..=108)
                .chain([110])
                .chain(200..=207)
                .map(|id| {
                    create(
                        p,
                        if id == 205 {
                            "EDIT"
                        } else if id >= 206 {
                            "STATIC"
                        } else {
                            "BUTTON"
                        },
                        id,
                        Rect::new(0, 0, 1, 1),
                        tab,
                    )
                })
                .collect::<Vec<_>>();
            let combo = create(
                p,
                "COMBOBOX",
                401,
                Rect::new(195, 150, 160, 130),
                tab | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
            );
            for i in 0..12 {
                SendMessageW(
                    combo,
                    CB_ADDSTRING,
                    0,
                    wide(&format!("Item {i}")).as_ptr() as isize,
                );
            }
            SendMessageW(combo, CB_SETCURSEL, 7, 0);
            let edit = create(p, "EDIT", 402, Rect::new(370, 150, 435, 24), tab);
            let pane = create(
                p,
                "EDIT",
                403,
                Rect::new(375, 200, 430, 312),
                tab | WS_VSCROLL | ES_MULTILINE as u32,
            );
            let list = create(
                p,
                "LISTBOX",
                405,
                Rect::new(195, 200, 170, 312),
                tab | WS_VSCROLL,
            );
            SendMessageW(
                list,
                LB_ADDSTRING,
                0,
                wide("Existing row").as_ptr() as isize,
            );
            SendMessageW(list, LB_SETCURSEL, 0, 0);
            let footer = create(p, "STATIC", 950, Rect::new(195, 520, 610, 18), child);
            let hidden = create(
                p,
                "EDIT",
                404,
                Rect::new(195, 178, 160, 21),
                WS_CHILD | WS_TABSTOP,
            );
            let view = [combo, edit, pane, list, footer, hidden];
            handles.extend(view);
            let text = wide("Preserve this draft");
            assert_ne!(SetWindowTextW(edit, text.as_ptr()), 0);
            SendMessageW(edit, EM_SETSEL, 3, 8);
            let original_popup = drop_height(combo);
            assert!(original_popup > 70);
            let original_combo = child_rect(p, combo).unwrap();
            reset_view(p);
            let mut initial_compact = None;
            for (outer, collapsed) in [
                ((760, 520), false),
                ((760, 520), true),
                ((1040, 720), true),
                ((1040, 720), false),
                ((760, 520), false),
            ] {
                assert_ne!(
                    SetWindowPos(
                        p,
                        null_mut(),
                        0,
                        0,
                        outer.0,
                        outer.1,
                        SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOZORDER
                    ),
                    0
                );
                apply(p, collapsed);
                let snapshot = || {
                    handles
                        .iter()
                        .map(|&h| child_rect(p, h).unwrap())
                        .collect::<Vec<_>>()
                };
                let actual = snapshot();
                apply(p, collapsed);
                assert_eq!(actual, snapshot());
                let mut client = RECT::default();
                assert_ne!(GetClientRect(p, &mut client), 0);
                assert_fit(client.right, client.bottom, &actual);
                if outer == (760, 520) && !collapsed {
                    if let Some(initial) = &initial_compact {
                        assert_eq!(initial, &actual);
                    } else {
                        initial_compact = Some(actual);
                    }
                }
                assert_eq!(child_rect(p, combo).unwrap().h, original_combo.h);
                assert_eq!(drop_height(combo), original_popup);
                assert_eq!(SendMessageW(combo, CB_GETCURSEL, 0, 0), 7);
                assert_eq!(SendMessageW(list, LB_GETCURSEL, 0, 0), 0);
                assert_eq!(SendMessageW(edit, EM_GETSEL, 0, 0), (8 << 16) | 3);
                let mut buffer = [0u16; 32];
                let n = GetWindowTextW(edit, buffer.as_mut_ptr(), buffer.len() as i32);
                assert_eq!(&buffer[..n as usize + 1], &text);
                assert_eq!(GetWindowLongW(hidden, GWL_STYLE) as u32 & WS_VISIBLE, 0);
            }
            for hwnd in view {
                assert_ne!(DestroyWindow(hwnd), 0);
            }
            let new_edit = create(p, "EDIT", 402, Rect::new(520, 150, 285, 24), tab);
            reset_view(p);
            apply(p, true);
            let new_rect = child_rect(p, new_edit).unwrap();
            assert!(new_rect.x > 400);
            assert_eq!(new_rect.h, 24);
        }
    }
}
