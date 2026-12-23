import re, os
work = r"D:\game\mod\sekiro-bi-fork\tools\step_extract"

def strings(path):
    data = open(path, "rb").read()
    return [s.decode("ascii") for s in re.findall(rb"[ -~]{5,}", data)]

kw = ("step", "dodge", "evade", "anime", "a050", "motion", "clip", "dir", "turn", "ev", "as", "sdf", "sdb", "spd")
for tag in ("van_a050_002000", "mod_a050_002000", "van_a050_002200", "mod_a050_002200"):
    p = os.path.join(work, tag + ".hkx")
    if not os.path.exists(p):
        print("MISSING", p)
        continue
    ss = sorted(set(strings(p)))
    rel = [s for s in ss if any(k.lower() in s.lower() for k in kw)]
    print("====", tag, "total", len(ss), "====")
    for s in rel[:40]:
        print("  ", s)
