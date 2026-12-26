# 代码地图（code-review-graph）

> 基线：`1b7df0e`（master），2026-12-17 用 code-review-graph 生成。
> 手工维护的设计/历史说明见 [architecture.md](architecture.md)。本页是图谱导航：**代码在哪、从哪进、谁连着谁**。

## 产出物与刷新

| 产出 | 位置 | 说明 |
| --- | --- | --- |
| 图谱数据库 | `.code-review-graph/graph.db` | SQLite，节点/边/流程/社区 |
| 交互式图 | `.code-review-graph/graph.html` | 全量 1010 节点，浏览器打开，可搜索、缩放、点击 |
| 自动 wiki | `.code-review-graph/wiki/index.md` | 6 个社区页，按社区列成员/文件/行号，不含分析 |
| 忽略配置 | `.code-review-graphignore` | 排除 `/tools.must-gitignore/**`（本地第三方工具，非本仓库源码） |

`.code-review-graph/` 已由内部 `.gitignore`（`*`）忽略，不进 git；`.code-review-graphignore` 是仓库配置，应保留/提交。

```powershell
$crg = "$env:USERPROFILE\.local\bin\code-review-graph.exe"   # 本机 CLI 不在 PATH
& $crg update --repo .        # 增量：只重解析改过的文件
& $crg build --repo .         # 全量重建
& $crg visualize --repo .     # 重写 .code-review-graph/graph.html
& $crg wiki --repo . --force  # 重写 .code-review-graph/wiki/
```

重建后需重跑 `visualize` / `wiki`。MCP 工具（`build_or_update_graph_tool` 等）读写同一个图谱。

**本次口径**：48 个文件、1010 个节点（703 Function / 172 Test / 87 Class / 48 File）、9999 条边（CALLS 6786 / TESTED_BY 1630 / CONTAINS 962 / IMPORTS_FROM 562 / REFERENCES 30 / IMPLEMENTS 24 / INHERITS 5）、106 条流程、6 个社区。
索引范围：`src/` 35 个 `.rs`、`version/src/` 2 个 `.rs`、`tools/` 11 个脚本；`tools.must-gitignore/` 已被排除；`docs/` 的 Markdown 不在图谱内。

## 一眼看完

| 部分 | 路径 | 说明 |
| --- | --- | --- |
| 主 MOD DLL | [src/](../src) | `dinput8.dll` 代理（crate `sekiro-battle-instinct`）：启动装配、hook、六项战斗功能、Overlay UI |
| 早期加载 DLL | [version/src/](../version/src) | `version.dll` 代理：最早启动控制台，并在后台跑纸人参数自动补丁 |
| 工具脚本 | [tools/](../tools) | 探针/注入/补丁/发布辅助（6 py + 4 ps1 + 1 C#） |
| 调研文档 | [docs/](.) | 功能、逆向调研与历史决策（不进图谱） |

## 四条主干

### 1. 启动：`dinput8.dll` → `modify()`

`DllMain`（[src/lib.rs](../src/lib.rs)）只做最小工作（logger、控制台诊断），随后起 worker 线程做 chainload 和真正的初始化：

```mermaid
flowchart TD
  D[<b>DllMain</b> src/lib.rs] --> L["logger::init"]
  D --> B["boot::on_dinput_attach"]
  D --> T["worker thread"]
  T --> CL["chainload(dinput8_*.dll)"]
  T --> M["<b>modify()</b> src/lib.rs"]
  M --> W["wait_for_game_code()"]
  M --> N["<b>Mod::new</b> src/core.rs"]
  N --> CFG["config / bindings / frame / inventory / device<br/>features::*::from_text"]
  M --> H["安装 hook"]
  H --> H1["flow::install_damage_hook<br/>→ damage_reaction_detour"]
  H --> H2["process_input detour<br/>→ lib.rs::process_input"]
  H --> H3["facing_probe::install<br/>→ CAMERA_UPDATE"]
  H --> H4["game_menu::install_hooks"]
  H --> H5["ui::start → game_overlay::install<br/>Present / Present1 / ResizeBuffers / RawInput / Cursor / WndProc"]
  M --> E["MinHook::enable_all_hooks()"]
```

Hook 一览：

| 目标 | 安装处 | detour | 作用 |
| --- | --- | --- | --- |
| `process_input` | `lib.rs` `modify()` | `lib.rs::process_input` | 每帧输入编排：原函数之前跑 `Mod` 逻辑，之后处理 pretend-W |
| 玩家伤害反应 | `features/flow.rs::install_damage_hook` | `features/flow.rs::damage_reaction_detour` | 纸人替伤、忍杀造纸、心流共享的伤害事件源 |
| 相机更新 | `features/facing_probe.rs::install` | `facing_probe` 内部 | 取相机 yaw，供锁定视角朝向构造虚拟目标 |
| 锁目标管理器更新 | `features/facing_probe/pseudo_lock.rs::install` | `pseudo_lock` 内部 | 无真实锁定时写入虚拟锁定目标（玩家伪锁定） |
| 主菜单 dialog ctor | `game_menu.rs::install_hooks` | `game_menu` 内部 | 读主菜单选中项 UID，供键位编辑器绑定 |
| Present / Present1 / ResizeBuffers / GetRawInputData / SetCursorPos / ClipCursor / WndProc | `ui/game_overlay.rs::install` | `ui/game_overlay.rs` | Overlay 渲染与鼠标键盘路由 |

诊断 marker（放在 `sekiro.exe` 同目录，见 `lib.rs`）：`safe_mode.enable`、`no_gamepad.enable`、`disable_damage_hook.enable`、`disable_overlay.enable`、`disable_gameplay_logic.enable`、`facing_probe.enable`、`facing_hold.enable`、`facing_dump.enable`、`facing_anim.enable`、`facing_off.enable`。

### 2. 每帧：`process_input` detour → `Mod::process_input`

```mermaid
flowchart TD
  PI["<b>process_input detour</b> src/lib.rs:497"] --> T1["FRAMERATE.tick()"]
  PI --> T2["facing_probe::tick()"]
  PI --> G{"游戏逻辑开着<br/>且 overlay 未打开?"}
  G -->|是| MP["<b>Mod::process_input</b> src/core.rs:283"]
  G -->|否| CW["Mod::cancel_pretend_w()"]
  MP --> F1["emblem.tick · flow.tick · deathblow_paper::tick"]
  MP --> F2["读方向/手柄 → ActionFrame → ComboWindow<br/>3→2→1 最长后缀匹配"]
  F2 --> F3["Release::Art → 流派招式"]
  F2 --> F4["Release::Tool → prosthetic.arm_tool"]
  MP --> F5["义手忍具状态机 / 招式排队注入 / 伪锁定开关"]
  PI --> ORIG["PROCESS_INPUT_ORIG(input_handler, arg)"]
  ORIG --> AFTER["Mod::after_process_input()"]
```

`Mod::process_input` 的编排顺序：
1. `bindings::take_reload_request()` → 热重载键位 JSON、刷新可用绑定。
2. `emblem.tick()` → `flow.tick()` → `deathblow_paper::tick()`（帧驱动功能）。
3. 方向键/手柄 → `ActionFrame`（边沿一次计算给所有模块）→ `ComboWindow` 统一匹配。
4. 命中 `Release::Art(uid)` 交招式状态机；命中 `Release::Tool(uid)` 交忍具状态机 `prosthetic.arm_tool`。
5. 伪锁定开关转入 `pseudo_lock`、义手忍具 per-frame 副作用、招式排队/抑制/注入。

### 3. 伤害：`damage_reaction_detour`

```mermaid
flowchart TD
  D["damage_reaction_detour<br/>src/features/flow.rs:158"] --> A["game::player_chr_data_module()<br/>读 HP / 架势（前）"]
  A --> B["deathblow_paper::observe_damage(damage_info)<br/>忍杀造纸"]
  B --> C["paper_guard::prepare_damage(damage_info, hp_before)<br/>纸人替伤"]
  C --> O["DAMAGE_HOOK_ORIG(...) 原函数"]
  O --> F["paper_guard::finish_damage(...)"]
  O --> E["push_damage_event(...)<br/>心流 Flow::tick 消费"]
```

### 4. UI / Overlay

- `ui::start`（[src/ui/mod.rs](../src/ui/mod.rs)）：`i18n::set_lang` → 初始化 `UI_STATE` → `paint_worker::start()` → `game_overlay::install()`。
- 线程分工：
  - **CPU 绘制线程** `ui/paint_worker.rs`：`Editor` 快照 → `UiPainter::draw_ui`（GDI 画到 DIB → BGRA）→ 发布 generation。
  - **Present 线程** `ui/overlay_render.rs`：generation 变了才上传纹理，画一个 textured quad；`ResizeBuffers` 时重建 renderer。
  - **输入 detour**（`ui/game_overlay.rs` + `ui/mod.rs`）：`GetRawInputData` / 鼠标 / 键盘 → `click_action` 等路由到编辑状态。
- `ui/editor.rs`：编辑器状态、布局 `layout`、键位格/存档/模态框；全仓库最大文件（139 个符号、33 个测试）。
- `ui/render.rs`：`UiPainter` 的 GDI 绘制。`UiPainter::draw_ui` 一个节点出度 219，是图谱最大扇出。
- `ui/i18n.rs`：中英文文本 `pick`；`ui/game_overlay.rs`：Present/WndProc/cursor hooks；`ui/overlay_render.rs`：D3D11 shader/纹理。

## 功能 → 模块

| 功能 | 主模块 | 入口 / 配套 | 备注 |
| --- | --- | --- | --- |
| 流派招式键位 | [combat_art.rs](../src/features/combat_art.rs) | `core.rs` 编排；键位来自 `config` / `bindings` / `input` | UID 常量、`art_fallback`、`CombatArtState`、`Countdown` |
| 义手忍具键位 | [prosthetic.rs](../src/features/prosthetic.rs) | `core.rs` → `prosthetic.arm_tool`；`tick_frame` | 匹配在统一 `ComboWindow`；本模块保留槽位/多段锁/USE 注入 |
| 纸人上限 | [emblem_cap.rs](../src/features/emblem_cap.rs) + [inventory.rs](../src/inventory.rs) | 每帧 `emblem.tick()` | 基础 20、5 个上限技能各 +2、写 `PLAYER_EMBLEM_CAP_OFFSET` |
| 纸人替伤 | [paper_guard.rs](../src/features/paper_guard.rs) + `inventory.rs` | 伤害钩子 → `prepare_damage` / `finish_damage` | 出度热点 `prepare_damage`（34）；只扣普通纸人 |
| 心流 | [flow.rs](../src/features/flow.rs) | 同一个 damage hook 推事件 → `Flow::tick` | 完美弹反叠层、超时、架势返还 |
| 忍杀造纸 | [deathblow_paper.rs](../src/features/deathblow_paper.rs) + `inventory.rs` | `observe_damage`（伤害钩子）→ `tick` 加纸人 | 类型 5 / 伤害阈值识别忍杀 |
| 锁定视角朝向 | [facing_probe.rs](../src/features/facing_probe.rs) + [pseudo_lock.rs](../src/features/facing_probe/pseudo_lock.rs) | `CAMERA_UPDATE` hook；锁目标管理器更新 `0x1409C5FE0` hook | 无真实锁定时伪锁定到镜头前方虚拟目标；锁定视角朝向、冲刺回正、防御回正独立配置 |

## 共享底层

| 文件 | 职责 |
| --- | --- |
| [lib.rs](../src/lib.rs) | DLL 入口、`DirectInput8Create` 代理、chainload、`modify()` 装配、`process_input` detour |
| [core.rs](../src/core.rs) | `Mod` 全部运行时状态与每帧编排（`process_input` 出度 125） |
| [config.rs](../src/config.rs) | `Config` 解析、统一 `ComboBindings` 4096 槽表、`ComboWindows`（pair/stage/tail） |
| [bindings.rs](../src/bindings.rs) | 键位 JSON 存档/切换/迁移/快照与热重载（90 符号） |
| [binding_validation.rs](../src/binding_validation.rs) | 键位冲突校验（`validate_scheme` / `validate_candidate`） |
| [input.rs](../src/input.rs) | `ActionFrame` / `ComboWindow` / `ArtToken` / `DirectionBuffer`（74 符号） |
| [frame.rs](../src/frame.rs) | `Frames` 帧数换算 + `Framerate` 实时采样（`FRAMERATE.tick()`） |
| [inventory.rs](../src/inventory.rs) | 单次遍历背包扫描 + 缓存快照，共享给 emblem_cap / paper_guard / deathblow_paper |
| [game.rs](../src/game.rs) | 游戏地址常量、指针链、UID/ItemID、原生调用（`set_slot` 等） |
| [memory.rs](../src/memory.rs) | 轻量指针校验与读取 |
| [device.rs](../src/device.rs) | 键盘状态、物理 W 追踪、gilrs 手柄 |
| [menu_probe.rs](../src/menu_probe.rs) | 主菜单状态后台缓存 + `menu_close_generation` |
| [game_menu.rs](../src/game_menu.rs) | 主菜单 hook、读选中项 UID |
| [action.rs](../src/action.rs) | Sekiro action bitfields 助手（`strip_input` / `or_input`） |
| [hook_util.rs](../src/hook_util.rs) | MinHook 重试封装 `create_hook_with_retry` |
| [boot.rs](../src/boot.rs) / [load_console.rs](../src/load_console.rs) / [logger.rs](../src/logger.rs) / [cfg_meta.rs](../src/cfg_meta.rs) | 启动诊断、加载控制台、日志、cfg 元信息 |
| [window_focus_script.rs](../src/window_focus_script.rs) | 启动后调用 `tools/auto_alt_tab.ps1` |

### `version.dll` crate

- [version/src/lib.rs](../version/src/lib.rs)：转发系统 `version.dll` 导出；`DllMain` 里 `boot::on_early_attach` + 后台线程 `paper_auto::run`。
- [version/src/paper_auto.rs](../version/src/paper_auto.rs)：`include_str!` 嵌入 `tools/patch_paper_params.ps1`，在游戏读取 param 前自动打纸人参数补丁（指纹检查 + 日志）。

### `tools/`

| 文件 | 用途 |
| --- | --- |
| [param_probe.ps1](../tools/param_probe.ps1) | gameparam 只读探测：list / rows / show / refs / diff |
| [patch_paper_params.ps1](../tools/patch_paper_params.ps1) | 纸人 param 一次性补丁（`-Apply` / `-Revert`），被 `version::paper_auto` 嵌入 |
| [emevd_probe/Program.cs](../tools/emevd_probe/Program.cs) | EMEVD（地图事件脚本）只读查 id / 打印事件指令流 |
| [auto_alt_tab.ps1](../tools/auto_alt_tab.ps1) | 启动后窗口重置（Alt+Tab 等价），由 `window_focus_script.rs` 启动 |
| [make_bat.ps1](../tools/make_bat.ps1) | 生成自解压一键脚本 |
| [sek_probe.py](../tools/sek_probe.py) | 只读进程内存字段探针 |
| [sek_inject.py](../tools/sek_inject.py) | 游戏运行中的外部写入实验（单机校准用） |
| [sek_module_probe.py](../tools/sek_module_probe.py) | 定位转身动作历史所在模块 |
| [sek_turn_probe.py](../tools/sek_turn_probe.py) | 转向接口探测（默认只读） |
| [sek_turn_test.py](../tools/sek_turn_test.py) | 单次转向实验 |
| [sek_auto_counter.py](../tools/sek_auto_counter.py) | 行走中的全自动转身实验 |

## 图谱视角

### 社区（按目录聚类、自动命名）

| 社区 | 节点 | 内聚度 | 实际范围 |
| --- | --- | --- | --- |
| `src-parse` | 452 | 0.234 | `src/` 顶层公共核心（lib/core/config/bindings/input/inventory/game/frame/device/…） |
| `ui-profile` | 250 | 0.221 | `src/ui/` 编辑器 + overlay |
| `features-damage` | 174 | 0.179 | `src/features/` 功能模块 |
| `tools-write` | 73 | 0.169 | `tools/` 脚本 |
| `src-system` | 9 | 0.114 | `version/src/` 早期加载 DLL |
| `emevd-probe-program` | 4 | 0.189 | `tools/emevd_probe/Program.cs` |

> `src-parse` 是自动命名，内容是 `src/` 顶层核心，**不是**一个 parser 模块；`features-damage` 也不止伤害功能。

跨社区 CALLS 只有两对：`src-parse → features-damage` 88 条（编排层调功能）、`src-parse → ui-profile` 42 条（UI 用 bindings/config 等）。方向符合分层，没有反向环；工具的 "high coupling" 警告只是阈值提示。

### 热点（非测试节点，按出度）

| 符号 | 位置 | 出度 | 说明 |
| --- | --- | --- | --- |
| `UiPainter.draw_ui` | `src/ui/render.rs:128` | 219 | 画整个面板，改绘制先看它 |
| `Mod.process_input` | `src/core.rs:283` | 125 | 每帧编排总入口 |
| `modify` | `src/lib.rs:315` | 110 | 启动装配总入口 |
| `click_action` | `src/ui/mod.rs:396` | 81 | 编辑器点击路由 |
| `UiBindings.write_to` | `src/bindings.rs:271` | 78 | 写键位 JSON |
| `layout` | `src/ui/editor.rs:1102` | 71 | 编辑器布局 |
| `OverlayRenderer.new` | `src/ui/overlay_render.rs:89` | 62 | D3D11 资源初始化 |
| `prepare_damage` | `src/features/paper_guard.rs:192` | 34 | 纸人替伤预备 |
| `damage_reaction_detour` | `src/features/flow.rs:158` | 31 | 伤害钩子入口 |

被调用最多的是构造器/基础工具：`Rect::new`（入度 46）、`Frames.standard`（45）、`load_console::print_line`（45）、`i18n::pick`（45）、`ComboWindow.new`（35）、`UiPainter.text`（31）。这些是扇入热点，改动影响面大。

### 关键流程（共 106 条，按 criticality 取前 15）

| 流程入口 | 节点数 | criticality | 所属 |
| --- | --- | --- | --- |
| `game_wndproc` | 101 | 0.717 | UI 输入 |
| `on_key` | 68 | 0.716 | UI 键盘 |
| `process_input` | 95 | 0.711 | 主 MOD 每帧 |
| `DllMain` | 112 | 0.709 | 启动 |
| `on_mouse_click` | 70 | 0.701 | UI 鼠标 |
| `tick` | 18 | 0.696 | 功能 tick（多个同名入口） |
| `handle_click` | 68 | 0.691 | UI 点击 |
| `damage_reaction_detour` | 38 | 0.680 | 伤害事件 |
| `paint_loop` | 13 | 0.677 | CPU 绘制线程 |
| `click_key` | 12 | 0.644 | 键位格 |
| `validate_scheme_set` | 4 | 0.642 | 键位校验 |
| `present_detour` | 19 | 0.638 | D3D Present |
| `present1_detour` | 19 | 0.638 | D3D Present1 |
| `read_stock` | 11 | 0.611 | 纸人库存 |
| `paint` | 17 | 0.587 | Overlay 绘制 |

## 使用图谱

- MCP：`get_minimal_context_tool(task)` 起步；`list_communities_tool` / `list_flows_tool` / `get_flow_tool(flow_name=…)`；`query_graph_tool(pattern="callers_of" | "callees_of" | "tests_for" | "path_to", target=…)`；`get_impact_radius_tool(changed_files=[…])`；`semantic_search_nodes_tool(query=…, include_source=True)`。
- 浏览器：直接打开 `.code-review-graph/graph.html`。
- 自动 wiki：`.code-review-graph/wiki/index.md`（每社区一页，成员清单级别）。

## 读图注意

- `CALLS` 共 6786 条：direct 1492、unresolved 5294。Rust 同名方法/宏/泛型多，**同名匹配不等于真实调用**；精确影响分析用 `query_graph_tool(resolution="direct")` 或直接读源码。
- 社区是目录聚类（内聚度 0.11–0.23），不是语义模块；名字只是目录 slug，别按名字猜职责。
- 图谱不索引 Markdown；功能设计口径以 [architecture.md](architecture.md) 和 `docs/` 调研文档为准。
- 未生成 embeddings（未安装 sentence-transformers），语义搜索目前走 FTS 关键词。
- 未生成 SVG（`visualize --format svg` 需要 matplotlib，即 `code-review-graph[eval]`，本机未装）。
