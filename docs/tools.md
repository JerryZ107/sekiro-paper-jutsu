# 工具与机制探索手册（Sekiro MOD 开发）

本文记录本仓库排查纸人 / 技能 / 物品 / event 时实际用到的工具、路径与用法。
目标：下次查"某个物品/技能在哪张表、谁发放、开局怎么带上的"时，不用重新摸索。

> 所有工具默认指向本机路径：
> - 仓库：`D:\game\mod\sekiro-bi-fork`
> - 游戏：`D:\game\steam\steamapps\common\Sekiro`
> - 当前加载的 param 包：`<游戏>\mods\param\gameparam\gameparam.parambnd.dcx`（Mod Engine 覆盖包）

---

## 一、文本（FMG / msgbnd）

### fmgtool（仓库自带，`sekmod-tools/fmgtool`）

把 `*.msgbnd.dcx` 里的 FMG 文本按 id 读出来或写回去，是查"物品名 / 技能名 / 说明"最快的入口。

- 源码：`sekmod-tools/fmgtool/Program.cs`
- 产物：`sekmod-tools/fmgtool/bin/Release/net10.0/fmgtool.dll`
- **依赖 .NET 10**：直接跑 `fmgtool.exe` 会提示缺框架；本机已带 .NET 10，用它跑：

```powershell
$dotnet = 'D:\game\mod\sekiro-bi-fork\sekmod-tools\dotnet10\dotnet.exe'
$dll    = 'D:\game\mod\sekiro-bi-fork\sekmod-tools\fmgtool\bin\Release\net10.0\fmgtool.dll'
$msg    = 'D:\game\steam\steamapps\common\Sekiro\mods\msg\zhocn\item.msgbnd.dcx'

# 列出包里的 FMG 分组（アイテム名 / 武器名 / 説明 …）
& $dotnet $dll list $msg

# 全量导出（按 id 制表）+ 搜关键词
& $dotnet $dll dump $msg "" | Select-String '咆哮|识破|忍义手'

# 按 id 取
& $dotnet $dll get $msg 9199 200300 2310

# 写回（\n 表示换行；只改指定 id）
& $dotnet $dll set $msg out.msgbnd.dcx 9199=咆哮之流
```

**目录坑**：语言目录是 `zhocn` / `engus` / `jpnjp` 这种"语言+区"命名，不是 `cn` / `en`。
- 中文：`mods\msg\zhocn\item.msgbnd.dcx`
- 英文：`mods\msg\engus\item.msgbnd.dcx`

**用途**：物品/技能名与说明的文本 id 通常就是物品 id / 技能 virtualWeaponId，先 dump 出 id 再回 param 查行。

---

## 二、Param 查表

### 2.1 包结构

```
gameparam.parambnd.dcx
  └─ DCX(DFLT 压缩) ─ BND4 ─ PARAM（每张表一个）
```

- 表项：BND4 文件表，每项含名字、大小、偏移
- 行表：PARAM 头后 `+0x40` 起，每项 24 字节：`id (s32)`、`+8 = 行偏移 (s32)`
- 行大小：相邻行偏移之差（最后一行到表尾）

> 只支持 **DFLT** 压缩。遇到 ZSTD 的包需要先解压（Sekiro 的 gameparam 是 DFLT）。

### 2.2 `tools/param_probe.ps1`（仓库自带，只读探测）

不打开 Smithbox 也能查表 / 行 / 字段 / 引用：

```powershell
cd D:\game\mod\sekiro-bi-fork

# 1) 列出包里所有表
pwsh -File .\tools\param_probe.ps1 list

# 2) 列出某张表的行 id 与大小
pwsh -File .\tools\param_probe.ps1 rows -Table SkillParam

# 3) 打印一行的全部非零 u32（找字段、找引用 id）
pwsh -File .\tools\param_probe.ps1 show -Table SkillParam -Row 4

# 4) 搜"谁引用了这个 id"（横跨所有表）
pwsh -File .\tools\param_probe.ps1 refs -Value 200300

# 5) 对比两个 param 包（哪些表不同）
pwsh -File .\tools\param_probe.ps1 diff -Other '<备份包路径>.bak-xxxx'
```

- `-ParamFile` 可指定其它包，默认游戏目录的 Mod Engine 包
- `refs` 是按 u32 小端暴力搜索，可能误报（巧合数值），结合表语义判断

### 2.3 Smithbox 的 PARAM 定义（字段名/偏移的权威来源）

`Smithbox/Smithbox.Release/Output/Assets/PARAM/SDT/Defs/*.xml`

常用：

| 表 | 文件 | 关键字段 |
|---|---|---|
| `SkillParam` | `SkillParam.xml` | `virtualWeaponId`、`unlockEventFlag`、`parent1..3`、`spEffect1..3`、`dispRow/dispCol`、`menuPageNo`、`unenforementWepId`、`unreleaseWepId` |
| `EquipParamGoods` | `EquipParamGoods.xml` | 物品名/说明/图标/类别/上限 |
| `EquipParamWeapon` | `EquipParamWeapon.xml` | 武器名/图标/虚拟武器 |
| `CharaInitParam` | `CharaInitParam.xml` | `equip_Skill_01..03`、`item_01..10`、`inventoryItem_01..10`、`inventoryWep01..20`、`resourceItemNumA/B/C` |
| `ItemLotParam` | `ItemLotParam.xml` | 掉落表（物品 id 列表） |
| `ActionUnlockParam` | `ActionUnlockParam.xml` | 动作解锁标志（忍义手、不死斩、复活术…） |

> 字段偏移在 XML 里没有直接写，需要按字段顺序 + 对齐推算；**重要结论务必用 Smithbox 打开包复核**。

### 2.4 `tools/patch_paper_params.ps1`（改字段 + 回滚）

只改字段、不加行的纸人补丁脚本；内含可复用的 DCX/BND/PARAM 读写 C#：

```powershell
powershell -ExecutionPolicy Bypass -File tools\patch_paper_params.ps1          # 只读预览
powershell -ExecutionPolicy Bypass -File tools\patch_paper_params.ps1 -Apply   # 写入（自动备份）
powershell -ExecutionPolicy Bypass -File tools\patch_paper_params.ps1 -Revert  # 回滚
```

---

## 三、事件 / 脚本 / 反汇编

### EMEVD（地图 event）

路径：`<游戏>\mods\event\<地图>.emevd.dcx`

- DCX 压缩有 **DFLT 和 KRAK/Oodle 两种**，解压后用 SoulsFormats 的 `EMEVD` 解析
- 可用工具：Smithbox（event 编辑器）、Yabber、DarkScript；本仓库自带只读工具 `tools/emevd_probe`
- `esdtool` 只能处理 **ESD**（对话/行为脚本），不能处理 EMEVD

#### `tools/emevd_probe`（仓库自带）

构建：

```powershell
& sekmod-tools\dotnet10\dotnet.exe build .\tools\emevd_probe\emevd_probe.csproj -c Release
```

用法：

```powershell
$dn   = 'D:\game\mod\sekiro-bi-fork\sekmod-tools\dotnet10\dotnet.exe'
$tool = '.\tools\emevd_probe\bin\Release\net10.0\emevd_probe.dll'
$evd  = '<游戏>\mods\event\m11_00_00_00.emevd.dcx'

# 搜哪个事件 / 哪条指令的参数里出现了某个 u32（物品 id、技能 id、event flag id 都适用）
& $dn $tool $evd 200300

# 打印某事件的完整指令流（id 支持 0x 十六进制）
& $dn $tool $evd --event 0xa9740b
```

输出示例（搜 200300）：

```
events=161 format=Sekiro
event=0xa9740b ins#4 bank=3 id=4 argOff=0x4 args=[000000ff 00030e6c 00000001]
hits=2
```

**KRAK 压缩的坑**：部分 `.emevd.dcx` 是 Oodle(KRAK) 而不是 DFLT，会报
`SoulsFormats.Oodle+NoOoleFoundException: Could not find a supported version of oo2core`。
把 `oo2core_9_win64.dll`（或 6/8）放到**当前工作目录**（只放 exe 旁边不够）：

```powershell
Copy-Item '<游戏>\oo2core_6_win64.dll' . -Force
```

**搜到的值不一定是"发放"**：EMEVD 里 u32 常是 event flag id，参数形态可判别：

| 形态 | 含义 |
|---|---|
| `bank=3 id=4 args=[flagType, flagId, state]` | `SetEventFlag`（如 `[0xff, 200300, 1]`） |
| `bank=3 id=0 args=[flagType, flagId]` | 另一种 flag 指令 |
| 物品/技能发放 | 走独立指令（bank 2000/2003 等），要结合事件上下文判断 |

本仓库已确认：忍义手 2310 在 event 里作为 flag `0x906` 出现；识破 200300 在 `m11_00_00_00` 事件 `0xa9740b` 里是 `SetEventFlag` 形态——**两者都不是"发放识破"的直接证据**。

### esdtool / esdlang（ESD）

- `sekmod-tools/esdtool/esdtool-v0.5.1/esdtool.exe`（附 README 与 ESD 文档）
- `sekmod-tools/esdlang-src`：ESDLang 源码（ESD 脚本语言）

### 反汇编 dump

- `sekiro_textdump.exe`：本仓库的 IDA 导出的文本 dump
- 输出样例：`dmg_event_factory.txt`、`env_damage.txt`、`env_202.txt`、`sm_vtable_disasm.txt`
- 用途：确认伤害/招式入口地址、调用关系（例如伤害反应函数 `0x140B6E6A0`）

---

## 四、MOD 自身机制探索

### 日志

- 位置：`<游戏>\battle_instinct.log`（5 MB 轮转，旧日志 `battle_instinct.log.1`）
- 级别：默认 Info；放一个 `combo_debug.enable` 空文件到游戏目录 → Debug 级
- 纸人相关日志：`PAPER_HIT / PAPER_READY / PAPER_SKIP* / PAPER_MISS_*`，语义见 [纸人减伤.md](纸人减伤.md)
- 心流：`FLOW_*`

### 地址与偏移（`src/game.rs`、`src/features/*.rs`）

| 项 | 值 | 位置 |
|---|---|---|
| 玩家伤害反应函数 | `0x140B6E6A0` | `src/game.rs` `PLAYER_DAMAGE_REACTION` |
| 纸人上限字段 | `PlayerData + 0x146` | `PLAYER_EMBLEM_CAP_OFFSET` |
| DamageInfo HP 伤害 | `+0x1E0` | `paper_guard.rs` |
| DamageInfo 目标指针 | `+0x198` / `+0x280` | `paper_guard.rs` |
| ChrData 当前 HP / 架势 | `+0x130` / `+0x148` | `flow.rs` |
| 玩家最大 HP | `PlayerData + 0x1C` | `paper_guard.rs` |

内存探测残留：`sp_probe_getchr_6C1A10.bin`、`sp_probe_low_9F8320.bin`、`sp_probe_wrapper_A01720.bin`（以前做指针链定位时抓的样本）。

---

## 五、实战工作流

### 找"某物品从哪来"

1. `fmgtool dump` 搜名字 → 得到文本 id（通常 = 物品 id）
2. `param_probe rows -Table EquipParamGoods` 确认真有该行
3. `param_probe refs -Value <id>` 搜引用：
   - `ItemLotParam` → 掉落/宝箱
   - `Event` 文件（EMEVD）→ 剧情发放
   - `CharaInitParam` → 开局自带
4. 用 Smithbox 打开对应表确认字段

### 找"技能怎么开局就有"（识破案例）

```
item.msgbnd 200300 = "识破"
SkillParam id=4: virtualWeaponId=200300（常时效果页）
EquipParamWeapon 200300 = 识破的虚拟武器
CharaInitParam 92000 行:  inventoryWep_16 (+0x1B8) = 200300
```

- 行 92000 是"全解锁模板"：`soul=100000`（10 万经验）、`inventoryWep` 带全套忍具/技能
  （73200 / 74200 / 75200 / 76100 / 77200 / 78100 / 78200 / 79100 / 76200 / 200000 / 200300 / 301000-301300）
- 对比行 9000（普通模板）：`inventoryItem` 只有伤药葫芦等，`inventoryWep` 全空，没有 200300
- **原版 Sekiro**：识破是「忍者体术」技能树学习，没有地图节点 / event 发放
- `CharaInitParam` 行是否被游戏实际用作玩家初始：event 里搜不到引用（不构成反证），
  需实机确认（新游戏开局识破是"已学"还是"可学"、初始经验是否 10 万）

### 找"咆哮之流怎么获得"

```
EquipParamGoods 9199（160 字节）
item.msgbnd 9199 = "咆哮之流"
ItemLotParam 引用 9199（掉落表发放）
event 未引用 9199
```

---

## 六、坑与注意事项

1. **.NET 10**：`fmgtool` 需要 .NET 10；用 `sekmod-tools/dotnet10/dotnet.exe` 跑 dll，不要直接双击 exe。
2. **只支持 DFLT**：`param_probe.ps1` 和 `fmgtool` 都不处理 ZSTD 压缩。
3. **语言目录**：`zhocn` / `engus` / `jpnjp`，不是 `cn` / `en`。
4. **改包前备份**：`patch_paper_params.ps1` 会自动 `.bak-时间戳`；手改时自己先复制。
5. **不要直接改 Resurrection 包做试验**：它同时被 Mod Engine 加载，和后续更新/其它 mod 合并会冲突；先在副本上验证。
6. **行偏移是推导值**：`CharaInitParam` 的 `inventoryWep_16 = +0x1B8` 是按 XML 字段顺序 + 对齐推出的，改动前用 Smithbox 复核。
7. **refs 搜索会误报**：u32 暴力搜索可能命中巧合数值，必须结合表语义。
8. **PowerShell 兼容性**：`tools/param_probe.ps1` 用 `BitConverter` 计算哈希，不依赖 .NET 5+ 的 `ToHexString` / `HashData`。
9. **日志轮转**：排查长时间会话时同时看 `battle_instinct.log` 和 `battle_instinct.log.1`。
10. **KRAK / Oodle**：部分 `.emevd.dcx` 是 KRAK 压缩而不是 DFLT；`emevd_probe` 会报
    `NoOoleFoundException`，需要把 `oo2core_*.dll` 放到**当前工作目录**
    （`Copy-Item '<游戏>\oo2core_6_win64.dll' . -Force`）。用完记得删掉，别让它混进仓库。
11. **event flag 误报**：EMEVD 里的 `200300` / `2310` 很可能只是 event flag id
    （`SetEventFlag` 参数形态），不要直接当成物品 / 技能 id；先用 `param_probe refs` 交叉验证。
12. **CharaInitParam 行身份**：行 9000 与 92000 字段差异很大（9000 无技能、92000 全解锁），
    但没有任何 event 直接引用 92000；判断"玩家初始行"要靠实机行为（新游戏经验、识破是否已学），
    不要只看单行数据下结论。
