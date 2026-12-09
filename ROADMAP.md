# Roadmap

What EMI for Horizon does today is in the [README](README.md). This file is what is not done yet.

## Needs checking (written, not seen working)

- [ ] Recipes of other mods: the `datapack_sync` hook and generic JSON recipe parser compile and the
      game starts with them, but no third-party content mod with custom machine recipes was available
      for visual inspection yet.
- [ ] A build for stock Horizon (no Mors fork): untested. Blocked while the SDK for it cannot be
      fetched; the code uses only the public mod API, so it should build by moving `[native] horizon`.
- [x] Cheat mode in creative mode (direct creative give path): verified live in creative mode (`host.give`
      adds stacks directly with no `/give` chat command).
- [ ] The Build button of the Mors launcher with a packed `.hmod` (tested on the dev build with the
      same pin).

## Recipes

- [x] Choice of an alternative recipe inside the Recipe Tree / BoM view (`v0.3.0`: interactive
      node-by-node tree graph, click any node for EMI's resolution picker with tag substitutions and
      non-crafting recipes, fold/raw toggles, and ideal zero-leftover batch snapping).
- [ ] Fluids: fluid inputs and outputs in recipe views and fluid containers.
- [ ] Loot and world recipes: block drops, mob drops, chest loot (the client API has no loot table
      access).
- [x] The `+` button on non-crafting views (`v0.3.0`: Furnace, Blast Furnace, Smoker, Stonecutter
      with automatic recipe button selection, Smithing Table, and Brewing Stand).
- [ ] Tags that no recipe names: the API cannot list tags, so tag search and the tags tab include
      only tags mentioned in recipe files.

## Panel and interface

- [x] Dedicated left-hand favourites sidebar (`v0.3.0`: exclusion-aware left sidebar on survival,
      container, workstation, and creative screens with pagination, scroll paging, and tooltips).
- [ ] Item list in creative-tab order (no API for creative tabs).
- [ ] Creative mode right-hand item panel: Horizon's built-in item panel currently hides beside the
      creative screen (`v0.3.0` supports the left favourites sidebar, creative cheat give, and
      `R`/`U`/`A` over any creative tab item to open the centered Recipe Screen).
- [x] Rebindable keys (`v0.3.0`: `View Recipes`, `View Uses`, `Toggle Favorite`, and `History Back`
      registered in Options > Controls > EMI).
- [ ] Translations beyond English and Russian.

## Releases

- [x] A packed `.hmod` on GitHub Releases for the Mors pin, and a note on which pin a player needs (`v0.2.0`).
- [ ] Make the repository public (the owner decides when).
- [ ] CI that packs the `.hmod` and checks that it builds (needs an SDK that can be fetched).
- [ ] wasm build with no pin, so one file works on any Horizon build (blocked on the wasm SDK; the
      code has no mixins, so it should move over unchanged).
