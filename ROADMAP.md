# Roadmap

What EMI for Horizon does today is in the [README](README.md). This file is what is not done yet.

## Needs checking (written, not seen working)

- [ ] Recipes of other mods: the `datapack_sync` hook and the generic view of unknown recipe types compile and the
      game starts with them, but no mod with its own recipe types was available to look at the result.
- [ ] A build for stock Horizon (no Mors fork): untested. Blocked while the SDK for it cannot be fetched; the code uses
      only the public mod API, so it should build by moving the `[native] horizon` pin.
- [ ] The `*` search (favourites only) and the "by name" list order: logic checked by reading the code. The test
      tool can now type into the panel's search box, but not delete from it.
- [ ] Cheat mode in creative mode (it gives through the creative inventory there): only the `/give` path was tried, in
      survival as an operator.
- [ ] The Build button of the Mors launcher with `emi-0.1.0.hmod` (tested on the dev build with the same pin).

## Recipes

- [ ] Choice of an alternative recipe on the materials page (it takes the first recipe; of a tag it takes an item
      you carry, else the first). The missing-items view is a flat list, not a tree you can open level by level.
- [ ] Fluids: fluid inputs and outputs in recipe views (the panel has fluid wells; modded recipe JSON is not read
      for fluids yet), fluid containers.
- [ ] Loot and world recipes: block drops, mob drops, chest loot. The client API has no loot table access.
- [ ] The `+` button on non-crafting views (furnace, stonecutter, smithing table menus).
- [ ] Tags that no recipe names: the API cannot list tags, so the tags tab shows only the tags recipe files mention.

## Panel and interface

- [ ] A look of its own: the game's item panel is used as it is. EMI's own look (side panels, tabs, config screen)
      would need a screen drawn through `DrawContext` and its own input hooks.
- [ ] Favourite marker on items (the panel API cannot draw over its cells; favourites only lead the list now).
      Favourites are kept per item, so one potion favourites every potion of that bottle.
- [ ] Item list in creative-tab order (no API for creative tabs); filters by tag.
- [ ] Creative mode: the panel does not show beside the creative screen.
- [ ] Rebindable keys (`A`, `R`, `U` are fixed: the panel reports raw keys, not key mappings).
- [ ] Translations beyond English and Russian.

## Releases

- [ ] Make the repository public (the owner decides when).
- [ ] A packed `.hmod` on GitHub Releases for the Mors pin, and a note on which pin a player needs.
- [ ] CI that packs the `.hmod` and checks that it builds (needs an SDK that can be fetched).
- [ ] wasm build with no pin, so one file works on any Horizon build (blocked on the wasm SDK; the code has no mixins,
      so it should move over unchanged).
