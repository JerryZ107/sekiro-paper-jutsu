"""Sekiro external write experiments (needs the game running).

Only for calibration on a single-player session. Writes are re-applied at a
high rate for `--ms` milliseconds so that a per-frame engine rewrite of the
field does not cancel them.

Examples:
    # hold one key bit for 120 ms (mask discovered with sek_probe.py --scan)
    python sek_inject.py --mask 0x0000000000000000 --ms 120

    # push a world-space move vector into the manipulator for 200 ms
    python sek_inject.py --move 0.0 -1.0 --ms 200

    # sanity check: write the yaw field directly
    python sek_inject.py --yawdeg 90 --ms 100

    # just read the structures once
    python sek_inject.py --show
"""
import argparse
import ctypes
import ctypes.wintypes as wt
import math
import struct
import sys
import time

from sek_probe import (
    OFF_BAG,
    OFF_INPUT,
    OFF_MANIPULATOR,
    OFF_PHYSICS,
    OFF_PHYS_ROT,
    OFF_WORLD_PLAYER,
    WORLD_DATA,
    Proc,
    find_pid,
    resolve,
)

PROCESS_VM_WRITE = 0x0020
PROCESS_VM_OPERATION = 0x0008

k32 = ctypes.WinDLL('kernel32', use_last_error=True)
k32.OpenProcess.restype = wt.HANDLE


class WProc(Proc):
    def __init__(self, pid):
        self.handle = k32.OpenProcess(0x0010 | 0x0400 | PROCESS_VM_WRITE | PROCESS_VM_OPERATION,
                                      False, pid)
        if not self.handle:
            raise OSError(f'OpenProcess failed: {ctypes.get_last_error()}')

    def write(self, addr, data):
        buf = ctypes.create_string_buffer(data, len(data))
        got = ctypes.c_size_t()
        ok = k32.WriteProcessMemory(self.handle, ctypes.c_void_p(addr), buf, len(data),
                                    ctypes.byref(got))
        return bool(ok) and got.value == len(data)

    def write_u64(self, addr, value):
        return self.write(addr, struct.pack('<Q', value))

    def write_f4(self, addr, v):
        return self.write(addr, struct.pack('<4f', *v))

    def write_f32(self, addr, v):
        return self.write(addr, struct.pack('<f', v))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--show', action='store_true')
    ap.add_argument('--mask', type=lambda s: int(s, 0), help='key bitmask OR-ed into input+0x10')
    ap.add_argument('--or-bit', type=lambda s: int(s, 0), help='single bit index to set')
    ap.add_argument('--move', type=float, nargs=2, metavar=('X', 'Z'),
                    help='world-space move vector written to manipulator+0x10 and +0xc0')
    ap.add_argument('--yawdeg', type=float, help='write physics rot[1] (deg)')
    ap.add_argument('--ms', type=int, default=120)
    ap.add_argument('--hz', type=float, default=400.0)
    args = ap.parse_args()

    pid = find_pid()
    if not pid:
        print('sekiro.exe is not running.')
        return 1
    p = WProc(pid)
    r = resolve(p)
    if not r:
        print('player not resolved (in menus / loading?)')
        return 1
    print(f"world={r['world']:#x} player={r['player']:#x} input={r['input'] or 0:#x} "
          f"man={r['man'] or 0:#x} phys={r['phys'] or 0:#x}")

    if args.show:
        for name, base in (('input', r['input']), ('man', r['man']), ('phys', r['phys'])):
            if not base:
                print(f'{name}: null')
                continue
            raw = p.read(base, 0x60)
            if raw:
                print(f'{name} {base:#x}:')
                for i in range(0, len(raw), 16):
                    print(f'  +{i:#04x}  {raw[i:i + 16].hex(" ")}')
        return 0

    loop_hz = max(args.hz, 20.0)
    deadline = time.time() + args.ms / 1000.0
    applied = 0
    mask = None
    if args.mask is not None:
        mask = args.mask
    elif args.or_bit is not None:
        mask = 1 << args.or_bit

    while time.time() < deadline:
        if mask is not None and r['input']:
            cur = p.u64(r['input'] + 0x10) or 0
            p.write_u64(r['input'] + 0x10, cur | mask)
            applied += 1
        if args.move is not None and r['man']:
            x, z = args.move
            v = (x, 0.0, z, 0.0)
            p.write_f4(r['man'] + 0x10, v)
            p.write_f4(r['man'] + 0xC0, v)
            applied += 1
        if args.yawdeg is not None and r['phys']:
            p.write_f32(r['phys'] + OFF_PHYS_ROT + 4, math.radians(args.yawdeg))
            applied += 1
        time.sleep(1.0 / loop_hz)
    print(f'applied {applied} writes over {args.ms} ms')

    # release: clear the injected bits
    if mask is not None and r['input']:
        cur = p.u64(r['input'] + 0x10) or 0
        p.write_u64(r['input'] + 0x10, cur & ~mask)
        print('bits cleared')
    return 0


if __name__ == '__main__':
    sys.exit(main())
