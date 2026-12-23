"""Sekiro step(侧步/垫步) animation probe (external, read-only).

Purpose: settle which TimeAct / animation id the player plays when doing a
ground STEP (side-step / lunge), so we stop guessing which clip to replace.

Unlike turn (yaw jump), a step is mostly a lateral *position* change, so this
probe triggers a full TimeAct-ring dump on a position jump, and also prints the
live current TimeAct id + position every sample.

Usage:
    python step_probe.py --watch            # continuous: pos/yaw/cur-id every sample
    python step_probe.py --stepdump         # dump full TimeAct ring on lateral pos jump

Reads (Sekiro 1.6.0.0, image base 0x140000000):
    WorldData 0x143D7A1E0 +0x88 -> player
        +0x1FF8 -> bag ; bag+0x10 -> SprjChrTimeActModule ; bag+0x68 -> physics
    physics +0x70 rot float4 (yaw = +4) ; +0x80 pos float4
    timeact module +0xF8 current id ; +0x20.. ring (10 x 0x14) ; +0xE8 widx
"""
import argparse
import ctypes
import ctypes.wintypes as wt
import datetime
import struct
import sys
import time

sys.path.insert(0, r"D:\game\mod\sekiro-bi-fork\tools")
from sek_turn_probe import Proc, find_pid, resolve  # noqa: E402

WORLD_DATA = 0x143D7A1E0
OFF_PLAYER = 0x88
OFF_BAG = 0x1FF8
OFF_TIMEACT = 0x10
OFF_PHYS = 0x68
OFF_ROT = 0x70
OFF_POS = 0x80
TA_CUR = 0xF8
TA_RING = 0x20
TA_WIDX = 0xE8


def f2(v):
    return ('%+8.3f %+8.3f' % (v[0], v[2])) if v else '       n/a    n/a'


def cur_timeact(p, r):
    bag = p.u64(r['player'] + OFF_BAG)
    if not bag:
        return None
    mod = p.u64(bag + OFF_TIMEACT)
    if not mod:
        return None
    return mod


def ring_line(p, mod):
    raw = p.read(mod + TA_RING, 0xC8)
    if not raw:
        return ''
    w = p.u32(mod + TA_WIDX)
    out = []
    for i in range(10):
        ident, a, b, c, extra = struct.unpack_from('<IfffI', raw, i * 0x14)
        if ident == 0:
            continue
        mark = ' <==w' if i == w else ''
        out.append('[%d]id=%d c=%.3f%s' % (i, ident, c, mark))
    return ' '.join(out)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--watch', action='store_true')
    ap.add_argument('--stepdump', action='store_true')
    ap.add_argument('--interval', type=float, default=0.04)
    ap.add_argument('--seconds', type=float, default=120.0)
    ap.add_argument('--posjump', type=float, default=0.35, help='lateral pos jump to dump ring')
    args = ap.parse_args()

    pid = find_pid()
    if not pid:
        print('sekiro.exe is not running.')
        return 1
    p = Proc(pid, write=False)
    print('pid=%d watch' % pid, flush=True)

    deadline = time.time() + args.seconds
    r = None
    while time.time() < deadline:
        r = resolve(p)
        if r:
            break
        print('waiting for player object (loading?)', flush=True)
        time.sleep(1.0)
    if not r:
        print('player never resolved')
        return 1
    print('player=%#x phys=%#x' % (r['player'], r['phys'] or 0), flush=True)

    last_pos = None
    last = None
    t_end = time.time() + args.seconds
    while time.time() < t_end:
        r = resolve(p)
        if not r or not r['phys']:
            time.sleep(args.interval)
            continue
        pos = p.f4(r['phys'] + OFF_POS)
        yawr = p.f32(r['phys'] + OFF_ROT + 4)
        mod = cur_timeact(p, r)
        cur = p.u32(mod + TA_CUR) if mod else None
        ts = datetime.datetime.now().strftime('%H:%M:%S.%f')[:-3]

        jumped = False
        if args.stepdump and last_pos and pos:
            dx = pos[0] - last_pos[0]
            dz = pos[2] - last_pos[2]
            if (abs(dx) + abs(dz)) > args.posjump:
                jumped = True
                print('%s STEP dx=%+.3f dz=%+.3f cur=%s  %s' % (ts, dx, dz, cur, ring_line(p, mod)), flush=True)

        if args.watch:
            line = '%s pos=(%s) yaw=%7.2f cur=%s' % (ts, f2(pos), yawr or 0, cur)
            if line != last:
                print(line, flush=True)
                last = line
        last_pos = pos
        time.sleep(args.interval)
    return 0


if __name__ == '__main__':
    sys.exit(main())
