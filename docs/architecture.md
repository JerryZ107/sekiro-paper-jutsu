# 架构说明（重构后）

本项目按六个用户功能拆分，`core.rs` 只保留每帧输入编排和共享状态。

| 功能 | 模块 | 说明 |
| --- | --- | --- |
| 1. 流派招式键位 | `features/combat_art.rs` | 招式 UID、fallback、swap-out 计时、Action 注入状态、队列状态 |
| 2. 义手忍具键位 | `features/prosthetic.rs` | 忍具槽位、装备/回滚、first-key/tail 状态机、USE 注入状态 |
| 3. 纸人上限 | `features/emblem_cap.rs` + `inventory.rs` | 独立记录上限技能扫描状态，按需修正 `PlayerData+0x146` |
| 4. 纸人替伤 | `features/paper_guard.rs` + `inventory.rs` | 替伤前实时扫描，确认扣血后重新扫描并扣除普通纸人 |
| 5. 心流 | `features/flow.rs` | 完美弹反事件队列、层数/超时状态、架势返还 |
| 6. 忍杀造纸 | `features/deathblow_paper.rs` + `inventory.rs` | 伤害钩子里识别忍杀（类型 5 / 伤害阈值），tick 里按上限加纸人 |

## 共享底层

- `game.rs`：游戏指针链、`UID`/`ItemID`、`set_slot`、`ID` trait。
- `memory.rs`：上游风格的 `ReadProcessMemory` 探针与整块读取。
- `inventory.rs`：每次操作独立扫描，纸人读写不保留背包行地址或数量。
- `action.rs`：Sekiro action bitfields 和 input 三个 word 的读写助手。
- `menu_probe.rs`：菜单状态后台缓存；普通读取不再每帧 `VirtualQuery`。

## 借鉴的上游模式

- `dec32/sekiro-battle-instinct`：`game.rs` 集中游戏 ID/指针/原生函数；功能代码只消费解析后的值；输入缓冲区使用紧凑表示。
- `kargoshakar/SekiroImGuiCustom`：`IsValidReadPtr` 式探针、worker 线程一次性初始化、静态偏移缓存、只在校验/状态边沿更新。

## 扫描策略

- 上限技能由 `Emblem` 独立维护。读档、角色或背包变化时立即扫描，1 秒后再查一次。关闭菜单或实时上限变化时立即扫描，正常战斗期间不再周期性扫描技能。上限增加即时生效。未扫到的技能再用游戏物品查询核对。降低上限前须完整读取背包、找到普通纸人行，且相同技能结果持续至少 1 秒。
- 替伤通过 `read_paper_stock()` 读取当前库存。扣除时 `spend_emblems()` 重新定位、检查物品 ID 并回读数量。扫描失败就停止，避免扣错物品。
- 忍杀奖励由 `add_emblems()` 按实时上限发放。写入后重新扫描核对数量，满额和写后未确认的奖励都不会重发。
- 写入前背包暂不可读、白纸人行缺失、布局变化或上限无效时，在同一玩家的后续输入帧重试。每个奖励从识别起最多保留 500 毫秒，玩家对象消失或变化时丢弃。

## 帧路径优化（第二轮）

- `ActionFrame` 每帧只从输入读取一次，统一计算 13 个 token（11 个普通键 + q/t）的 `held/pressed`；`ComboWindow` 和 `ProstheticState` 共用，不再各自维护一套边沿状态。
- `Emblem::tick` 常规帧仅比较上限扫描条件。纸人增加和扣除使用同一把写锁，避免两次修改相互覆盖。
- 未连接手柄时，`gilrs` 只每 500ms 探测一次重连，不再每帧泵 HID 事件。
- Overlay renderer 初始化失败后设置 `RENDERER_FAILED`，避免每次 Present 重试 D3DCompile；`ResizeBuffers` 或打开 UI 时允许重试。
- 伤害钩子缓存最近一次已校验的 `damage_info` 指针，避免连续受击重复做内存探针。

## 第三轮：上游输入/配置/初始化迁移

- `DirectionBuffer` 移植上游摇杆阈值：`0.85` 普通、`0.4` 反向弹、`0.9` 旋转，并保留 neutral 状态，避免摇杆漂移产生伪方向边沿。
- 键位表曾是 `ComboTable<K,T>`（arts/tools/tools3 三张 8-bit 索引固定数组）。第五轮已换成一张统一表，见下。
- 忍具已装备在其他槽位时，优先调用原生 `set_equipped_prosthetic` 激活该槽，而不是交换背包行。
- `game.rs` 统一 `resolve_pointer_chain`，每次重新解析 PlayerIns / SprjChrDataModule。
- 启动阶段只读取/解析一次 `battle_instinct.cfg`，同一份文本传给 Emblem/Flow/PaperGuard。
- 键位不再由 cfg 提供：唯一来源是 `battle_instinct_keybinds.json`（以及玩家切换到的其他 `battle_instinct_keybinds*.json`）；缺失时新建空 JSON。发布包自带一份默认键位 JSON，玩家改过键位后更新时不要覆盖它。
- Overlay 缓存 swap-chain 尺寸和编译后的 shader bytecode，ResizeBuffers 重建 renderer 时不再重复 `D3DCompile`。

## 第五轮：统一搓招匹配（3 步被动匹配）

- `input::ComboWindow` 取代 `ArtComboWindow`：只保存最近 3 个按键（4 bit/键打包进 `u16`）与各自的按下帧号，不再保存"匹配进度"状态机。
- 每次按键边沿按长度 3 → 2 → 1 依次匹配**以本次按键结尾的连续后缀**，第一个"已绑定 + 上游键按住 + 分段窗口通过"的候选立即触发；未命中不消费任何历史，尾键自然成为下一轮首键。
- 无主动过期：`begin_frame` 只做一次 `now += 1`，窗口用按下时间戳懒判定。
- `config::ComboBindings` 是一张 4096 槽统一表（13 token × 4 bit × 3 位），值 `Release::{Art,Tool}`；招式和忍具共用，键位唯一性由插入冲突检测保证。内存从 arts/tools/tools3 三张表约 66 KB 降到 32 KB。
- 匹配窗口只有三个，且**所有键位通用**（招式与忍具共用）：`连招双键时限`（首→尾，默认 0.3s）、`连招首中时限`（默认 0.3s）、`连招中尾时限`（默认 1s）。旧键名 `rl触发时限` / `忍具触发时限` 仍被解析，作为同一个双键窗口的别名。
- 键位编辑器在「多段忍具触发时限」下方固定显示三行数值输入（双键 / 首中 / 中尾），招式与忍具编辑器都有；保存时若改过任一行，写入键位 JSON 顶层 `"combo_windows": {"pair_ms","stage_ms","tail_ms"}`，JSON 优先于 cfg 注释；没改过则不写，继续跟随 cfg。
- 键位存档：每份存档是与 cfg 同目录的一个 JSON —— 默认 `battle_instinct_keybinds.json`，新建的依次为 `battle_instinct_keybinds1.json`、`…2.json`…，命名后为 `battle_instinct_keybinds<名称>.json`。指针文件 `battle_instinct_keybinds.current`（内容是一行文件名）决定游戏读哪一份；没有指针就是默认文件。旧版 `battle_instinct_profiles/` 会在首次加载时迁移成这套命名。
- 编辑器在键位槽与键盘网格之间提供存档区：`<`/`>` 选择、名称输入 + 新建 / 重命名 / 删除 / 应用。新建 = 复制当前键位成新文件（不切换）；应用 = 改指针并热重载；重命名 = 改 JSON 文件名（若它是当前生效的，指针自动跟随）；保存只写当前生效的那一份 JSON。
- `awaiting_*` 由配置期预计算的前缀掩码（`prefix1` 位图 + `prefix2` 144 位图）判定，O(1) 位运算，不再有"有 first 就算待续"的结构性误判。
- `ProstheticState` 去掉 `tool_first/tool_middle` 及其 age、`classify_tool_tail` 等匹配代码，只保留槽位、多段锁、回默认、USE 注入；匹配结果由 `core.rs` 派发到 `arm_tool`。
- 跨类别优先级由"忍具先处理"变为"最长后缀优先"；同一串键仍不可能同时属于两类（`apply_to_config` 冲突检测）。


## 第四轮：帧率自适应计时

- `frame.rs` 的 `Frames::actual_at()` 改为 `u32` 运算并饱和，避免 `240` 帧 @ 300fps 这类长计时溢出 `u16`；`as_actual()` 统一四舍五入。
- `Framerate` 不再在 30 个采样后永久冻结：每 60 帧继续采样，并跳过 `> max(3 × 预期, 2s)` 的暂停/加载窗口，支持游戏中途开关 FPS 解锁。
- 玩家感知窗口全部按当前 FPS 缩放：`ComboWindow` 的双键/首中/中尾三个窗口、排队延迟、忍具多段锁、心流持续时间。
- 注入类帧数（`BLOCK_INJECTION_DURATION`、`ATTACK_SUPRESSION_DURATION`、`PROSTHETIC_SUPPRESSION_DURATION`、`tool_min_use`）保持游戏原生帧，不做墙钟缩放，与上游 `dec32/sekiro-battle-instinct` 一致。
- 配置中的 `*_frames` 字段仍按 60fps 存储；`Config::pair_window()/stage_window()/tail_window()/art_queue_delay()/tool_lock()` 返回 `Frames`，在计时器启动时再换算，避免启动阶段采样器尚未就绪时把窗口锁死在 60fps。

## 启动诊断与安全模式

- 启动阶段写入带步骤号的日志：`dll: DllMain ...`、`init[1]` 到 `init[11]`，分别对应启动诊断、等待游戏代码、创建 Mod（含手柄初始化）、伤害钩子、输入钩子、菜单钩子、UI、MinHook 启用等阶段。
- 12 秒 watchdog：如果 `init` 在 12 秒内没有完成，会写出最后停留的步骤号，便于区分是 `wait_for_game_code`、`Mod::new`（gilrs 手柄枚举）还是 hook 安装卡住。
- `safe_mode.enable`：只加载 DLL、写日志，跳过 chainload、所有 hook、手柄和 UI。用于确认 DLL 本身能否被游戏加载，不改变游戏行为。
- `no_gamepad.enable`：跳过 `gilrs` 初始化，键盘玩家可用；也是排查启动卡死的第一候选开关。
- 以上 marker 都放在 `sekiro.exe` 同目录。

## 已移除的实验性 FPS 解锁

- 游戏侧 `fps_offset` / `speedfix` 补丁容易与显示器刷新率、垂直同步、全屏模式冲突（例如 180Hz 下 120fps 会 3:2 抽帧），已从主线移除。
- 同时移除 `frame_perf` 采样/诊断；只保留 P0 的 MOD 内部计时缩放，它不写游戏内存、不改 `Present` 同步参数、不改刷新率。

## UI/Overlay Ablation Test

- `disable_overlay.enable`: skip `ui::start`, so no `Present`, `ResizeBuffers`, `Present1`, `GetRawInputData`, `SetCursorPos`, `ClipCursor` or `WndProc` hooks and no CPU painter.
- Combat hooks (`process_input`, damage reaction, menu dialog) stay enabled.
- Use it to distinguish overlay/Present-path stutter from the game/Windows exclusive-fullscreen path: if the stutter disappears, investigate the overlay; if it remains, the display path is responsible.

## 启动时刷新显示状态

- 首次检测到玩家输入处理和角色数据后等待约 10 秒。随后最多等待 30 秒，在游戏处于前台、窗口可见且编辑器关闭时触发一次。
- 游戏窗口线程连续处理两条 WM_SIZE 消息，先通知最小化，再按当前客户区尺寸通知恢复。游戏自行处理显示资源。Mod 不切换前台，不实际最小化，不修改帧率和刷新率。
- 游戏目录放置 `disable_auto_alt_tab.enable` 或 `disable_d2.enable` 可关闭。依赖输入与窗口 Hook，关闭 overlay 也会停用。旧版 PowerShell 切窗脚本不再使用。
