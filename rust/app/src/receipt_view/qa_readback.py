"""Read and close the saved receipt dialog for controller acceptance scripts."""

import ctypes
import time

from win32_driver import enum_top_windows_for_pid, get_window_text, user32  # pyright: ignore[reportMissingImports]


def read_and_close(pid: int) -> str:
    deadline = time.monotonic() + 3.0
    while time.monotonic() < deadline:
        for hwnd in enum_top_windows_for_pid(pid):
            if (
                not user32.IsWindowVisible(hwnd)
                or get_window_text(hwnd) != "Saved run receipt"
            ):
                continue
            edit = user32.GetDlgItem(hwnd, 1010)
            assert edit and user32.IsWindowVisible(edit), (
                "Missing native receipt evidence"
            )
            buf = ctypes.create_unicode_buffer(4096)
            try:
                assert user32.SendMessageW(
                    edit, 0x000D, len(buf), ctypes.addressof(buf)
                )
                return buf.value.replace("\r\n", "\n")
            finally:
                user32.SendMessageW(hwnd, 0x0010, 0, 0)
                assert not user32.IsWindow(hwnd), "Saved receipt did not close"
        time.sleep(0.025)
    raise AssertionError("Saved run receipt dialog did not open")
