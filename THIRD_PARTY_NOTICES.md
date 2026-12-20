# Third-party notices

This repository bundles the following third-party components for convenience:

## ModEngine

- Author: Katalash
- Upstream: <https://github.com/katalash/ModEngine>
- Files: `third_party/modengine/dinput8_modengine.dll`, `third_party/modengine/modengine.ini`
- Note: the DLL is the original ModEngine `dinput8.dll` renamed for chain-loading. The upstream
  repository does not currently declare an explicit license; all rights remain with the author.

## Sekiro: Resurrection param package

- Files: `third_party/gameparam/gameparam.parambnd.dcx`
- Source: the local Sekiro: Resurrection installation used during development.
- Use: provides the loose `mods\param\gameparam\gameparam.parambnd.dcx` required by ModEngine
  for Paper Doll Drift. All rights remain with the Resurrection authors.

If you are a rights holder and want a bundled file removed, please open an issue in this
 repository.

## Ashina Sidestep

The local asset pack in `third_party/ashina_step` uses Sekiro 1.06 player resources, the left dodge clip and timeline from Ashina Esoteric Arts Extended 1.1 (vanilla underwater), its mirrored right step, and a transition script based on SekiroHKS. The extraction and patch sources are in `tools/ashina_step`. Check redistribution permissions before publishing these files.

## from-singleton

- Author: Dasaav
- Upstream: <https://github.com/Dasaav-dsv/from-singleton>
- License: MIT OR Apache-2.0
- Use: resolves `SprjEventFlagMan` through Sekiro's DLRF reflection table so the
  bonfire menu switches can be read without a version-specific singleton RVA.
