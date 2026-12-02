# -*- coding: utf-8 -*-
"""给反解出的 t000001.py 打「纸人术」开关补丁（纯文本插入，锚点严格匹配）。

flag 语义：置位 = 关闭该功能（未置位 = 开启），因此新档默认全开。
无 1000710 INIT 块：那是世界局部位段，跨图重开子菜单会把三个开关强制重置
回“开”，正是 17:54 起“关了又自己开回来”的直接原因（16:19 实证可用版也没有它）。
用法: python patch_bonfire.py <in.py> <out.py>
"""
import sys, io

TXT_ENTRY = 89000051   # 纸人术
TXT_PAPER = 89000052   # 纸人替伤
TXT_FLOW = 89000053    # 心流
TXT_ON = 89000054      # 已开启
TXT_OFF = 89000055     # 已关闭
TXT_PRETURN = 89000057 # 防御回正

FLAG_PAPER = 1000701
FLAG_FLOW = 1000702
FLAG_PRETURN = 1000703

SRC, DST = sys.argv[1], sys.argv[2]
text = io.open(SRC, encoding="utf-8").read()
lines = text.split("\n")


def find_one(pred, desc):
    hits = [i for i, l in enumerate(lines) if pred(i, l)]
    if len(hits) != 1:
        raise SystemExit("anchor not unique (%d hits): %s" % (len(hits), desc))
    return hits[0]


# --- 1. 主菜单注册：槽位 45 条目后加槽位 46 ---
i = find_one(lambda k, l: "AddTalkListData(45, 89000000, -1)" in l, "register slot45")
lines.insert(i + 1, "            AddTalkListData(46, %d, 6001)" % TXT_ENTRY)


# --- 2. 主菜单分发：锚定 `== 45:` 且其后首个语句为 assert t000001_x38() ---
def is_bonfire45(k, l):
    if "elif GetTalkListEntryResult() == 45:" not in l:
        return False
    for nx in lines[k + 1:k + 4]:
        s = nx.strip()
        if not s or s.startswith('"""'):
            continue
        return s == "assert t000001_x38()"
    return False


j = find_one(is_bonfire45, "dispatch slot45->x38")
lines[j:j] = [
    "            elif GetTalkListEntryResult() == 46:",
    '                """State 1001"""',
    "                assert t000001_x99()",
]


# --- 3. 文件尾追加子菜单函数 x99（三个开关，无 INIT，切换后留在子菜单） ---
SWITCHES = [(1, TXT_PAPER, FLAG_PAPER), (2, TXT_FLOW, FLAG_FLOW), (3, TXT_PRETURN, FLAG_PRETURN)]

body = ['''
def t000001_x99():
    """State 0"""
    while True:
        """State 1"""
        ClearTalkListData()''']
for slot, txt, _ in SWITCHES:
    body.append("        AddTalkListData(%d, %d, 6001)" % (slot, txt))
body.append("        OpenBonfireSubmenu(0)")
body.append("        assert not (CheckSpecificPersonMenuIsOpen(21, 0) == 1 and not CheckSpecificPersonGenericDialogIsOpen(0))")

state = 2
body.append('        """State %d"""' % state)
for index, (slot, _, flag) in enumerate(SWITCHES):
    keyword = "if" if index == 0 else "elif"
    body.append("        %s GetTalkListEntryResult() == %d:" % (keyword, slot))
    body.append('            """State %d"""' % (state + 1))
    body.append("            if GetEventFlag(%d):" % flag)
    body.append('                """State %d"""' % (state + 2))
    body.append("                SetEventFlag(%d, FlagState.Off)" % flag)
    body.append("                assert t000001_x4(action1=%d)" % TXT_ON)
    body.append("            else:")
    body.append('                """State %d"""' % (state + 3))
    body.append("                SetEventFlag(%d, FlagState.On)" % flag)
    body.append("                assert t000001_x4(action1=%d)" % TXT_OFF)
    state += 4

body.append("        else:")
body.append('            """State %d"""' % (state + 1))
body.append("            return 0")

if not text.endswith("\n"):
    lines.append("")
lines.extend("\n".join(body).split("\n"))

out = "\n".join(lines)
assert out.count("AddTalkListData(46,") == 1, "slot46 count wrong"
assert out.count("t000001_x99") == 2, "x99 def/call count wrong"
assert "1000710" not in out, "INIT flag must be gone"
for flag in (FLAG_PAPER, FLAG_FLOW, FLAG_PRETURN):
    assert out.count("SetEventFlag(%d," % flag) == 2, "flag %d branch count wrong" % flag
io.open(DST, "w", encoding="utf-8", newline="\n").write(out)
print("patched ->", DST)
print("lines:", out.count("\n") + 1, "| x99 refs:", out.count("t000001_x99"))
