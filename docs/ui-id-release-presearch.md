# UI-ID 驱动统一搓招释放机制 — 预调研报告

> 只做调研与方案评估，未修改功能代码。对象：`sekiro-bi-fork` 当前 `master`。

## 1. 结论摘要

**条件可行，建议分阶段做，但目标要拆成两层：**

1. UI-ID 作为绑定身份：可行，现有代码已有约 70% 基础。
2. MOD 层统一释放：可行。把 UI 选中项解析成释放描述符，再走现有「装槽 + 注入原生动作位」路径。
3. 直接调用一个「按 UID 释放技能」的原生函数：目前没有证据表明存在可安全复用的单一入口，需要额外逆向验证。
4. 其他 MOD 招式完全免适配：不能无条件保证。只有仍遵守原生 SkillParam → 武器/道具 → 装备槽 → 动作位 链路的招式可以；纯脚本/Hook 招式必须提供适配契约。

**重要澄清：当前每帧热路径并没有遍历全部招式枚举。** 搓招匹配是 `ComboTable` 按组合索引查表，已经是 O(1)。真正要清理的是配置、发现、可用性判断和释放适配中的硬编码：UID 数值范围、`skillparam_uid_map.tsv` 静态映射、强化招式 fallback 表、少数招式的特殊前摇/收刀时间表。所以这次改动主要提升扩展性与兼容性，不是帧率优化。

**推荐结论：GO（分阶段）。** 先做「UI 选中项 → 统一目标描述符 → 统一释放计划」，保留现有 `B+A` / `USE_PROSTHETIC` 注入作为执行器；把「任意 MOD 招式自动可用」定义为有条件兼容；「按 ID 直接调用原生释放函数」作为后续可选研究项。

## 2. 当前实现的事实梳理

### 2.1 现有 UI → 绑定链路

```text
原生菜单高亮行
  → game_menu::current_selection()
  → MenuSelection { uid, category }
  → 按 F 打开 MOD 键位编辑层
  → 写入 battle_instinct_keybinds.json
  → bindings::apply_to_config()
  → Config.arts / Config.tools
  → core.rs 每帧匹配组合并释放
```

相关代码：

- `src/game_menu.rs:56-78`：SkillParam `virtualWeaponId → acquireWeaponId` 的静态映射表。
- `src/game_menu.rs:342-368`：从技能行 `+0x40` 读取显示 ID，再映射成发布用 UID。
- `src/game_menu.rs:145-178`：从背包行 `+0x40` 读取 UID / 显示 ID。
- `src/ui/mod.rs:250-264`：以当前菜单选中项创建键位编辑器。
- `src/bindings.rs:17-18`：键位 JSON 当前为 version 3。
- `src/bindings.rs:631-710`：把 UI 键位应用到 `arts/tools/tool_on_t/tool_on_q`。

**结论：UI-ID 捕获不是从零开始，现有实现已经能拿到原生菜单行的 ID。** 但它仍依赖静态映射与数值范围，属于白名单式 UI-ID，不是完全数据驱动。

### 2.2 必须分清的五层 ID

| 层 | 含义 | 当前用途 |
| --- | --- | --- |
| SkillParam 行 | 技能定义行（如 75/76/175 等） | 解锁、菜单显示、父技能关系 |
| `virtualWeaponId` | 技能对应的虚拟武器 ID，菜单行常见字段 | UI 行 `+0x40`、显示与关联 |
| `acquireWeaponId` | 解锁后授予的武器/物品 ID | 当前 MOD 的 `UID`、静态映射目标 |
| 运行时 `ItemID` | 背包中实际物品 ID | `get_item_id()` 返回，用于装备槽 |
| 装备槽内容 | `PlayerData.equiped_items[0..4]` | 战斗艺术槽 1，忍具槽 0/2/4 |

现有包装函数：`src/game.rs:128-137`（`get_item_id` / `set_slot_raw` / `set_equipped_prosthetic`），`src/game.rs:145-207`（`UID / ItemID / ID` 与 `set_slot`），`src/game.rs:68-74`（`equiped_items`），`src/features/combat_art.rs:293-307`（战斗艺术槽），`src/features/prosthetic.rs:72-106`（忍具槽）。

**关键点：游戏原生释放并不接收技能 UID 作为参数。** 现有可行路径是：

```text
UID → ItemID → 放入正确装备槽 → 注入原生动作位 → 游戏自行播放对应技能/忍具
```

所以「按 ID 统一释放」可以在 MOD 层实现，但不能简单等同于「调用一个原生 ReleaseById(uid)」。

### 2.3 当前释放路径

**战斗艺术**：`src/core.rs:358-415` 识别组合并得到目标 UID，`src/core.rs:436-462` 解析槽位：

```text
set_combat_art(uid)
  → uid.get_item_id()
  → set_slot(1, EquipData { item_id }, true)
  → attack_delay
  → 注入 BLOCK + ATTACK
```

**义手忍具**：`src/features/prosthetic.rs:128-170` 与 `src/core.rs:587-612`：

```text
uid.get_item_id()
  → 若已装备在某个忍具槽，激活该槽
  → 否则临时换入当前激活槽
  → 注入 USE_PROSTHETIC
```

这条路径本身已经是通用释放执行器：只要求目标有合法 `ItemID`，并不要求它是某个枚举成员。问题主要出在如何得到目标 ID、如何分类、如何决定时机参数。

### 2.4 当前热路径并不遍历全部内容

- `src/core.rs:164-206`：即时招式只生成最多 16 个当前帧候选组合，再查表。
- `src/core.rs:358-415`：只处理当前帧完成的组合。
- `src/core.rs:616-626`：可用性检查遍历的是配置里出现的 UID，不是全游戏招式表。

因此「改成 UI-ID 后就不遍历枚举」在性能层面现在基本已经成立；真正的问题是配置期与释放准备阶段的硬编码。

---

## 3. 当前主要阻碍

### 3.1 UID 数值范围分类

以下位置仍用固定范围判断这是战斗艺术还是义手忍具：

- `src/config.rs:9-12`
- `src/bindings.rs:20-23`
- `src/bindings.rs:219-227`
- `src/game_menu.rs:379-381`

后果：其他 MOD 使用范围外 ID 时，UI 行会被忽略或键位校验失败；若自定义 ID 恰好落入 5000–10000 / 70000–100000，反而可能被误判。分类本应是 UI 页或原生数据类型属性，不应由 ID 数值猜测。

### 3.2 静态 virtualWeaponId → acquireWeaponId 表

`res/skillparam_uid_map.tsv` 目前只覆盖原版条目。其他 MOD 新增 SkillParam 行时，若 UI 行 `+0x40` 是 `virtualWeaponId`，当前静态表查不到，就无法进入编辑器。手工往表里加一行虽然能临时解决，但这仍然是适配工作，不是自动兼容。这是其他 MOD 免适配的第一硬阻塞。

### 3.3 键位 JSON 没有保存目标类型和 UI 身份

`battle_instinct_keybinds.json` v3 只保存 `{"uid":7100,"keys":["Block","Attack"]}`，没有 UI 原生身份（如 `virtualWeaponId`）、目标类型（战斗艺术/忍具）、捕获时的菜单页/分类、解析后的 `ItemID` 或释放配置。加载配置时只能再次用 UID 范围猜类型，也无法区分两个含义不同的 ID。

### 3.4 可用性检查仍逐 UID 调用 get_item_id

`src/core.rs:628-659` 和 `:674-701` 会对配置中的每个 UID 调原生查询。这不是全表枚举，但仍是 O(绑定数)。对几十条绑定没有性能问题；真正的问题是：一个 UID 查不到时，当前系统无法知道它是「未获得」还是「根本不是可装备物品」。

### 3.5 特殊时机仍是 UID 硬编码

`src/features/combat_art.rs:14-47` 包含收刀类招式 UID、`Ashina Cross / One Mind / Sakura Dance` 的特殊 swap-out 冷却、强化招式 fallback 链。其他 MOD 招式会落到默认 40 帧冷却和普通注入流程。对普通招式可能够用，但对自定义长前摇、收刀、多段招式可能不准确。这是「能触发」与「手感正确」之间的差距。

### 3.6 没有已验证的原生按 UID 释放入口

现有代码只验证了 `get_item_id`、`set_slot`、`set_equipped_prosthetic` 和动作位注入，没有发现输入一个 UID 就直接播放技能的包装。是否存在可安全调用的内部函数，需要后续动态调试/逆向确认。即便存在，也可能绕过资源消耗、纸人扣除、装备锁、HUD 状态，或依赖当前角色状态机；其他 MOD 的招式未必走同一条内部函数；版本升级后地址与结构也更容易失效。

---

## 4. 可行性矩阵

| 目标 | 可行性 | 说明 |
| --- | --- | --- |
| 从原生 UI 选中行读取 ID | 已基本具备 | 现有 `game_menu` 已读取行字段，但依赖静态映射 |
| 用 UI ID 作为键位绑定主键 | 可行 | 建议新增 UI 身份字段，保留 acquire UID 作为释放元数据 |
| 去掉 UID 数值范围分类 | 可行 | 改为 UI 页/原生分类/释放描述符 |
| 去掉原版静态映射依赖 | 有条件可行 | 需从 UI 行或运行时 Param 仓库动态取 `acquireWeaponId` |
| 用一个统一 MOD 函数释放已解析目标 | 可行 | 目标描述符 + 释放计划 + 现有动作注入 |
| 直接按 UID 调原生释放函数 | 未证实 | 需专门逆向；不建议作为第一阶段依赖 |
| 其他 MOD 的原生物品型招式免适配 | 有条件可行 | 必须满足 SkillParam/EquipParamWeapon/背包/动作位链路 |
| 其他 MOD 的纯脚本/Hook 招式免适配 | 不可行 | 没有统一协议时无法知道如何释放 |
| 释放路径不再遍历全内容表 | 已基本成立 | 保持 O(绑定数) 的解析缓存即可 |

---

## 5. 建议的目标架构

### 5.1 绑定身份：UI 描述符，而不是裸 UID

建议把键位目标从单个 `uid: u32` 升级为：

```text
UiTargetKey {
    page_kind,        // 技能页/背包页等，由原生菜单给出
    category,         // 原生行分类，不靠数值猜
    virtual_id,       // UI 行身份，建议作为持久化主键
    acquire_id,       // 解锁授予 ID，可为空
}
```

运行时再解析出：

```text
ResolvedTarget {
    key,
    kind,             // CombatArt / Prosthetic / External
    item_id,          // 原生 get_item_id 结果，可为空
    release_profile,  // 通用/收刀/多段/自定义
    fallback,         // 仅兼容旧配置，可选
}
```

主键建议用 `virtual_id`：它更接近 UI 中游戏原生存储的 ID；其他 MOD 新增技能时，`virtualWeaponId` 是菜单展示与 SkillParam 关联的稳定锚点；`acquireWeaponId` 可能为 -1（不授予物品），不能单独作为所有招式的身份；`ItemID` 是运行时值，换存档/重载后需要重新解析。

释放仍需要 `acquire_id/item_id`：原生装备槽只接受 `ItemID`；`virtual_id` 本身不一定能直接 `get_item_id()`；两者都要在捕获时保存或动态解析，不能靠名字猜。

### 5.2 统一释放描述符

把战斗艺术和忍具的差异收敛成两种释放驱动，而不是每个招式一个枚举分支：

```text
ReleasePlan {
    slot_policy,      // 固定槽/三忍具槽中查找/激活槽
    trigger_bits,     // BLOCK|ATTACK 或 USE_PROSTHETIC
    settle_frames,    // 换槽后的稳定等待
    prime_frames,     // 先 BLOCK 再 ATTACK 的帧数
    sustain_policy,   // 按住最后一个键持续注入/单次注入
    restore_policy,   // 忍具回默认/战斗艺术保持当前槽
}
```

先支持两类内置驱动：

1. **CombatArtDriver**：解析 `item_id`；确保装备槽 1；按 `ReleasePlan` 注入 `BLOCK + ATTACK`；保留现有队列、按住续发、收刀特例作为 profile。
2. **ProstheticDriver**：解析 `item_id`；优先激活已经装备的忍具槽，否则临时换入；注入 `USE_PROSTHETIC`；保留现有回默认、多段锁、槽位恢复逻辑。

未来可增加 **ExternalDriver**：其他 MOD 通过注册表/IPC/导出函数提供 `can_release(ui_id)` 与 `release(ui_id)`。这是纯脚本/Hook 招式的唯一可靠兼容方式。

### 5.3 数据流

```text
[菜单中按 F]
  → 捕获 UiTargetKey（原生页类型、分类、virtual_id、acquire_id）
  → 写入键位 JSON v4

[菜单关闭 / 配置重载]
  → 只对已绑定的目标解析 ResolvedTarget
  → 解析 item_id + kind + release_profile
  → 生成 ComboTable<Chord, ResolvedTarget>

[游戏帧]
  → 组合表 O(1) 命中
  → 统一 release(target, held_state)
  → 对应 Driver 走现有装备+动作注入
```

这样不需要遍历全部招式，不需要为每个新招式改 Rust 枚举；只保留少量释放驱动类型的封闭集合；其他 MOD 的内容只要能被解析成 `ResolvedTarget`，就可直接配置键位。

### 5.4 可用性缓存

建议不要把「是否可用」与「是否可释放」混在一起：`get_item_id` 成功说明当前存档确实拥有该物品；失败但有 `virtual_id` 时，可能只是没解锁，也可能不是物品型目标；纯脚本目标由 ExternalDriver 自己报告可用性。缓存刷新点仍建议保持菜单关闭、配置重载、读档/指针缓存失效，不要每帧扫描全量内容。

---

## 6. 对其他 MOD 的兼容承诺

### 6.1 可以承诺的情况

其他 MOD 满足以下条件时，理论上无需为本 MOD 写专用代码：

1. 招式出现在游戏原生技能页或义手忍具页；
2. 有可解析的 `virtualWeaponId / acquireWeaponId` 关系；
3. 解锁后进入背包，或能通过原生查询得到合法 `ItemID`；
4. 释放仍然依赖游戏的 `B+A` 或 `USE_PROSTHETIC` 等标准动作位；
5. 不需要额外脚本状态机才能进入可释放状态。

这覆盖大多数数据型 MOD 招式。

### 6.2 不能承诺的情况

以下情况必须适配：招式只由外部 DLL/Hook 脚本管理，没有 SkillParam/EquipParamWeapon 行；招式没有背包物品，无法 `get_item_id`；释放要调用 MOD 自己的导出函数，而不是原生动作位；招式依赖自定义资源、状态机、输入拦截或特殊条件；多个 MOD 改写同一菜单/参数仓库且互相冲突。

### 6.3 建议的兼容契约

给未来其他 MOD 提供两种接入方式：

1. **数据接入（零代码）**：遵守原生 Param/背包/动作位链路，本 MOD 自动发现。
2. **适配器接入（少量代码）**：导出或注册 `can_release(ui_id) -> bool` 与 `release(ui_id, context) -> bool`。

这比继续往本 MOD 里堆 UID 特例更可持续。

---

## 7. 风险清单

| 风险 | 等级 | 说明 |
| --- | --- | --- |
| UI 行结构随游戏版本变化 | 中高 | 现有 `game_menu` 已依赖固定偏移，需保留版本签名校验 |
| `virtual_id → acquire_id` 动态解析失败 | 中高 | 需确认原生 Param 仓库或 UI 行内字段 |
| 非法 `ItemID` 写入装备槽 | 高 | 可能导致物品丢失/存档异常，必须严格验证且禁止猜测 |
| 自定义招式时机不匹配 | 中 | 默认 profile 可能触发但不跟手，需要可配置 profile |
| 换槽期间 HUD/动画竞态 | 中 | 现有状态机较复杂，扩展后回归面变大 |
| 读档后缓存失效 | 中 | `ItemID` 与槽位内容会变，必须在读档/菜单关闭时重建 |
| 直接调用原生内部释放函数 | 高 | 版本脆弱，可能绕过消耗/状态校验 |
| 与其他 MOD 的 Param/输入冲突 | 中 | ModEngine 链式加载下需明确加载顺序与优先级 |
| 误把可用当成可释放 | 中 | 某些 UI 行可能只是展示项，没有可装备物品 |

---

## 8. 实现前必须做的验证实验

建议先开一个不合并的实验分支，只做诊断与最小 PoC：

### P0 必做

1. **UI 行字段转储**：选中一个原版战斗艺术和一个原版忍具，转储技能行/背包行完整字段，确认 `virtualWeaponId`、`acquireWeaponId`、`ItemID` 的实际位置与关系。目标是不依赖 `skillparam_uid_map.tsv` 也能得到 release ID。
2. **范围外 ID 实验**：构造一个 `virtualWeaponId` 在现有范围外的自定义 SkillParam 条目，确认当前 UI 拒绝、静态表缺失、绑定失败的具体位置。
3. **自定义数据型招式释放**：让自定义条目拥有合法背包物品和 `get_item_id` 结果，验证「捕获 UI 行 → 解析 ItemID → 装备槽 → 注入动作位」是否直接工作。
4. **非物品型招式实验**：确认是否存在 UI 可见但 `get_item_id` 永远失败的招式；若存在，记录为 ExternalDriver 必需场景。

### P1 建议做

5. **时机 profile 对比**：比较普通、收刀、多段招式的通用注入效果，判断哪些字段可从原生 Param 推导，哪些必须配置覆盖。
6. **原生直接释放入口搜索**：从动作位处理、装备槽读取、角色行为请求等调用链反向查找可能的按武器/ID 释放函数。只有签名稳定、参数明确、能保留资源消耗与状态校验时才考虑使用。

### P2 后续

7. **ExternalDriver 契约 PoC**：用假目标验证注册、可用性查询、释放回调，确认不破坏现有 O(绑定数) 热路径。

---

## 9. 验收标准

1. 其他 MOD 的合法 UI-ID 条目可以在键位编辑器中直接按 F 配置，不需要手工改 TSV。
2. 绑定 JSON 中能看到目标类型或原生身份，不再靠 UID 范围猜。
3. 释放时不再反复解析同一个 UID；`ItemID` 在目标解析阶段缓存。
4. 原有原版战斗艺术/忍具行为、队列、按住续发、收刀特例无回归。
5. 对不可释放目标给出明确状态，不静默写非法槽位。
6. 纯脚本招式未接适配器时明确标记为不支持，而不是误触发。
7. 读档、菜单关闭、配置重载后目标缓存能正确刷新。

---

## 10. 工作量预估

| 阶段 | 内容 | 粗略估计 |
| --- | --- | --- |
| A | UI 描述符捕获、JSON v4、兼容旧配置 | 1–2 人日 |
| B | 去掉范围分类，统一 ResolvedTarget / ReleasePlan | 1–2 人日 |
| C | 动态解析 virtual/acquire/ItemID，去掉静态表依赖 | 2–4 人日，取决于原生字段可读性 |
| D | 时机 profile 与原版回归测试 | 1–2 人日 |
| E | ExternalDriver 契约 | 2 人日左右 |
| F | 原生直接释放函数研究 | 不确定，独立 spike |

---

## 11. 最终建议

- 不建议直接把目标定成「存在一个原生按 UID 释放函数并改调它」。现有证据只支持「装备槽 + 动作位」是可靠路径。
- 建议先做 UI 描述符和统一释放计划。这能真正消除大部分枚举式硬编码，并且对原版行为风险最小。
- 对其他 MOD 的兼容要写成条件承诺。数据型招式可以做到免适配；脚本型招式必须通过适配器。
- 在 P0 实验完成前不要改正式代码。尤其是 `virtualWeaponId → acquireWeaponId` 的动态解析方式，决定了这个方案能否真正做到别人的 UI-ID 直接可用。

---

## 附：关键代码位置索引

| 主题 | 位置 |
| --- | --- |
| UI 菜单选中项解析 | `src/game_menu.rs:145-178`, `:342-368` |
| SkillParam 静态映射 | `src/game_menu.rs:56-106`, `res/skillparam_uid_map.tsv` |
| UID 范围分类 | `src/config.rs:9-12`, `src/bindings.rs:20-23`, `:219-227` |
| 键位 JSON v3 | `src/bindings.rs:17-18`, `:236-358` |
| UI 键位应用 | `src/bindings.rs:631-710` |
| 可用性过滤 | `src/core.rs:616-701` |
| 战斗艺术释放 | `src/core.rs:358-462`, `:519-586` |
| 战斗艺术 ID 特例 | `src/features/combat_art.rs:14-47`, `:293-347` |
| 忍具释放 | `src/features/prosthetic.rs:72-170`, `src/core.rs:587-612` |
| 原生 ID / 装备槽封装 | `src/game.rs:128-207` |
| 原生动作位注入 | `src/action.rs`, `src/input.rs:116-186` |
