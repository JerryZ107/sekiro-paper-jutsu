"""Fully automatic turn experiment while the player is really walking.

The script:
  1. brings the game window to the foreground,
  2. holds W (real key event) so the mod's camera realign is cancelled,
  3. once the character is moving, injects a *different* world direction into
     the manipulator move vector (`man+0x10` / `+0xC0`) at a high rate,
  4. reports whether the facing yaw followed the injected direction.

If the yaw follows, `man+0x10` is a usable native-turn interface and the game's
own turn animation is being driven by it.

    python sek_auto_counter.py --deg 150 --ms 600
"""
import argparse
import ctypes
import ctypes.wintypes as wt
import math
import sys
import time

from sek_probe import find_pid, resolve
from sek_turn_test import WProc

user32 = ctypes.WinDLL('user32', use_last_error=True)
user32.keybd_event.argtypes = [wt.BYTE, wt.BYTE, wt.DWORD, ctypes.c_size_t]
user32.EnumWindows.argtypes = [ctypes.c_void_p, wt.LPARAM]
user32.GetWindowThreadProcessId.argtypes = [wt.HWND, ctypes.POINTER(wt.DWORD)]

VK_W = 0x57


def find_hwnd(pid):
    found = []

    @ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    def cb(hwnd, _lparam):
        p = wt.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(p))
        if p.value == pid and user32.IsWindowVisible(hwnd):
            found.append(hwnd)
        return True

    user32.EnumWindows(cb, 0)
    return found[0] if found else None


def key(vk, down):
    user32.keybd_event(vk, 0x11, 0 if down else 2, 0)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--deg', type=float, default=150.0)
    ap.add_argument('--ms', type=int, default=600)
    args = ap.parse_args()

    pid = find_pid()
    if not pid:
        print('sekiro.exe is not running')
        return 1
    hwnd = find_hwnd(pid)
    if not hwnd:
        print('game window not found')
        return 1
    user32.SetForegroundWindow(hwnd)
    time.sleep(0.4)

    p = WProc(pid)
    r = resolve(p)
    if not r or not r['phys'] or not r['man']:
        print('player not resolved')
        return 1
    phys, man = r['phys'], r['man']

    yaw_start = p.f32(phys + 0x74)
    print(f'yaw before = {math.degrees(yaw_start):.2f} deg')

    key(VK_W, True)
    time.sleep(0.35)          # let the character actually start walking
    yaw_walking = p.f32(phys + 0x74)
    m10_walking = p.read(man + 0x10, 16)
    print(f'walking: yaw={math.degrees(yaw_walking):.2f} m10={m10_walking.hex()}')

    target = yaw_walking + math.radians(args.deg)
    tx, tz = -math.sin(target), -math.cos(target)
    print(f'injecting yaw={math.degrees(target):.2f} deg vec=({tx:.3f}, 0, {tz:.3f})')

    deadline = time.time() + args.ms / 1000.0
    samples = []
    next_log = time.time()
    n = 0
    while time.time() < deadline:
        p.write_f4(man + 0x10, tx, 0.0, tz, 0.0)
        p.write_f4(man + 0xC0, tx, 0.0, tz, 0.0)
        n += 1
        now = time.time()
        if now >= next_log:
            y = p.f32(phys + 0x74)
            pos = p.f4(phys + 0x80)
            samples.append(math.degrees(y))
            ptxt = f'{pos[0]:8.2f},{pos[2]:8.2f}' if pos else '-'
            print(f'  yaw={math.degrees(y):8.2f}  pos=({ptxt})  writes={n}')
            next_log = now + 0.05
    key(VK_W, False)
    print(f'wrote {n} times; yaw samples: {[round(s, 1) for s in samples]}')
    if samples:
        print(f'yaw drift during injection: {samples[-1] - samples[0]:+.2f} deg')
    return 0


if __name__ == '__main__':
    sys.exit(main())
