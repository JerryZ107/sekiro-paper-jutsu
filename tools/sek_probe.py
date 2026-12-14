"""Sekiro live field probe (read-only, external process).

Calibrates the in-game input / manipulator structures the facing research needs
without patching the game or the mod DLL.

Chain (static VAs for Sekiro 1.6.0.0, image base 0x140000000):

    WorldData (0x143D7A1E0)
      +0x88  -> player ChrIns
        +0x1FF8 -> module bag
             +0x18 -> ChrData module
             +0x68 -> physics module      (+0x70 rot float4, +0x80 pos float4)
             +0x80 -> input module        (+0x10, +0x18 u64 key bitfields,
                                           +0x101/+0x102 direction bytes)
        +0x58 -> manipulator             (+0x10 world move vector, +0xc0 copy,
                                          +0x300 -> ChrIns, +0x340 -> owner)

Modes:
    python sek_probe.py                 # one line per change of the key fields
    python sek_probe.py --scan          # 4-byte diff of input module + manipulator
    python sek_probe.py --raw --interval 0.02

How to calibrate: stay still, then hold W for a second, release, hold A, S, D,
then tap W once. With --scan running, the changed offsets appear with their old
and new values, which names the move-vector and key-bit fields exactly.
"""
import argparse
import ctypes
import ctypes.wintypes as wt
import struct
import sys
import time

TH32CS_SNAPPROCESS = 0x00000002
PROCESS_VM_READ = 0x0010
PROCESS_QUERY_INFORMATION = 0x0400

WORLD_DATA = 0x143D7A1E0
OFF_WORLD_PLAYER = 0x88
OFF_BAG = 0x1FF8
OFF_PHYSICS = 0x68
OFF_INPUT = 0x80
OFF_MANIPULATOR = 0x58
OFF_PHYS_ROT = 0x70
OFF_MAN_POS = 0x10
OFF_MAN_POS2 = 0xC0

k32 = ctypes.WinDLL('kernel32', use_last_error=True)
k32.OpenProcess.restype = wt.HANDLE


class PROCESSENTRY32(ctypes.Structure):
    _fields_ = [
        ('dwSize', wt.DWORD),
        ('cntUsage', wt.DWORD),
        ('th32ProcessID', wt.DWORD),
        ('th32DefaultHeapID', ctypes.c_void_p),
        ('th32ModuleID', wt.DWORD),
        ('cntThreads', wt.DWORD),
        ('th32ParentProcessID', wt.DWORD),
        ('pcPriClassBase', ctypes.c_long),
        ('dwFlags', wt.DWORD),
        ('szExeFile', ctypes.c_char * 260),
    ]


def find_pid(name='sekiro.exe'):
    snap = k32.CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
    if snap == wt.HANDLE(-1).value:
        return None
    entry = PROCESSENTRY32()
    entry.dwSize = ctypes.sizeof(PROCESSENTRY32)
    pid = None
    ok = k32.Process32First(snap, ctypes.byref(entry))
    while ok:
        if entry.szExeFile.decode('latin1').lower() == name:
            pid = entry.th32ProcessID
            break
        ok = k32.Process32Next(snap, ctypes.byref(entry))
    k32.CloseHandle(snap)
    return pid


class Proc:
    def __init__(self, pid):
        self.handle = k32.OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_INFORMATION, False, pid)
        if not self.handle:
            raise OSError(f'OpenProcess failed: {ctypes.get_last_error()}')

    def read(self, addr, size):
        if not addr:
            return None
        buf = ctypes.create_string_buffer(size)
        got = ctypes.c_size_t()
        ok = k32.ReadProcessMemory(
            self.handle, ctypes.c_void_p(addr), buf, size, ctypes.byref(got)
        )
        if not ok or got.value != size:
            return None
        return buf.raw

    def u64(self, addr):
        raw = self.read(addr, 8)
        return struct.unpack('<Q', raw)[0] if raw else None

    def f32(self, addr):
        raw = self.read(addr, 4)
        return struct.unpack('<f', raw)[0] if raw else None

    def f4(self, addr):
        raw = self.read(addr, 16)
        return struct.unpack('<4f', raw) if raw else None

    def u32s(self, addr, count):
        raw = self.read(addr, 4 * count)
        if not raw:
            return None
        return struct.unpack(f'<{count}I', raw)


def resolve(p):
    world = p.u64(WORLD_DATA)
    if not world:
        return None
    player = p.u64(world + OFF_WORLD_PLAYER)
    if not player:
        return None
    bag = p.u64(player + OFF_BAG)
    physics = p.u64(bag + OFF_PHYSICS) if bag else None
    input_mod = p.u64(bag + OFF_INPUT) if bag else None
    manip = p.u64(player + OFF_MANIPULATOR)
    return {
        'world': world,
        'player': player,
        'bag': bag,
        'phys': physics,
        'input': input_mod,
        'man': manip,
    }


def summary(p, r):
    s = {
        'player': r['player'],
        'bag': r['bag'],
        'input': r['input'],
        'man': r['man'],
    }
    if r['input']:
        s['act_lo'] = p.u64(r['input'] + 0x10)
        s['act_hi'] = p.u64(r['input'] + 0x18)
        raw = p.read(r['input'] + 0x100, 8)
        s['b100'] = raw.hex() if raw else '-'
    if r['man']:
        s['man_vt'] = p.u64(r['man'])
        s['man10'] = p.f4(r['man'] + OFF_MAN_POS)
        s['man_c0'] = p.f4(r['man'] + OFF_MAN_POS2)
    if r['phys']:
        rot = p.f4(r['phys'] + OFF_PHYS_ROT)
        s['yaw'] = rot[1]
        pos = p.f4(r['phys'] + 0x80)
        s['pos'] = pos
    return s


def fmt_line(s, p):
    yaw = s.get('yaw')
    des = lambda r: tuple(round(v, 3) for v in r) if r else '-'
    return ' '.join([
        f"act={s.get('act_lo', 0):#018x}",
        f"actb={s.get('act_hi', 0):#018x}",
        f"b100={s.get('b100', '-')}",
        f"yaw={yaw * 57.29578:8.2f}" if yaw is not None else 'yaw=    n/a',
        f"pos={des(s.get('pos'))}",
        f"m10={des(s.get('man10'))}",
        f"mc0={des(s.get('man_c0'))}",
        f"mvt={s.get('man_vt', 0):#x}",
    ])


def scan_block(p, base, size, label, prev, out):
    now = p.u32s(base, size // 4)
    if not now:
        return prev
    if prev is None:
        return now
    for i, (a, b) in enumerate(zip(prev, now)):
        if a != b:
            fa = struct.unpack('<f', struct.pack('<I', a))[0]
            fb = struct.unpack('<f', struct.pack('<I', b))[0]
            out.append(f'  {label}+{i * 4:#05x}: {a:#010x}->{b:#010x}  ({fa:+.4f}->{fb:+.4f})')
    return now


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--raw', action='store_true', help='print every sample')
    ap.add_argument('--scan', action='store_true', help='diff input module and manipulator memory')
    ap.add_argument('--interval', type=float, default=0.05)
    ap.add_argument('--seconds', type=float, default=180.0)
    args = ap.parse_args()

    pid = find_pid()
    if not pid:
        print('sekiro.exe is not running. Start the game and rerun.')
        return 1
    p = Proc(pid)
    print(f'pid={pid}')
    r = resolve(p)
    if not r:
        print('world/player not resolved yet (still loading?)')
    else:
        print(
            f"world={r['world']:#x} player={r['player']:#x} bag={r['bag']:#x} "
            f"input={r['input'] or 0:#x} manip={r['man'] or 0:#x}"
        )
    last = None
    in_prev = man_prev = None
    t_end = time.time() + args.seconds
    while time.time() < t_end:
        r = resolve(p)
        if not r:
            time.sleep(args.interval)
            continue
        s = summary(p, r)
        line = fmt_line(s, p)
        if args.raw or line != last:
            print(time.strftime('%H:%M:%S'), line, flush=True)
            last = line
        if args.scan:
            out = []
            if r['input']:
                in_prev = scan_block(p, r['input'], 0x140, 'input', in_prev, out)
            if r['man']:
                man_prev = scan_block(p, r['man'], 0x100, 'man', man_prev, out)
            if out:
                print(f'--- {time.strftime("%H:%M:%S")} changed:')
                print('\n'.join(out[:40]), flush=True)
        time.sleep(args.interval)
    return 0


if __name__ == '__main__':
    sys.exit(main())
