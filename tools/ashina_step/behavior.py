"""Extend Sekiro 1.06's GroundStep selector, retaining all six original children."""
from hashlib import sha256
from pathlib import Path
from struct import pack, pack_into, unpack_from, iter_unpack
import sys


def section(tag, payload, leaf=True):
    return pack(">I", (len(payload) + 8) | (0x40000000 if leaf else 0)) + tag + payload


def extend(raw):
    # The fixed item indices, field offsets and class sizes below are build specific.
    if sha256(raw).hexdigest() != "49b5e4765aafa7915f3de4d9e532fc1579dd6c7ef58345544aabe4e05e678cd7":
        raise ValueError("Expected vanilla Sekiro 1.06 Behaviors/c0000.hkx")
    types = raw.index(b"TYPE") - 4
    index = raw.rindex(b"INDX") - 4
    ptch = raw.rindex(b"PTCH") - 4
    data = bytearray(raw[32:types])
    items = list(iter_unpack("<III", raw[index + 16:ptch]))
    patches = {}
    p = ptch + 8
    while p < len(raw):
        kind, count = unpack_from("<II", raw, p)
        p += 8
        patches[kind] = set(unpack_from(f"<{count}I", raw, p))
        p += count * 4

    def append(template, body, count=1, replace=None):
        data.extend(bytes(-len(data) % 16))
        start = len(data)
        data.extend(body)
        item = (items[template][0], start, count)
        if replace is not None:
            items[replace] = item
            return start
        items.append(item)
        return len(items) - 1

    def copy(i, size):
        start = items[i][1]
        return data[start:start + size]

    def string(value):
        return append(19264, value + b"\0", len(value) + 1)

    def extend_array(i, kind, value):
        # Keep the original item ID so its parent still points to this array.
        _, old, n = items[i]
        buf = copy(i, 8 * n) + pack("<Q", value)
        start = append(i, buf, n + 1, replace=i)
        for j in range(n):
            patches[kind].remove(old + j * 8)
        patches[kind].update(range(start, start + len(buf), 8))

    for anim, side in ((213305, "L"), (213306, "R")):
        # Append a binding to hkbBehaviorGraphStringData.animationNames.
        path = copy(2594, items[2594][2] - 1)
        binding = items[24][2]
        extend_array(24, 7, string(path.replace(b"213303", str(anim).encode())))
        # Clone both the clip and its manual selector. The CMSG's numeric ID
        # selects the TAE, while the clip's binding index selects the actual HKX.
        clip = copy(15462, 352)
        for field in (72, 152):
            pack_into("<Q", clip, field, string(f"a000_{anim}".encode()))
        pack_into("<h", clip, 198, binding)
        clip_id = append(15462, clip)
        patches[7].update(items[clip_id][1] + x for x in (72, 152))
        children = append(15460, pack("<Q", clip_id))
        patches[60].add(items[children][1])
        cmsg = copy(11354, 272)
        pack_into("<Q", cmsg, 72, string(f"GroundStep_Ashina_{side}_CMSG".encode()))
        pack_into("<Q", cmsg, 152, children)
        pack_into("<I", cmsg, 172, anim)
        node = append(11354, cmsg)
        patches[7].add(items[node][1] + 72)
        patches[349].add(items[node][1] + 152)
        extend_array(11349, 60, node)
    # Variable 137 (Selector_GroundJumpType) must include both new choices.
    pack_into("<i", data, items[14][1] + 137 * 8 + 4, 7)
    data.extend(bytes(-len(data) % 16))

    table = b"".join(pack("<III", *item) for item in items)
    refs = b"".join(pack(f"<II{len(v)}I", k, len(v), *sorted(v)) for k, v in patches.items())
    idx = section(b"INDX", section(b"ITEM", table) + section(b"PTCH", refs), False)
    return section(b"TAG0", raw[8:24] + section(b"DATA", data) + raw[types:index] + idx, False)

def verify(graph):
    """Follow the output's references from selector to animation binding."""
    start = graph.rindex(b"ITEM") + 4
    end = graph.rindex(b"PTCH") - 4
    items = list(iter_unpack("<III", graph[start:end]))
    pointers = {}
    pos = end + 8
    while pos < len(graph):
        kind, n = unpack_from("<II", graph, pos)
        pos += 8
        for offset in unpack_from(f"<{n}I", graph, pos):
            pointers[offset] = kind
        pos += n * 4

    def read(i, field):
        return unpack_from("<I", graph, 32 + items[i][1] + field)[0]

    def ref(i, field, kind):
        if pointers.get(items[i][1] + field) != kind:
            raise ValueError(f"Missing fixup for item {i} at {field}")
        return read(i, field)

    def name(i):
        _, offset, n = items[i]
        return graph[offset + 32:offset + 32 + n - 1]

    selectors = ref(8257, 152, 349)
    if items[selectors][2] != 8 or read(14, 137 * 8 + 4) != 7:
        raise ValueError("Expected eight step choices")
    for index, expected in enumerate([213300, 213301, 213302, 213303, 213304, 213301, 213305, 213306]):
        node = ref(selectors, index * 8, 60)
        child = ref(node, 152, 349)
        clip = ref(child, 0, 60)
        binding = read(clip, 196) >> 16
        path = name(ref(24, binding * 8, 7))
        short = name(ref(clip, 152, 7))
        if (read(node, 172) != expected or short != f"a000_{expected}".encode()
                or not path.endswith(b"\\" + short + b".hkx")):
            raise ValueError(f"Incorrect GroundStep route {index}")


if __name__ == "__main__":
    graph = extend(Path(sys.argv[1]).read_bytes())
    verify(graph)
    Path(sys.argv[2]).write_bytes(graph)
