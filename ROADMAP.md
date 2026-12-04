# Roadmap

What EMI for Horizon does today is in the [README](README.md). This file is what is not done yet.

## Needs checking (written, not seen working)

- [ ] Recipes of other mods: the `datapack_sync` hook and the generic view of unknown recipe types compile and the
      game starts with them, but no mod with its own recipe types was available to look at the result.
- [ ] A build for stock Horizon (no Mors fork): untested. Blocked while the SDK for it cannot be fetched; the code uses
      only the public mod API, so it should build by moving the `[native] horizon` pin.
- [ ] The `*` search (favourites only): logic checked by reading the code; the panel's search box cannot be typed
      into by the test tool.
- [ ] The Build button of the Mors launcher with `emi-0.0.1.hmod` (tested on the dev build with the same pin).

## Recipes

- [ ] Recipe tree that counts what is already in the inventory (the materials page lists the full raw cost only).
- [ ] Choice of an alternative recipe or ingredient on the materials page (it takes the first recipe and the first
      option of a tag).
- [ ] Fluids: fluid inputs and outputs in recipe views, fluid containers.
- [ ] Special crafting: banners, shield decoration, transmute rules (dyeing, armor trims shown as "trim" only).
- [ ] Brewing recipes.
- [ ] Loot and world recipes: block drops, mob drops, chest loot, "used in" for tags.
- [ ] The `+` button on non-crafting views (furnace, stonecutter, smithing table menus).
- [ ] Tag pages: which items a tag ingredient stands for.

## Panel and interface

- [ ] A look of its own: the game's item panel is used as it is. EMI's own look (side panels, tabs, config screen)
      would need a screen drawn through `DrawContext` and its own input hooks.
- [ ] Favourite marker on items (the panel API cannot draw over its cells; favourites only lead the list now).
- [ ] Sorting and filters: by mod, by tag, by creative tab; item list in creative-tab order instead of registry order.
- [ ] Creative mode: the panel does not show beside the creative screen.
- [ ] Item tooltips that show the id and the source mod.
- [ ] Translations of the interface strings ("Recipes", "Uses", "raw materials", "trim").
- [ ] A settings page (Options > Mods): key for favourites, panel style, list order.
- [ ] Cheating: give an item to the player from the panel (creative or `/give`), with a setting that turns it off.

## Releases

- [ ] Make the repository public (the owner decides when).
- [ ] A packed `.hmod` on GitHub Releases for the Mors pin, and a note on which pin a player needs.
- [ ] CI that packs the `.hmod` and checks that it builds (needs an SDK that can be fetched).
- [ ] wasm build with no pin, so one file works on any Horizon build (blocked on the wasm SDK; the code has no mixins,
      so it should move over unchanged).
