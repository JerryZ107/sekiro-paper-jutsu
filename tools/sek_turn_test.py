"""One-shot turn experiment: push a world direction into the manipulator and
watch the player's yaw react.

    python sek_turn_test.py --deg 180 --ms 250

It reads the current facing yaw, then re-applies
`man+0x10 = man+0xC0 = (-sin(target), 0, -cos(target))`
at a high rate for `--ms`, sampling yaw every few ms.

If the yaw follows the injected direction, the manipulator move vector is a
usable "turn" interface. A `--overwrite` mode writes the yaw field directly as a
control experiment (should snap instantly).
"""
import argparse
import ctypes
import ctypes.wintypes as wt
import math
import struct
import sys
import time

from sek_probe import Proc, find_pid, resolve

PROCESS_VM_WRITE = 0x0020
PROCESS_VM_OPERATION = 0x0008
OFF_PHYS_ROT = 0x70

k32 = ctypes.WinDLL('kernel32', use_last_error=True)
k32.WriteProcessMemory.argtypes = [
    wt.HANDLE, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t,
    ctypes.POINTER(ctypes.c_size_t),
]
k32.WriteProcessMemory.restype = wt.BOOL


class WProc(Proc):
    def __init__(self, pid):
        self.handle = k32.OpenProcess(0x0010 | 0x0400 | PROCESS_VM_WRITE | PROCESS_VM_OPERATION,
                                      False, pid)
        if not self.handle:
            raise OSError(f'OpenProcess failed: {ctypes.get_last_error()}')
        self._got = ctypes.c_size_t()

    def write(self, addr, data):
        buf = ctypes.create_string_buffer(data, len(data))
        ok = k32.WriteProcessMemory(self.handle, addr, buf, len(data), ctypes.byref(self._got))
        return bool(ok) and self._got.value == len(data)

    def write_f4(self, addr, a, b, c, d):
        arr = (ctypes.c_float * 4)(a, b, c, d)
        ok = k32.WriteProcessMemory(self.handle, addr, arr, 16, ctypes.byref(self._got))
        return bool(ok) and self._got.value == 16


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--deg', type=float, default=180.0, help='turn this much from the current yaw')
    ap.add_argument('--ms', type=int, default=250)
    ap.add_argument('--overwrite', action='store_true', help='control: write the yaw field instead')
    ap.add_argument('--raw-input', action='store_true', help='also write man+0xE0 (source input vector)')
    args = ap.parse_args()

    pid = find_pid()
    if not pid:
        print('sekiro.exe is not running')
        return 1
    p = WProc(pid)
    r = resolve(p)
    if not r:
        print('player not resolved')
        return 1
    phys, man = r['phys'], r['man']
    if not phys or not man:
        print('physics/manipulator null')
        return 1

    yaw0 = p.f32(phys + OFF_PHYS_ROT + 4)
    print(f'yaw0 = {math.degrees(yaw0):.2f} deg  phys={phys:#x} man={man:#x}')
    target = yaw0 + math.radians(args.deg)
    tx, tz = -math.sin(target), -math.cos(target)
    print(f'target yaw = {math.degrees(target):.2f} deg  vec=({tx:.3f}, 0, {tz:.3f})')

    samples = []
    deadline = time.time() + args.ms / 1000.0
    next_log = time.time()
    n = 0
    while time.time() < deadline:
        if args.overwrite:
            p.write(phys + OFF_PHYS_ROT + 4, struct.pack('<f', target))
        else:
            p.write_f4(man + 0x10, tx, 0.0, tz, 0.0)
            p.write_f4(man + 0xC0, tx, 0.0, tz, 0.0)
            if args.raw_input:
                p.write_f4(man + 0xE0, tx, 0.0, tz, 0.0)
        n += 1
        now = time.time()
        if now >= next_log:
            y = p.f32(phys + OFF_PHYS_ROT + 4)
            pos = p.f4(phys + 0x80)
            m10 = p.read(man + 0x10, 16)
            m10v = struct.unpack('<4f', m10) if m10 else (0, 0, 0, 0)
            samples.append((now, y))
            ptxt = f'{pos[0]:8.2f},{pos[2]:8.2f}' if pos else '-'
            print(f'  yaw={math.degrees(y):8.2f}  pos=({ptxt})  m10=({m10v[0]:+.3f},{m10v[2]:+.3f})  writes={n}')
            next_log = now + 0.02

    # clear the injected vector
    if not args.overwrite:
        v = struct.pack('<4f', 0.0, 0.0, 0.0, 0.0)
        p.write(man + 0x10, v)
        p.write(man + 0xC0, v)
    if samples:
        moved = math.degrees(samples[-1][1]) - math.degrees(samples[0][1])
        print(f'delta yaw over run: {moved:+.2f} deg')
    return 0


if __name__ == '__main__':
    sys.exit(main())
