# SPIRIT JUTSU

<h4>所谓魄术，乃是生死间淬炼之本能，于战斗中不断磨砺的獠牙。<br>An instinct tempered between life and death. A fang honed in battle.</h4>

[简体中文](README.md) | **English**

![SPIRIT JUTSU demo](demo.gif)

A personal fork of [dec32/sekiro-battle-instinct](https://github.com/dec32/sekiro-battle-instinct), focused on paper-doll damage mitigation and more flexible keybinding configuration. The in-game UI architecture is inspired by [kargoshakar/SekiroImGuiCustom](https://github.com/kargoshakar/SekiroImGuiCustom).

**Movement, deflect, sprint and action realignment are all off by default.** Set individual switches to `on` in `battle_instinct.cfg` and restart the game. Existing explicit settings still apply.

With `movement realign` enabled, unlocked movement and directional steps face the camera direction. You can enable `action realign` independently. When unlocked and without directional input, normal attacks use V6 virtual aim to follow the live camera for up to 60 frames. Directional input takes over for the rest of that attack.

## 1. MOD Overview

### 1.1 Combat-Art Keybindings

Combat arts can now be freely rebound. Go to **Skills → Combat Arts**, highlight a combat art, and press `F` to open the keybinding editor.

**Ashina Left Sidestep** and **Ashina Right Sidestep** unlock after obtaining the corresponding text on new or existing saves. Neither uses the equipped combat-art slot. Open the pause menu with `Esc`, then press `F6` to configure the left step or `F7` for the right step. Save a separate two- or three-input combo for each side, such as Left + Block and Right + Block. There are no default binds. Both moves work on the ground and face the target when locked on. Keep Left + Dodge and Right + Dodge unbound to preserve the standard steps.

Binds live in `battle_instinct_keybinds.json` at the game root. The release excludes personal profiles. **do not let an update overwrite that file if you customised your keys**. The in-game editor can create / rename / delete / apply multiple keybind saves: each save is one `battle_instinct_keybinds*.json` file at the game root, and `battle_instinct_keybinds.current` points at the active one. If the JSON is missing, the MOD creates an empty one. `battle_instinct.cfg` only supplies names and parameters, never combo binds.

![Combat-art keybinding editor](moves_en.jpg)

### 1.2 Prosthetic Keybindings

Prosthetic tools can also be freely rebound. Go to **Inventory → Prosthetic Tools**, highlight a prosthetic, and press `F` to open the editor. Both single-key and two-key triggers are supported.

![Two-key prosthetic keybinding editor](hand1_en.jpg)

![Single-key prosthetic keybinding editor](hand2_en.jpg)

### 1.3 Passive: Increased Spirit Emblem Cap

- The starting spirit-emblem cap is increased to **20**.
- Each skill that increases the emblem cap now grants **+2**, for a maximum of **30** with all relevant skills learned.
- Paper Doll Drift now grants **9** temporary emblems per use.

![Spirit-emblem cap and Paper Doll Drift](paperman.jpg)

### 1.4 Passive: Paper Doll Damage Mitigation

Incoming hit damage is divided into tiers based on its percentage of your maximum HP. When you have enough emblems, each hit spends that tier's emblem cost to reduce the hit's HP loss by **60%**.

| Damage tier | Single-hit damage as % of max HP | Effect with enough emblems |
| --- | --- | --- |
| Tier 0 | 0% (inclusive)–10% (inclusive) | No emblem cost; no mitigation |
| Tier 1 | >10%–40% (inclusive) | Spend 1 emblem; reduce this hit's HP loss by 60% |
| Tier 2 | >40%–70% (inclusive) | Spend 2 emblems; reduce this hit's HP loss by 60% |
| Tier 3 | >70%–100% (inclusive) | Spend 3 emblems; reduce this hit's HP loss by 60% |

The boundary values 10%, 40% and 70% belong to the lower tier.

Only **normal emblems** pay for mitigation. Temporary emblems (the kind refilled by the emblem-drift item) are never spent here and stay available for prosthetic tools; both the tier and the downgrade depend on the normal stock alone.

When emblems are insufficient, the following fallback rules apply:

| Current emblems | Incoming damage tier | Emblems spent | Damage reduction |
| --- | --- | --- | --- |
| 2 | Tier 3 | 2 | 30% |
| 1 | Tier 3 | 1 | 20% |
| 1 | Tier 2 | 1 | 30% |
| 0 | Any tier | 0 | None |

### 1.5 Passive: Flow

- Flow has a maximum of **10 stacks**.
- The first stack is granted after 3 perfect deflects while taking hits. After that, each additional perfect deflect within 3 seconds grants 1 stack.
- A failed perfect deflect, or more than 3 seconds without a perfect deflect, resets the stack count to zero.
- Flow reduces the posture cost of a perfect deflect.

| Flow stacks | Reduction to the deflect's posture cost |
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

> **About 110%:** the deflect costs no posture, and 10% of the posture cost it would otherwise consume is restored.

### 1.6 Passive: Deathblow Paper

A successful deathblow grants **1** paper doll. Detection uses the game's deathblow damage (damage type 5, roughly 24,000 HP damage). On first run the DLL learns the damage-type byte from deathblow samples; until then it falls back to damage size, so the first deathblow already works.

No paper dolls are gained once the normal cap is reached (vanilla behaviour); below the cap each deathblow grants 1.

```ini
deathblow paper: on
deathblow paper amount: 1
deathblow paper threshold: 10000
```

> **Note:** the MOD may take a while to load for the first time. Please be patient.

## 2. Download and Installation

### Windows installer

1. Close Sekiro and run `SpiritJutsu-Setup.exe` outside the game folder. Select a detected `sekiro.exe` or use **Browse**.
2. Select **English** or **简体中文** and click **Install**. Run it again to switch the mod interface language. Native item and skill text follows the game language.
3. Start the game normally. Keep `BI-install.json`, `BI-Setup.exe`, `BI-data` and `BI-backups` next to `sekiro.exe`. The startup check follows the active ModEngine directory and merges changed resources. Restart once more if the game already loaded older files.

The installer preserves custom settings and key bindings, backs up existing files and allocates available skill, passive and UI IDs. Incompatible resources stop the merge. See `BI-setup.log` in the game folder.

### Other loaders

The installer backs up the original `dinput8.dll`. It keeps ModEngine as `dinput8_modengine.dll` and other native x64 proxies as `dinput8_other.dll`, adding a numeric suffix if needed. Proxies that require their original filename may be incompatible. If another mod replaces the entry DLL, close Sekiro and run **Install** again.

In an existing `modengine.ini`, setup enables the override directory, disables UXM loading, and supplies `\mods` only for a missing or empty directory. It keeps the original chain path and other settings. Uninstall restores the original proxy and reverses identifiable INI changes while preserving later edits.

### Uninstall

Close the game. Run the original installer outside the game folder, select the same executable and click **Uninstall**. Only changes recorded for that installation are reversed. An earlier manual installation will be restored. Setup removes verified installation backups and empty directories it created. It preserves personal bindings and custom settings. If `BI-install.json` is missing, uninstall stops. To migrate an older `BI-data/install.json`, run **Install** once before uninstalling. If shared resources changed after installation, setup stops before overwriting them.

Older archives are on [GitHub Releases](https://github.com/JerryZ107/sekiro-paper-jutsu/releases).

## 3. Credits

- **[dec32](https://github.com/dec32)**: [Battle Instinct](https://github.com/dec32/sekiro-battle-instinct) original author — this MOD is based on their code and architecture
- **[Katalash](https://github.com/katalash)**: [ModEngine](https://github.com/katalash/ModEngine) original author — DLL and config are bundled in the release
- **H4SAKI and zpdmiller** — [Ashina Esoteric Arts Extended](https://www.nexusmods.com/sekiro/mods/1562)

  The Ashina Left Sidestep animation and its timing events come from this mod. We mirrored the original animation to create Ashina Right Sidestep and integrated both moves into our standalone combo system.

  Special thanks to the original creators for their work. All rights to these assets remain with their respective owners.

- [Tmsrise](https://github.com/tmsrise): [Sekiro Weapon Wheel](https://www.nexusmods.com/sekiro/mods/1058)
- [ReaperAnon](https://github.com/ReaperAnon): [Sekiro Hotkey System](https://www.nexusmods.com/sekiro/mods/1648)
- [Yuzheng Wu](https://github.com/Persona-woo): input-feel testing and improvements on the original
- **[kargoshakar](https://github.com/kargoshakar)**: [SekiroImGuiCustom](https://github.com/kargoshakar/SekiroImGuiCustom) — reference for the lightweight Present/ResizeBuffers hooks, WndProc + RawInput input handling, software cursor, and overlay rendering architecture
- **[rootBrz](https://github.com/rootBrz)**: [SekiroImGui](https://github.com/rootBrz/SekiroImGui) — upstream project of SekiroImGuiCustom and the original ImGui overlay implementation

See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for bundled third-party components.

## Disclaimer

Please follow the upstream repository's license and the usual Sekiro MOD conventions. This repository is a personal derivative built around a different combo philosophy. Report issues in this repository, and please do not bother the original authors.
