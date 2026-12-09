# Roadmap

What EMI for Horizon does today is in the [README](README.md). This file is what is not done yet.

## Needs checking (written, not seen working)

- [ ] Recipes of other mods: the `datapack_sync` hook and generic JSON recipe parser compile and the
      game starts with them, but no third-party content mod with custom machine recipes was available
      for visual inspection yet.
- [ ] A build for stock Horizon (no Mors fork): untested. Blocked while the SDK for it cannot be
      fetched; the code uses only the public mod API, so it should build by moving `[native] horizon`.
- [ ] Cheat mode in creative mode (direct creative give path): only the `/give` path was tried in
      survival as an operator.
- [ ] The Build button of the Mors launcher with a packed `.hmod` (tested on the dev build with the
      same pin).

## Recipes

- [ ] Choice of an alternative recipe inside the Recipe Tree / BoM view (it selects a deterministic
      inventory-aware crafting recipe automatically; the BoM view shows flat raw/missing/leftover
      totals rather than an interactive node-by-node tree graph).
- [ ] Fluids: fluid inputs and outputs in recipe views and fluid containers.
- [ ] Loot and world recipes: block drops, mob drops, chest loot (the client API has no loot table
      access).
- [ ] The `+` button on non-crafting views (furnace, stonecutter, smithing table menus).
- [ ] Tags that no recipe names: the API cannot list tags, so tag search and the tags tab include
      only tags mentioned in recipe files.

## Panel and interface

- [ ] Dedicated left-hand favourites sidebar (favourites currently lead the right-hand item list and
      can be filtered with `*`).
- [ ] Item list in creative-tab order (no API for creative tabs).
- [ ] Creative mode: Horizon's built-in item panel currently hides beside the creative screen.
- [ ] Rebindable keys (`A`, `R`, `U` are fixed: Horizon's panel reports raw keys, not key mappings).
- [ ] Translations beyond English and Russian.

## Releases

- [x] A packed `.hmod` on GitHub Releases for the Mors pin, and a note on which pin a player needs (`v0.2.0`).
- [ ] Make the repository public (the owner decides when).
- [ ] CI that packs the `.hmod` and checks that it builds (needs an SDK that can be fetched).
- [ ] wasm build with no pin, so one file works on any Horizon build (blocked on the wasm SDK; the
      code has no mixins, so it should move over unchanged).
