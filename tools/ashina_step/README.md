# 苇名流·左侧身与苇名流·右侧身

## 可选的复兴原生技能栏补丁（待实机验收）

两个公共事件各自等待一本秘籍，读档时已有秘籍也会触发。只补发缺少的技能，不移除既有技能或消耗秘籍。

| 秘籍 | 公共事件 | 检查与发放 |
|---|---|---|
| 苇名流秘籍 2922 | 16161981 | 分别检查虚拟武器 675000、676000，补发技能 680、690 |
| 秘传·苇名无心流秘籍 2924 | 16161982 | 已有一心虚拟武器 673000、武技 6100 或原生奖励物品 2462 时跳过，否则发放技能 660 |

原生模式下 F6/F7 和侧身搓招按当前角色已学的左右侧身分别判断。换档保留按键配置。技能栏使用苇名十字斩图标，选中后按 F 配置，不切换武技槽。基础动作包独立安装时不要求习得技能。

### 常时效果

公共事件 16161983 在每次载入角色后补齐缺少的开局效果，然后等待持有血烟术（物品 2100，奖励表 2080）。首胜天守阁弦一郎获得血烟术时发放心流，已有血烟术的旧档在加载时补发。其他模组若改变血烟术的取得时机，心流也会跟随变化。

| 名称 | 技能 / 虚拟武器 | 取得条件 | 图标来源 |
|---|---|---|---|
| 纸人替伤 | 606 / 660900 | 开局 | 忍者之恶业·身业 |
| 夺魄 | 607 / 661000 | 开局 | 躯干吐息·阳 |
| 心流 | 608 / 661100 | 持有血烟术 | 流水 |

三项技能只复用图标，不继承图标来源的效果。纸人替伤和夺魄沿用现有纸人减伤和忍杀造纸设置。如果使用事件 16161888 发放纸人，应保持 DLL 的忍杀造纸关闭，避免重复。原生模式在处理弹反前检查当前角色的心流技能，未习得时不会叠层或减免躯干伤害。

### 本地安装与更新

在游戏关闭时备份游戏文件和存档。需安装基础动作包及 AshinaStep.exe。用 PowerShell 7.2+ 在仓库根目录构建并配置本地依赖，示例中的游戏目录需按实际安装位置调整。

```powershell
$game = 'D:/game/steam/steamapps/common/Sekiro'
$helper = Join-Path $game 'BI-native'
New-Item -ItemType Directory -Force -Path $helper
Copy-Item 'tools.must-gitignore/3-DSA 4.9.9/SoulsFormats.dll' $helper
$defs = 'Smithbox/src/Smithbox.Data/Assets/PARAM/SDT/Defs'
Copy-Item "$defs/SkillParam.xml","$defs/EquipParamWeapon.xml","$defs/ItemLotParam.xml" $helper
Set-Content "$helper/pwsh.txt" (Get-Command pwsh).Source
cargo build --release
if ($LASTEXITCODE -eq 0) { Copy-Item target/release/sekiro_battle_instinct.dll "$game/dinput8.dll" }
```

启动时按 ModEngine 配置检测目录及文件。变化时 DLL 调用内嵌的 build_native_skills.ps1 生成差异，连同动作补丁一起检查、备份并发布。缺少覆盖文件时从游戏目录中解包的原版资源生成，支持简中、繁中、英文、日文和泰文。无法取得基础参数或公共事件、编号冲突时停止，查看 battle_instinct_step.log。首次合并若晚于游戏资源加载，请重启。更新 PowerShell 路径时同步更新 pwsh.txt。

只识别并迁移本项目已知的旧版移除循环。旧标记 mods/event/bi-ashina-book.flag 已停用。回退时退出游戏，还原 DLL、事件、参数、文本并移除本次新增文件。存档会保存技能，恢复旧存档会丢失之后的进度。

实机验收覆盖两本秘籍的不同获得顺序、旧档补发、已学一心不重复发放、无秘籍的已学角色保留侧身、左右侧身分别配置和换档。

## 基础动作包的游玩与安装

使用只狼 1.06。新旧存档都能使用，不改存档、技能树或已装备的流派招式。按 Esc 打开暂停菜单后，按 F6 设置左侧身，按 F7 设置右侧身。两侧分别设置双键或三键组合，例如左方向＋防御、右方向＋防御。首次安装默认没有键位。方向用于匹配搓招，动作始终沿原侧身的轨迹播放。锁定时先朝向敌人。普通左右垫步均走原版分支，请为它们保留方向＋垫步的组合。

请按[安装说明](install-zh.txt)操作。完整包正常启动游戏即可。搓招 DLL 先链式加载 ModEngine，成功后再用独立后台线程调用 AshinaStep.exe 的 --prepare 模式，工具只向本次备份目录写入暂存结果。准备超过 8 秒会停止。DLL 校验原件后逐个替换，写入失败时尝试回退。文件和配置没有变化时直接跳过。

安装器只读取指定加载目录中下表四个文件。逐个文件检查，已有文件作为基础，缺少的文件才用随包模板。已有动画、事件或脚本无法兼容时停止安装。没有根据模组名执行的分支。旧版整包已覆盖的动作需要先从用户自己的备份恢复，安装器无法推断已丢失的改动。

行为图支持两种基座。原版 1.06 二进制 `Behaviors\c0000.hkx` 仍按相同布局追加，保留既有 DATA，扩展绑定和垫步列表。复兴等模组使用的 Havok XML 行为图 `Behaviors\c0000.xml` 走语义追加：在 `GroundStep Selector` 末尾加入第 6、7 项，对应 `animId` 213305、213306；追加两条动画名并克隆对应的 clip generator 与包装器；把变量 137 `Selector_GroundJumpType` 的上限抬到 7。XML 只在原字节上做必要的插入和替换，不改写其余内容。脚本要求可识别的 UTF-8 源码和原有地面垫步结构。支持相同版本重复安装，备份位于游戏根目录的 BI-step-backup 下。安装器不写其他模组的参数、键位和存档。

| 涉及文件（相对 mods） | 变化 |
| --- | --- |
| chr/c0000_a000_hi.anibnd.dcx | 新增取自苇名流 a000_213303.hkx 的左侧身 a000_213305.hkx 和镜像 a000_213306.hkx |
| chr/c0000.anibnd.dcx | 在 a00.tae 中新增 213305 和 213306，保留各自的 41 个事件及分组，仅缩短无敌窗口 |
| chr/c0000.behbnd.dcx | 为 GroundStep 追加两个选项和动画绑定，将变量 137 的上限扩到 7 |
| action/script/c0000_transition.hks | 在地面垫步的验证和执行分支识别搓招信号 |

## 实现

左右侧身的 TAE 954 事件（参数 6、7、2）均从 0 秒开始，结束时间由 44/60 秒改为 22/45 秒（约 489 毫秒），去掉末尾三分之一。按时间计算，不取整到帧。原版垫步、位移和取消时机保持不变。安装器只会升级与原版侧身模板完全一致的旧时间轴。已升级的时间轴会跳过，其他同编号改动仍按冲突处理。

XML 合并以结构和绑定校验定位锚点：唯一的 `a000_213303` clip、唯一的 `GroundStep_L_CMSG` 包装器、包含它的 `GroundStep Selector`，以及把 `selectedGeneratorIndex` 绑定到变量 137 的绑定集。已检测到完整侧身时原样返回；目标编号、动画名或包装器被别的改动占用时停止。合并后会重新解析 XML，核验新增入口可从选择器到达且既有动画名和选择器项未变。实机加载、无敌窗口与取消手感仍需按下面的验收步骤测试。

启动时的后台修补是异步的：文件写入成功不代表当前进程一定来得及加载它。DLL 只在追加失败时立即弹出警告框。若启动期间确实改写了文件，则在进入可操作状态后读取当前进程的 `SprjChrTimeActModule` 已加载动画表：同时存在 `213305`、`213306` 记为本次生效，不弹窗；缺少任一条才弹窗提示本次仍在使用旧缓存，修补已写入、下次启动生效。成功写入不再仅凭耗时推断失效。

编辑器使用虚拟 UID 9901（左）和 9902（右），支持现有的冲突检测、方案切换和禁用。运行时匹配到 Release::Sidestep 后跳过背包和换装，只在当前帧同时置位输入通道 22 和 23（左）或 22 和 24（右）。角色脚本通过 env(1108, index) 读取持续时间。两通道均有效、满足地面待机或取消条件并通过武器和区域限制时，选择 Selector_GroundJumpType = 6 或 7，触发 W_GroundStep。普通垫步沿用原分支，左右索引仍为 3 和 4，对应原版 213303 和 213304。当前实现不缓冲被动作硬直拒绝的侧身。

mirror.py 针对指定版本的 HKX，按 Master 骨架的局部坐标轴变换 146 条轨道，交换左右骨骼，保留刀鞘等非成对挂点。逐点变换压缩四元数和位移控制点，同时镜像 71 帧根运动的横向分量和偏航。保留原时间节点与精度，连续镜像两次必须逐字节还原。

## 重建与验证

使用 `just pack` 构建包含 .NET 10 运行时的 Windows x64 安装器。仅生成安装器可运行 `./tools/ashina_step/package.ps1`。资源模板来自 third_party/ashina_step，发布包不会把这些模板直接放入 mods。运行 `python tools/ashina_step/test_install.py <游戏目录> <兼容的未安装侧身的基础模组目录>` 可在临时目录测试两个语言版本的压缩包、全新安装、冲突保护和重复安装。基础目录需含原有的 c0000_transition.hks 源码。

仅重新提取时需要解包的原版 1.06 游戏、Ashina Esoteric Arts Extended 1.1（vanilla underwater）、本地 SekiroHKS 原版脚本、Smithbox 的 Andre.SoulsFormats 及依赖、.NET 10、Python 3。脚本模拟测试另需 lupa。请从仓库根目录执行，输出到新的空目录。

```powershell
$game = 'D:\game\steam\steamapps\common\Sekiro'
$source = 'D:\game\mod\Ashina Esoteric Arts Extended (vanilla underwater)-1562-1-1-1690523607'
$out = 'target/ashina-rebuild'
./sekmod-tools/dotnet10/dotnet.exe run --project tools/ashina_step -c Release -- $game $source $out
python tools/ashina_step/transition.py target/ref_sekirohks $out
python tools/ashina_step/test_transition.py target/ref_sekirohks $out
cargo test --workspace
```

工具会重新读取压缩包，比较原版和新增动画事件，并沿行为图的八个分支检查动作编号、指针和动画路径。Lua 5.1 测试模拟环境调用，覆盖锁定和未锁定侧身、强制蹲伏、单通道信号、普通四方向和无方向垫步。确认后将输出目录下的 chr 和 action 更新到 third_party/ashina_step，再运行 `just dist`。

实机验收时分别加载新档和旧档，取得可使用楔丸的控制权后测试。分别检查 F6 和 F7 的保存和重载、普通锁定左右垫步、锁定与未锁定侧身、受击判定、后续攻击和原武技槽。脚本模拟无法验证游戏实际加载、位移和受击时机。
