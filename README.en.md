# SpiritJutsu

<h4>所谓魄术，乃是生死间淬炼之本能，于战斗中不断磨砺的獠牙。<br>An instinct tempered between life and death. A fang honed in battle.</h4>

[简体中文](README.md) | **English**

## 1. MOD Changelog

![SpiritJutsu changelog](announcement_en.jpg)

![Combat art combo input settings](combat_arts_en.jpg)

![Prosthetic tool combo input settings](prosthetic_en.jpg)

![Two-key prosthetic combo input](prosthetic_combo_en.jpg)

![Prosthetic keybinding profiles](prosthetic_profiles_en.jpg)

## 2. Download

Download the installer below from [GitHub Releases](https://github.com/JerryZ107/sekiro-spirit-jutsu/releases), and install it to the folder that contains `sekiro.exe`.

![Installer](install.jpg)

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
- **[Sekiro: Resurrection](https://github.com/SekiroResurrection/Sekiro-Resurrection)**: we referenced its in-game mechanic implementations, including paper-doll grants and Inner enemy unlocks

See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for bundled third-party components.

## Disclaimer

Please follow the upstream repository's license and the usual Sekiro MOD conventions. This repository is a personal derivative built around a different combo philosophy. Report issues in this repository, and please do not bother the original authors.
