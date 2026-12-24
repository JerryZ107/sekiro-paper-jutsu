# 纸人术

<h4>所谓纸人术，乃是生死间淬炼之本能，于战斗中不断磨砺的獠牙。<br>An instinct tempered between life and death. A fang honed in battle.</h4>

**简体中文** | [English](README.en.md)

![纸人术演示](demo.gif)

基于 [dec32/sekiro-battle-instinct](https://github.com/dec32/sekiro-battle-instinct) 的个人衍生版，主打纸人替伤与更自由的键位配置；内置 UI 架构借鉴自 [kargoshakar/SekiroImGuiCustom](https://github.com/kargoshakar/SekiroImGuiCustom)。

**设定 → 视角选项** 中可独立切换「防御回正朝向」「移动回正朝向」「冲刺回正朝向」「攻击回正朝向」。四项默认关闭，返回游戏即生效，自动保存至 `battle_instinct.cfg`。旧配置键名继续有效。

启用移动回正朝向后，未锁定时的普通移动和有方向的垫步以镜头前方为正面。攻击回正朝向可独立开启。无锁定、无方向输入时，普通攻击起手后最多 60 帧内通过 V6 虚拟瞄准实时跟随镜头。手动输入方向会接管本次攻击。

## 一、MOD 介绍

### 1. 流派招式键位设置

流派招式现可自由设置键位。在「技能 → 流派招式」中选中对应技能，按 `F` 即可进入设置页面。

**苇名流·左侧身** 和 **苇名流·右侧身** 在新旧存档中均可用，不占流派槽。按 `Esc` 打开暂停菜单后，按 `F6` 设置左侧身，按 `F7` 设置右侧身。两侧分别设置双键或三键组合并保存，例如左方向＋防御、右方向＋防御。首次使用需自行绑定。锁定时朝向目标，未锁定时按当前朝向侧身。要保留普通垫步，请避开「左或右方向＋垫步」组合。

键位保存在游戏根目录的 `battle_instinct_keybinds.json`。发布包不含个人键位。**如果自己改过键位，解压更新时不要覆盖这个文件**。键位编辑器里可以新建/重命名/删除/应用多个键位存档，每个存档是游戏根目录下的一份 `battle_instinct_keybinds*.json`，由 `battle_instinct_keybinds.current` 指针决定当前用哪份；若 JSON 不存在，MOD 会新建一个空 JSON。`battle_instinct.cfg` 只保留名称与参数，不读取搓招键位。

![流派招式键位设置](moves.jpg)

### 2. 义手忍具键位设置

义手忍具现可自由设置键位。在「持有物品 → 义手忍具」中选中对应忍具，按 `F` 即可进入设置页面。可配置单键触发，也可配置双键触发。

![义手忍具双键触发设置](hand1.jpg)

![义手忍具单键触发设置](hand2.jpg)

### 3. 被动：纸人上限增加

- 初始纸人上限增加为 **20**。
- 纸人上限提升技能所增加的纸人上限改为 **+2**，满技能时上限为 **30**。
- 纸人漂流使用后获得的临时纸人增加为 **9**。

![纸人上限与纸人漂流](paperman.jpg)

### 4. 被动：纸人替伤

根据单次受伤的伤害占血量上限的比例划分伤害等级。纸人充足时，每次受击消耗 x 个纸人，减免本次掉血量的 **60%**。

| 伤害等级 | 单次受伤占血量上限 | 纸人充足时的效果 |
| --- | --- | --- |
| 第零等级 | 0%（含）～10%（含） | 不消耗纸人，不进行替伤减免 |
| 第一等级 | 10%（不含）～40%（含） | 消耗 1 个纸人，减免本次掉血量的 60% |
| 第二等级 | 40%（不含）～70%（含） | 消耗 2 个纸人，减免本次掉血量的 60% |
| 第三等级 | 70%（不含）～100%（含） | 消耗 3 个纸人，减免本次掉血量的 60% |

边界值 10%、40%、70% 均归入较低等级。

替伤只消耗**普通纸人**（形代）。临时纸人（血纸人，纸人漂流补充的那种）不参与替伤，会保留给义手忍具使用；分档和降级都只看普通纸人数量。

纸人不足时，按以下规则降级结算：

| 当前纸人 | 遭遇的攻击等级 | 消耗纸人 | 本次掉血量减免 |
| --- | --- | --- | --- |
| 2 | 第三等级 | 2 | 30% |
| 1 | 第三等级 | 1 | 20% |
| 1 | 第二等级 | 1 | 30% |
| 0 | 任意等级 | 0 | 无减免 |

### 5. 被动：心流

- 心流上限为 **10 层**。
- 只狼在受击时完美弹反 3 次后获得第 1 层；随后 3 秒内，每次完美弹反获得 1 层。
- 完美弹反失败，或连续超过 3 秒未完美弹反时，层数归零。
- 心流效果为完美弹反时减免本次弹反所需的躯干值。

| 心流层数 | 减免本次弹反所需躯干值 |
| --- | --- |
| 1 | 20% |
| 2 | 30% |
| 3 | 40% |
| 4 | 50% |
| 5 | 60% |
| 6 | 70% |
| 7 | 80% |
| 8 | 90% |
| 9 | 100% |
| 10 | 110% |

> **关于 110%：** 不消耗躯干值，并恢复此次弹反所需躯干值的 10%。

### 6. 被动：忍杀造纸

忍杀成功时获得 **1** 个纸人。判定依据是游戏的「忍杀伤害」（伤害类型 5，约两万点 HP 伤害）；首次运行会自动从忍杀伤害样本里学习类型字段，学习完成前用伤害大小兜底，所以第一次忍杀就能生效。

普通纸人达到上限后不再增加（和原版一致）；未满时每次忍杀 +1。

```ini
忍杀造纸: 开
忍杀造纸数量: 1
忍杀造纸阈值: 10000
```

> **PS：** MOD 初次加载可能会花上一段时间，请耐心等待。

### 7. 提前解锁心中的敌人（原生技能版）

首次击败苇名弦一郎、平田宅邸的义父或剑圣苇名一心后，即可在鬼佛处挑战对应的心中敌人，无需先打到连战最后一位。旧存档持有对应的战斗记忆或战斗残渣也会解锁。连战通关奖励仍需按原条件获得。

## 二、如何下载并使用

### 下载

| 版本 | 下载链接 |
| --- | --- |
| 简体中文版 | [battle-instinct_zh.zip](https://github.com/JerryZ107/sekiro-paper-jutsu/releases/download/nightly/battle-instinct_zh.zip) |
| English version | [battle-instinct_en.zip](https://github.com/JerryZ107/sekiro-paper-jutsu/releases/download/nightly/battle-instinct_en.zip) |

英文发行包内含英文版游戏内键位配置 UI。可在 `battle_instinct.cfg` 顶部设置 `# ui language: zh` 或 `# ui language: en` 切换界面语言。

更多版本与更新请见 [GitHub Releases](https://github.com/JerryZ107/sekiro-paper-jutsu/releases)。

### 安装

1. 完全退出游戏，将完整版压缩包内的文件一起复制到 `sekiro.exe` 旁。保留个人配置。如有其他加载器，先核对同名 DLL 的用途。
2. 正常启动游戏即可，保留 `AshinaStep.exe`，无需手动运行。搓招模组优先加载 ModEngine，随后在后台检查动作文件，先备份再追加侧身。文件没变时跳过。遇到不支持的格式或编号冲突会停止追加，详见[安装及回退说明](tools/ashina_step/install-zh.txt)。
3. 完整包附带基于复兴的纸人参数包 mods/param/gameparam/gameparam.parambnd.dcx。已有同名文件时请跳过该文件，避免覆盖其他模组的参数。纸人术按配置修改现有参数中的纸人字段。若要保留原规则，请在首次启动前将 `battle_instinct.cfg` 中的「纸人上限功能」设为「关」。

## 三、感谢

- **[dec32](https://github.com/dec32)**：[Battle Instinct](https://github.com/dec32/sekiro-battle-instinct) 原作者——本 MOD 基于其代码与架构
- **[Katalash](https://github.com/katalash)**：[ModEngine](https://github.com/katalash/ModEngine) 原作者——发行包内附带其 DLL 与配置
- **H4SAKI、zpdmiller** — [Ashina Esoteric Arts Extended](https://www.nexusmods.com/sekiro/mods/1562)

  苇名流·左侧身的动画及相关判定来源于该模组，苇名流·右侧身基于原动作镜像制作。本项目将两招适配至独立搓招系统。

  感谢原作者的创作与贡献，相关素材权利归原权利人所有。

- [Tmsrise](https://github.com/tmsrise)：[Sekiro Weapon Wheel](https://www.nexusmods.com/sekiro/mods/1058)
- [ReaperAnon](https://github.com/ReaperAnon)：[Sekiro Hotkey System](https://www.nexusmods.com/sekiro/mods/1648)
- [Yuzheng Wu](https://github.com/Persona-woo)：原版输入手感测试与改进
- **[kargoshakar](https://github.com/kargoshakar)**：[SekiroImGuiCustom](https://github.com/kargoshakar/SekiroImGuiCustom) —— 内置 overlay 的 Present/ResizeBuffers 钩子、WndProc + RawInput 输入、软件光标与轻量渲染架构参考
- **[rootBrz](https://github.com/rootBrz)**：[SekiroImGui](https://github.com/rootBrz/SekiroImGui) —— SekiroImGuiCustom 的上游项目与 ImGui overlay 实现思路

第三方组件与打包文件说明见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

## 声明

请遵守上游仓库的许可与只狼 MOD 使用惯例。本仓库仅为个人搓招理念下的衍生作品，问题请在本仓库反馈，勿打扰原作者。
