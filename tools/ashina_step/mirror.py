"""Mirror the pinned Ashina 1.1 clip directly in its compressed spline representation."""
from hashlib import sha256
from pathlib import Path
from struct import iter_unpack, pack_into, unpack_from
import sys

DONOR = "4cd57d5fce1c2e30ff768f50c0b80348203bfcc0c668d1b4fe27cbfc0816b424"
N = 146


def opposite(name):
    for a, b in (("L", "R"), ("R", "L")):
        if name.startswith(a + "_"):
            return b + name[1:]
        if name.endswith("_" + a):
            return name[:-1] + b
    return name


# Local reflection planes from the Sekiro Master skeleton's bind pose.
# World X is lateral; most limb bones use local Y for the same plane.
def axis(i):
    if i < 0 or i in (7, 46, 47, 77, 141, 144, 145) or 82 <= i <= 112:
        return 0
    if i in (0, 23, 38, 40, 41, 73, 76, 137, 140):
        return 2
    return 1


def permutation(parent, child):
    # S_parent R S_child = (-S_parent) R (-S_child)^-1. Each -S is a
    # half-turn about a basis axis, so xyzw only permute and change signs.
    x, y, z, w = ((4, -3, 2, -1), (3, 4, -1, -2), (-2, 1, 4, -3))[parent]
    return ((-w, -z, y, x), (z, -w, -x, y), (-y, x, -w, z))[child]


def flip_quat(data, pos, order):
    # Havok THREECOMP40: three biased 12-bit fields plus omitted index/sign.
    bits = int.from_bytes(data[pos:pos + 5], "little")
    missing = (bits >> 36) & 3
    values = [((bits >> k) & 4095) - 2047 for k in (0, 12, 24)]
    values.insert(missing, None)
    out = bits & (1 << 39)
    shift = 0
    for i, src in enumerate(order):
        v = values[abs(src) - 1]
        if v is None:
            out |= (i << 36) | ((((bits >> 38) & 1) ^ (src < 0)) << 38)
        else:
            code = 2047 + (-v if src < 0 else v)
            if not 0 <= code < 4096:
                raise ValueError("Quaternion outside symmetric range")
            out |= code << shift
            shift += 12
    data[pos:pos + 5] = out.to_bytes(5, "little")


def knots(data, pos):
    last, degree = unpack_from("<HB", data, pos)
    return last + 1, pos + 3 + last + degree + 2


def align(pos):
    return (pos + 3) & ~3


def mirror_tracks(data, parents, names):
    pos = 4 * N
    parts = [None] * N
    for i, name in enumerate(names):
        start = pos
        mask = data[i*4:i*4+4]
        quant, translation, rotation, scale = mask
        if quant != 0x45 or scale:
            raise ValueError("Expected 16-bit positions, THREECOMP40 and unit scales")
        # These unpaired rigid attachments stay on their original mounts.
        fixed = name in ("Sheath", "LargeSheath", "B_Wepon_Case")
        lateral = axis(parents[i]) if not fixed else -1
        order = permutation(lateral, axis(i)) if not fixed else (1, 2, 3, 4)
        dynamic = [a for a in range(3) if translation & (16 << a)]
        count = 0
        if dynamic:
            count, pos = knots(data, pos)
            pos = align(pos)
        for a in range(3):
            if a in dynamic:
                if a == lateral:
                    lo, hi = unpack_from("<ff", data, pos)
                    pack_into("<ff", data, pos, -hi, -lo)
                pos += 8
            elif translation & (1 << a):
                if a == lateral:
                    data[pos + 3] ^= 128
                pos += 4
        if lateral in dynamic:
            for j in range(count):
                off = pos + 2 * (j * len(dynamic) + dynamic.index(lateral))
                data[off] ^= 255
                data[off + 1] ^= 255
        pos = align(pos + 2 * count * len(dynamic))
        if rotation:
            count = 1
            if rotation & 0xf0:
                count, pos = knots(data, pos)
            for _ in range(count):
                flip_quat(data, pos, order)
                pos += 5
            pos = align(pos)
            mask[2] = sum(((rotation >> (abs(v) - 1)) & 0x11) << j for j, v in enumerate(order))
        elif order[3] != 4:
            raise ValueError(f"Cannot mirror implicit rotation of {name}")
        parts[names.index(opposite(name))] = (mask, data[start:pos])
    if not 0 <= len(data) - pos < 16:
        raise ValueError(f"Unexpected trailing spline data at {pos}/{len(data)}")
    return b"".join(m for m, _ in parts) + b"".join(t for _, t in parts) + data[pos:]


def mirror(raw):
    # The donor stores redundant copies in its tagfile. Keep both synchronized.
    items = list(iter_unpack("<III", raw[raw.rindex(b"ITEM")+4:raw.rindex(b"PTCH")-4]))
    def offset(i):
        return 32 + items[i][1]
    parents = unpack_from("<146h", raw, offset(19))
    names = []
    for i in range(N):
        ref = unpack_from("<I", raw, offset(166) + i * 16)[0]
        names.append(raw[offset(ref):offset(ref)+items[ref][2]-1].decode("ascii"))
    if unpack_from("<146h", raw, offset(20252)) != tuple(range(N)):
        raise ValueError("Non-identity track mapping")
    def replace_pair(buf, item, size, transform):
        start = offset(item)
        a = buf[start:start+size]
        if buf.count(a) != 2:
            raise ValueError("Unexpected number of data copies")
        alt = transform(bytearray(a))
        if len(alt) != size:
            raise ValueError("Changed HKX layout")
        return buf.replace(a, alt)

    def motion(data):
        for i in range(0, len(data), 16):
            data[i + 3] ^= 128    # lateral displacement
            data[i + 15] ^= 128   # yaw
        return data
    raw = replace_pair(raw, 2233, 71 * 16, motion)
    return replace_pair(raw, 2676, items[2676][2], lambda b: mirror_tracks(b, parents, names))


if __name__ == "__main__":
    source = Path(sys.argv[1]).read_bytes()
    if sha256(source).hexdigest() != DONOR:
        raise ValueError("Expected Ashina 1.1 left step")
    result = mirror(source)
    if result == source or mirror(result) != source:
        raise ValueError("Mirror round trip failed")
    Path(sys.argv[2]).write_bytes(result)
