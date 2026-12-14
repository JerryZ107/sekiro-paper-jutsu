"""Sekiro turn-interface probe (external process; read-only by default).

Purpose: settle the questions the static analysis could not, on a live game.

Chains (Sekiro 1.6.0.0, image base 0x140000000):

    WorldData (0x143D7A1E0)
      +0x88  -> player ChrIns
        +0x1FF8 -> module bag
              +0x68 -> physics module   (+0x70 rot float4, +0x80 pos float4)
        +0x50 -> ChrCtrl
              +0x250 -> BehaviorTurn*
                       +0x28 f32  turn rate deg/s   (720 by default)
                       +0x2C f32  turn-animation share (-1 = off)
                       +0x60 f4   force-turn target world point
                       +0x75 u8   Request Force Turn
        +0x58 -> PadManipulator
              +0x10 f4  move vector (what CalcMoveVector writes)
              +0xC0 f4  copy of +0x10
              +0x380 f4 this tick's move intent
              +0x390 f4 copy of +0x380

Modes
-----
    python sek_turn_probe.py --watch
        Print the four move-intent slots, the facing yaw and the BehaviorTurn
        block ~20x/second.  Tap W once and watch which pair changes first: that
        is the field the engine actually consumes this tick.

    python sek_turn_probe.py --watch --diff
        Additionally print a per-sample 4-byte diff of the manipulator, so a
        field that only moves for one frame cannot be missed.

    python sek_turn_probe.py --tap90 [--frames 2]
        EXPERIMENT: write "90 degrees left of the current facing" into
        +0x380/+0x390 for N samples, then zero them, and log the yaw every
        sample.  This is the external equivalent of tapping a direction key.
        If the yaw moves, the field is a usable input; if the character only
        walks sideways, the consumer compares something else.

    python sek_turn_probe.py --force [--frames 30]
        EXPERIMENT: write a target point 1 m along the camera-agnostic "current
        facing + 90 deg" and raise BehaviorTurn+0x75 every sample.  Watch
        whether the yaw moves and whether a turn animation plays.
"""
import argparse
import datetime
import ctypes
import ctypes.wintypes as wt
import math
import struct
import sys
import time

TH32CS_SNAPPROCESS = 0x00000002
PROCESS_VM_READ = 0x0010
PROCESS_VM_WRITE = 0x0020
PROCESS_VM_OPERATION = 0x0008
PROCESS_QUERY_INFORMATION = 0x0400

WORLD_DATA = 0x143D7A1E0
OFF_PLAYER = 0x88
OFF_BAG = 0x1FF8
OFF_PHYSICS = 0x68
OFF_CHR_CTRL = 0x50
OFF_MANIPULATOR = 0x58

OFF_PHYS_ROT = 0x70
OFF_PHYS_POS = 0x80
OFF_MAN_MOVE = 0x10
OFF_MAN_MOVE2 = 0xC0
OFF_MAN_INTENT = 0x380
OFF_MAN_INTENT2 = 0x390

OFF_BT = 0x250
OFF_BT_RATE = 0x28
OFF_BT_ANIM = 0x2C
OFF_BT_POINT = 0x60
OFF_BT_FORCE = 0x75

k32 = ctypes.WinDLL('kernel32', use_last_error=True)
k32.OpenProcess.restype = wt.HANDLE


class PROCESSENTRY32(ctypes.Structure):
    _fields_ = [
        ('dwSize', wt.DWORD), ('cntUsage', wt.DWORD), ('th32ProcessID', wt.DWORD),
        ('th32DefaultHeapID', ctypes.c_void_p), ('th32ModuleID', wt.DWORD),
        ('cntThreads', wt.DWORD), ('th32ParentProcessID', wt.DWORD),
        ('pcPriClassBase', ctypes.c_long), ('dwFlags', wt.DWORD),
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
    def __init__(self, pid, write=False):
        rights = PROCESS_VM_READ | PROCESS_QUERY_INFORMATION
        if write:
            rights |= PROCESS_VM_WRITE | PROCESS_VM_OPERATION
        self.handle = k32.OpenProcess(rights, False, pid)
        if not self.handle:
            raise OSError(f'OpenProcess failed: {ctypes.get_last_error()}')

    def read(self, addr, size):
        if not addr:
            return None
        buf = ctypes.create_string_buffer(size)
        got = ctypes.c_size_t()
        ok = k32.ReadProcessMemory(self.handle, ctypes.c_void_p(addr), buf, size, ctypes.byref(got))
        return buf.raw if ok and got.value == size else None

    def write(self, addr, data):
        buf = ctypes.create_string_buffer(bytes(data), len(data))
        put = ctypes.c_size_t()
        ok = k32.WriteProcessMemory(
            self.handle, ctypes.c_void_p(addr), buf, len(data), ctypes.byref(put)
        )
        return bool(ok) and put.value == len(data)

    def u64(self, addr):
        raw = self.read(addr, 8)
        return struct.unpack('<Q', raw)[0] if raw else None

    def u8(self, addr):
        raw = self.read(addr, 1)
        return struct.unpack('<B', raw)[0] if raw else None

    def u32(self, addr):
        raw = self.read(addr, 4)
        return struct.unpack('<I', raw)[0] if raw else None

    def f32(self, addr):
        raw = self.read(addr, 4)
        return struct.unpack('<f', raw)[0] if raw else None

    def f4(self, addr):
        raw = self.read(addr, 16)
        return struct.unpack('<4f', raw) if raw else None


def resolve(p):
    world = p.u64(WORLD_DATA)
    if not world:
        return None
    player = p.u64(world + OFF_PLAYER)
    if not player:
        return None
    bag = p.u64(player + OFF_BAG)
    return {
        'player': player,
        'phys': p.u64(bag + OFF_PHYSICS) if bag else None,
        'ctrl': p.u64(player + OFF_CHR_CTRL),
        'man': p.u64(player + OFF_MANIPULATOR),
    }


def behavior_turn(p, ctrl):
    if not ctrl:
        return None
    return p.u64(ctrl + OFF_BT)


def des(v, n=3):
    return '(' + ', '.join(f'{x:+.{n}f}' for x in v) + ')' if v else '-'


def watch_line(p, r):
    yaw = p.f32(r['phys'] + OFF_PHYS_ROT + 4) if r['phys'] else None
    man = r['man']
    fields = [p.f4(man + o) if man else None
              for o in (OFF_MAN_MOVE, OFF_MAN_MOVE2, OFF_MAN_INTENT, OFF_MAN_INTENT2)]
    bt = behavior_turn(p, r['ctrl'])
    rate = p.f32(bt + OFF_BT_RATE) if bt else None
    anim = p.f32(bt + OFF_BT_ANIM) if bt else None
    force = p.u8(bt + OFF_BT_FORCE) if bt else None
    point = p.f4(bt + OFF_BT_POINT) if bt else None
    return ' '.join([
        f'yaw={math.degrees(yaw):8.2f}' if yaw is not None else 'yaw=   n/a',
        f'm10={des(fields[0])}',
        f'mc0={des(fields[1])}',
        f'm380={des(fields[2])}',
        f'm390={des(fields[3])}',
        f'bt={bt or 0:#x}',
        f'rate={rate:.1f}' if rate is not None else 'rate=n/a',
        f'anim={anim:+.2f}' if anim is not None else 'anim=n/a',
        f'force={force}' if force is not None else 'force=n/a',
        f'pt={des(point)}',
    ])


def dir_from_yaw(yaw):
    """World move vector that makes the engine face `yaw` (yaw = atan2(-x,-z))."""
    return (-math.sin(yaw), 0.0, -math.cos(yaw), 0.0)


def do_tap(p, r, degrees, frames, interval):
    man = r['man']
    if not man or not r['phys']:
        print('manipulator/physics not resolved')
        return
    yaw = p.f32(r['phys'] + OFF_PHYS_ROT + 4)
    target = yaw + math.radians(degrees)
    vec = dir_from_yaw(target)
    print(f'tap: yaw {math.degrees(yaw):.2f} -> {math.degrees(target):.2f} deg, '
          f'vec=({vec[0]:+.3f}, {vec[2]:+.3f}), frames={frames}')
    data = struct.pack('<4f', *vec)
    zero = struct.pack('<4f', 0.0, 0.0, 0.0, 0.0)
    for i in range(frames):
        ok1 = p.write(man + OFF_MAN_INTENT, data)
        ok2 = p.write(man + OFF_MAN_INTENT2, data)
        print(f'  frame {i}: write={ok1}/{ok2} yaw={math.degrees(p.f32(r["phys"] + OFF_PHYS_ROT + 4)):.2f} '
              f'm380={des(p.f4(man + OFF_MAN_INTENT))} '
              f'pos={des(p.f4(r["phys"] + OFF_PHYS_POS), 2)}')
        time.sleep(interval)
    p.write(man + OFF_MAN_INTENT, zero)
    p.write(man + OFF_MAN_INTENT2, zero)
    for i in range(20):
        yaw_now = p.f32(r['phys'] + OFF_PHYS_ROT + 4)
        print(f'  after {i:2d}: yaw={math.degrees(yaw_now):.2f} '
              f'err={math.degrees(yaw_now - target):+.2f} '
              f'pos={des(p.f4(r["phys"] + OFF_PHYS_POS), 2)}')
        time.sleep(interval)


def do_force(p, r, degrees, frames, interval):
    bt = behavior_turn(p, r['ctrl'])
    if not bt:
        print('BehaviorTurn not resolved (ChrCtrl+0x250 is null)')
        return
    yaw = p.f32(r['phys'] + OFF_PHYS_ROT + 4)
    target_yaw = yaw + math.radians(degrees)
    pos = p.f4(r['phys'] + OFF_PHYS_POS)
    point = struct.pack('<4f',
                        pos[0] - math.sin(target_yaw),
                        pos[1],
                        pos[2] - math.cos(target_yaw),
                        0.0)
    print(f'force: bt={bt:#x} yaw {math.degrees(yaw):.2f} -> {math.degrees(target_yaw):.2f} deg, '
          f'point=({pos[0]:.2f}, {pos[2]:.2f})+1m')
    for i in range(frames):
        p.write(bt + OFF_BT_POINT, point)
        p.write(bt + OFF_BT_FORCE, b'\x01')
        yaw_now = p.f32(r['phys'] + OFF_PHYS_ROT + 4)
        print(f'  frame {i:2d}: yaw={math.degrees(yaw_now):8.2f} '
              f'err={math.degrees(yaw_now - target_yaw):+7.2f} '
              f'force={p.u8(bt + OFF_BT_FORCE)} '
              f'rate={p.f32(bt + OFF_BT_RATE):.1f} '
              f'anim={p.f32(bt + OFF_BT_ANIM):+.2f}')
        time.sleep(interval)


def do_anim(p, r, share, seconds, interval):
    """Keep BehaviorTurn+0x2C at `share` so the turn state machine animates.

    -1 (the engine default) means "turn without playing the turn animation".
    Writing a value in 0..=1 here is the cheapest possible test of whether that
    field is what suppresses the animation.
    """
    bt = behavior_turn(p, r['ctrl'])
    if not bt:
        print('BehaviorTurn not resolved (ChrCtrl+0x250 is null)')
        return
    data = struct.pack('<f', share)
    print(f'anim: bt={bt:#x} holding +0x2C = {share} for {seconds:.0f}s '
          f'(tap W/A/S/D in game and watch the body)')
    t_end = time.time() + seconds
    last = None
    while time.time() < t_end:
        ok = p.write(bt + OFF_BT_ANIM, data)
        now = p.f32(bt + OFF_BT_ANIM)
        yaw = p.f32(r['phys'] + OFF_PHYS_ROT + 4) if r['phys'] else None
        line = f'  anim={now:+.2f} write={ok} yaw={math.degrees(yaw):8.2f}' if yaw is not None else ''
        if line != last:
            print(datetime.datetime.now().strftime('%H:%M:%S.%f')[:-3], line, flush=True)
            last = line
        time.sleep(interval)


def anim_snapshot(p, r):
    """Candidate "current animation id" slots, read from the module registry."""
    bag = p.u64(r['player'] + OFF_BAG) if r.get('player') else None
    if not bag:
        return None
    out = {}
    for slot, fwd in ((0x10, 0x20), (0x10, 0x24), (0x18, 0x20), (0x28, 0x20), (0x88, 0x90)):
        module = p.u64(bag + slot)
        if not module:
            continue
        value = p.u32(module + fwd)
        if value is not None:
            out[f'bag{slot:02x}+{fwd:02x}'] = value
    return out


def do_animwatch(p, r, seconds, interval):
    """Print a line whenever any watched animation id changes.

    This is how the vanilla turn animation is identified: tap W/A/S/D once and
    the ids that appear for the duration of the turn are the turn animations.
    """
    print('animwatch: tap W/A/S/D one at a time; a line appears on every id change')
    t_end = time.time() + seconds
    last = None
    while time.time() < t_end:
        r = resolve(p)
        if not r:
            time.sleep(interval)
            continue
        snap = anim_snapshot(p, r)
        if snap and snap != last:
            if last:
                changed = {k: (last.get(k), v) for k, v in snap.items() if last.get(k) != v}
            else:
                changed = {k: (None, v) for k, v in snap.items()}
            yaw = p.f32(r['phys'] + OFF_PHYS_ROT + 4) if r['phys'] else None
            parts = ' '.join(f'{k}:{a}->{b}' for k, (a, b) in sorted(changed.items()))
            ts = datetime.datetime.now().strftime('%H:%M:%S.%f')[:-3]
            yaw_s = f'{math.degrees(yaw):8.2f}' if yaw is not None else 'n/a'
            print(f'{ts} yaw={yaw_s}  {parts}', flush=True)
            last = snap
        time.sleep(interval)


def do_jumpdump(p, r, seconds, interval, threshold=25.0, span=0x100):
    """Let the fields name themselves.

    A tap-turn shows up as a large, instantaneous yaw step. Sampling the module
    registry right before and right after that step reveals exactly which words
    the engine changed for the turn — no guessing about which slot holds the
    animation id.

    Only changes are printed, so the output is one block per turn.
    """
    print(f'jumpdump: tap A/D/S one at a time; a block appears on each yaw jump > {threshold:.0f} deg')
    last_yaw = None
    last = {}
    t_end = time.time() + seconds
    while time.time() < t_end:
        r = resolve(p)
        if not r or not r['phys'] or not r['player']:
            time.sleep(interval)
            continue
        bag = p.u64(r['player'] + OFF_BAG)
        if not bag:
            time.sleep(interval)
            continue
        snap = {}
        for slot in (0x10, 0x18, 0x28):
            module = p.u64(bag + slot)
            if not module:
                continue
            raw = p.read(module, span)
            if not raw:
                continue
            for i in range(0, span - 3, 4):
                snap[(slot, i)] = struct.unpack_from('<I', raw, i)[0]
        yaw = p.f32(r['phys'] + OFF_PHYS_ROT + 4)
        if last_yaw is not None and last:
            step = math.degrees(yaw - last_yaw)
            if abs(step) > threshold:
                ts = datetime.datetime.now().strftime('%H:%M:%S.%f')[:-3]
                print(f'{ts}  yaw {math.degrees(last_yaw):8.2f} -> {math.degrees(yaw):8.2f} '
                      f'(step {step:+.1f})', flush=True)
                for key in sorted(snap):
                    before = last.get(key)
                    after = snap[key]
                    if before == after:
                        continue
                    slot, off = key
                    fb = struct.unpack('<f', struct.pack('<I', before))[0] if before is not None else 0.0
                    fa = struct.unpack('<f', struct.pack('<I', after))[0]
                    print(f'      bag{slot:02x}+{off:#04x}: {before} -> {after}'
                          f'   (f: {fb:+.3f} -> {fa:+.3f})', flush=True)
                print('', flush=True)
        last_yaw = yaw
        last = snap
        time.sleep(interval)


def dump_timeact_ring(p, module, before, after, step):
    """Print the whole 10-entry TimeAct ring.

    Layout (from the disassembly of RequestTimeAct, 0x140B5C580):
        module+0xE8  write index        module+0xEC  tail
        module+0xF0  head               module+0xF8  current TimeAct id
        module+0x20 + i*0x14 -> { id(u32), a(f32), b(f32), c(f32), extra(u32) }

    One direction-key tap issues *two* requests (a turn and a move), so the two
    entries that share a timestamp are the pair we have been trying to separate.
    """
    raw = p.read(module + 0x20, 0xC8)
    if not raw:
        return
    write_idx = p.u32(module + 0xE8)
    tail = p.u32(module + 0xEC)
    head = p.u32(module + 0xF0)
    current = p.u32(module + 0xF8)
    ts = datetime.datetime.now().strftime('%H:%M:%S.%f')[:-3]
    print(f'{ts}  yaw {math.degrees(before):8.2f} -> {math.degrees(after):8.2f} '
          f'(step {step:+.1f})  w={write_idx} tail={tail} head={head} cur={current}',
          flush=True)
    for i in range(10):
        ident, a, b, c, extra = struct.unpack_from('<IfffI', raw, i * 0x14)
        if ident == 0:
            continue
        mark = ' <== next write' if i == write_idx else ''
        print(f'      [{i}] id={ident:6d}  a={a:+.4f}  b={b:+.4f}  c={c:+.4f}  extra={extra}{mark}',
              flush=True)
    print('', flush=True)


def do_ringdump(p, r, seconds, interval, threshold=25.0):
    """Watch the facing and dump the entire TimeAct ring whenever it jumps."""
    print(f'ringdump: tap W/A/S/D one at a time; full ring dumped on yaw jump > {threshold:.0f} deg')
    last_yaw = None
    t_end = time.time() + seconds
    while time.time() < t_end:
        r = resolve(p)
        if not r or not r.get('phys') or not r.get('player'):
            time.sleep(interval)
            continue
        bag = p.u64(r['player'] + OFF_BAG)
        module = p.u64(bag + 0x10) if bag else None
        if not module:
            time.sleep(interval)
            continue
        yaw = p.f32(r['phys'] + OFF_PHYS_ROT + 4)
        if yaw is None:
            time.sleep(interval)
            continue
        if last_yaw is not None:
            step = math.degrees(yaw - last_yaw)
            if abs(step) > threshold:
                dump_timeact_ring(p, module, last_yaw, yaw, step)
        last_yaw = yaw
        time.sleep(interval)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--watch', action='store_true')
    ap.add_argument('--diff', action='store_true', help='per-sample u32 diff of the manipulator')
    ap.add_argument('--animwatch', action='store_true', help='log animation id changes')
    ap.add_argument('--jumpdump', action='store_true', help='diff the module registry around each yaw jump')
    ap.add_argument('--ringdump', action='store_true', help='dump the whole TimeAct ring on each yaw jump')
    ap.add_argument('--threshold', type=float, default=25.0, help='yaw step in degrees for --jumpdump')
    ap.add_argument('--tap90', action='store_true', help='external write of +0x380/+0x390')
    ap.add_argument('--force', action='store_true', help='BehaviorTurn forced turn')
    ap.add_argument('--anim', action='store_true', help='hold BehaviorTurn+0x2C (turn animation share)')
    ap.add_argument('--share', type=float, default=1.0, help='value for --anim')
    ap.add_argument('--degrees', type=float, default=90.0)
    ap.add_argument('--frames', type=int, default=2)
    ap.add_argument('--interval', type=float, default=0.02)
    ap.add_argument('--seconds', type=float, default=120.0)
    args = ap.parse_args()

    pid = find_pid()
    if not pid:
        print('sekiro.exe is not running.')
        return 1
    write = args.tap90 or args.force or args.anim
    p = Proc(pid, write=write)
    print(f'pid={pid} write={write}')

    # The player object only exists once a save is loaded, so wait for it
    # instead of bailing out on the main menu.
    deadline = time.time() + args.seconds
    r = None
    while time.time() < deadline:
        r = resolve(p)
        if r:
            break
        print('waiting for player object (still loading?)', flush=True)
        time.sleep(2.0)
    if not r:
        print('player never resolved')
        return 1
    print(f"player={r['player']:#x} phys={r['phys'] or 0:#x} "
          f"ctrl={r['ctrl'] or 0:#x} man={r['man'] or 0:#x}")

    if args.animwatch:
        do_animwatch(p, r, args.seconds, args.interval)
        return 0
    if args.jumpdump:
        do_jumpdump(p, r, args.seconds, args.interval, args.threshold)
        return 0
    if args.ringdump:
        do_ringdump(p, r, args.seconds, args.interval, args.threshold)
        return 0
    if args.tap90:
        do_tap(p, r, args.degrees, args.frames, args.interval)
        return 0
    if args.force:
        do_force(p, r, args.degrees, max(args.frames, 30), args.interval)
        return 0
    if args.anim:
        do_anim(p, r, args.share, args.seconds, args.interval)
        return 0

    last = None
    prev = None
    t_end = time.time() + args.seconds
    while time.time() < t_end:
        r = resolve(p)
        if not r:
            time.sleep(args.interval)
            continue
        line = watch_line(p, r)
        if line != last:
            print(datetime.datetime.now().strftime('%H:%M:%S.%f')[:-3], line, flush=True)
            last = line
        if args.diff and r['man']:
            now = p.read(r['man'] + 0x300, 0x100)
            if now and prev and now != prev:
                for i in range(0, len(prev) - 3, 4):
                    if prev[i:i + 4] != now[i:i + 4]:
                        a = struct.unpack('<f', prev[i:i + 4])[0]
                        b = struct.unpack('<f', now[i:i + 4])[0]
                        # +0.0 vs -0.0 is a bit-level change with no meaning
                        if a == b:
                            continue
                        print(f'    man+{0x300 + i:#05x}: {a:+.4f} -> {b:+.4f}')
            prev = now
        time.sleep(args.interval)
    return 0


if __name__ == '__main__':
    sys.exit(main())
