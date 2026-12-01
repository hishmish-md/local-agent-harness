"""Win32 Home regression. Run with the release exe and an evidence directory.

QA-only dependencies: pywin32 and Pillow. Never switches the input desktop.
"""
import ctypes
import json
import subprocess
import sys
import time
import uuid
from pathlib import Path

import win32api
import win32con
import win32event
import win32gui
import win32process
import win32service
import win32ui
from PIL import Image
from win32_driver import CrewNativeApp, user32


def isolated_worker(exe, evidence):
    name = "CrewHomeQA_" + uuid.uuid4().hex
    desktop = win32service.CreateDesktop(name, 0, 0x000F01FF, None)
    try:
        info = win32process.STARTUPINFO()
        info.lpDesktop = "winsta0\\" + name
        command = subprocess.list2cmdline([sys.executable, __file__, str(exe), str(evidence), name])
        proc, _, _, _ = win32process.CreateProcess(None, command, None, None, False, 0, None, None, info)
        assert win32event.WaitForSingleObject(proc, 60000) == win32con.WAIT_OBJECT_0
        return win32process.GetExitCodeProcess(proc)
    finally:
        desktop.CloseDesktop()


def exercise(exe, evidence, name):
    desktop = win32service.GetThreadDesktop(win32api.GetCurrentThreadId())
    buf = ctypes.create_unicode_buffer(256)
    assert user32.GetUserObjectInformationW(int(desktop), 2, buf, ctypes.sizeof(buf), None)
    assert buf.value == name
    app = CrewNativeApp(exe)

    def control(id):
        c = app.find_child_by_id(id)
        assert c is not None, id
        return c

    def text(id):
        buf = ctypes.create_unicode_buffer(8192)
        user32.SendMessageW(control(id).hwnd, win32con.WM_GETTEXT, len(buf), ctypes.addressof(buf))
        return buf.value

    def snap(tag):
        win32gui.RedrawWindow(hwnd,None,None,0x0185) # UPDATENOW|ALLCHILDREN|ERASE|INVALIDATE
        w, h = win32gui.GetClientRect(hwnd)[2:]
        dc = win32gui.GetDC(hwnd)
        source = win32ui.CreateDCFromHandle(dc)
        dest = source.CreateCompatibleDC()
        bmp = win32ui.CreateBitmap()
        bmp.CreateCompatibleBitmap(source, w, h)
        old = dest.SelectObject(bmp)
        try:
            # Read the visible client's DC, not a generated layout or image fixture.
            dest.BitBlt((0, 0), (w, h), source, (0, 0), win32con.SRCCOPY)
            im = Image.frombytes('RGB', (w,h), bmp.GetBitmapBits(True), 'raw', 'BGRX')
            colors = im.getcolors(w*h)
            if not colors or len(colors) <= 30:
                # DWM can withhold the redirected DC on a non-input desktop.
                assert user32.PrintWindow(hwnd,dest.GetSafeHdc(),3)
                im = Image.frombytes("RGB",(w,h),bmp.GetBitmapBits(True),"raw","BGRX")
                colors = im.getcolors(w*h)
            assert colors and len(colors) > 30
            im.save(evidence / (tag+'.png'))
            (evidence/(tag+'.json')).write_text(json.dumps([vars(c) for c in app.children()], indent=2), encoding='utf8')
        finally:
            dest.SelectObject(old)
            win32gui.DeleteObject(bmp.GetHandle())
            dest.DeleteDC()
            # The original HDC is borrowed from the workbench window.
            del source
            win32gui.ReleaseDC(hwnd, dc)

    try:
        hwnd = app.start()
        win32gui.MoveWindow(hwnd, 0, 0, 1456, 1039, True)
        time.sleep(.15)
        assert win32gui.GetClientRect(hwnd)[2:] == (1440, 1000)
        assert user32.GetDpiForWindow(ctypes.c_void_p(hwnd)) == 96
        snap('wide')
        # The canonical default Home paints the populated name form below the
        # greeting, despite the form's hidden attribute (author display:flex).
        assert all(control(i).visible for i in (428, 419, 420, 421)), 'default name form missing'
        assert text(419) and text(419) in text(400)
        assert control(419).rect[1] > control(428).rect[1] > control(418).rect[3]
        assert control(422).rect[1] > control(419).rect[3]
        ids = [425, 412, 413, 415, 416, 414]
        titles = ['Simulated Crew Runs', 'First-Run Readiness', 'Models & Manifest Pin', 'Browser & Isolation', 'Portable Pack & Diagnostics', 'Skills & Skill Creator']
        for id, title in zip(ids, titles):
            c = control(id)
            assert c.class_name == 'Button' and title in c.text, (title,c)
        assert len({control(id).rect[1] for id in ids[:4]}) == 1
        assert control(416).rect[1] > control(425).rect[1]
        app.click_button(418)
        assert control(419).visible
        win32gui.SendMessage(control(419).hwnd, win32con.WM_SETTEXT, 0, 'Reference Tester')
        app.click_button(420)
        assert 'Reference Tester' in text(400)
        app.click_button(418)
        snap('name-editor')
        app.click_button(421)
        app.click_button(404)
        assert 'Simulated offline' in text(407)
        app.click_button(410)
        assert 'Offline simulated chat ready.' in text(407)
        app.click_button(422)
        assert 'Sample only' in text(407)
        app.click_button(410)
        draft = control(408).hwnd
        win32gui.SendMessage(draft,win32con.WM_SETTEXT,0,'Private QA draft')
        for size, tag in [((1456,1039),'wide-cards'),((790,550),'compact-cards')]:
            win32gui.MoveWindow(hwnd, 0, 0, *size, True)
            win32gui.SendMessage(hwnd, win32con.WM_VSCROLL, win32con.SB_BOTTOM, 0)
            time.sleep(.1)
            snap(tag)
            for c in app.children():
                if 400 <= c.ctrl_id < 950 and c.visible:
                    top = win32gui.ScreenToClient(hwnd,c.rect[:2])[1]
                    bottom = win32gui.ScreenToClient(hwnd,c.rect[2:])[1]
                    assert bottom <= 0 or top >= 150, (tag,c)
            x, y = win32gui.ScreenToClient(hwnd,control(414).rect[:2])
            w, h = win32gui.GetClientRect(hwnd)[2:]
            assert 0 <= x < w and 150 <= y < h
        app.click_button(110)
        assert control(408).hwnd == draft and text(408) == 'Private QA draft'
        app.click_button(110)
        # Start on the final chip. IsDialogMessage must reveal the next native
        # tab stop (the draft) even when it is fully above the viewport.
        win32gui.SendMessage(hwnd, win32con.WM_NEXTDLGCTL, control(406).hwnd, 1)
        win32gui.PostMessage(control(406).hwnd,win32con.WM_KEYDOWN,win32con.VK_TAB,0)
        time.sleep(.15)
        y=win32gui.ScreenToClient(hwnd,control(408).rect[:2])[1]
        assert 150 <= y < h, ('keyboard reveal',y,h)
        snap('keyboard-reveal')
        app.click_button(409)
        assert 'Private QA draft' in text(407) and not text(408)
        app.click_button(414)
        assert 'Skills' in text(950)
        app.click_button(100)
        assert control(400).visible
        print('PASS: private desktop; native cards, name save/cancel, chat chip/send/clear, sample receipt, resize, scroll, fixed operator strip, rail collapse, keyboard reveal, Skills navigation and return.')
    finally:
        app.close()


if __name__ == '__main__':
    exe, evidence = [Path(s).resolve() for s in sys.argv[1:3]]
    evidence.mkdir(exist_ok=True, parents=True)
    if len(sys.argv) == 3:
        sys.exit(isolated_worker(exe, evidence))
    exercise(exe, evidence, sys.argv[3])
