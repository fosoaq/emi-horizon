# Roadmap

What EMI for Horizon does today is in the [README](README.md). This file tracks what has been
completed and verified, and what remains blocked on upstream Horizon or owner decisions.

## Needs checking

- [x] Recipes of other mods (`v0.4.0`): verified live with a custom-registered third-party recipe
      type (`register_raw_recipe_serializer` with both item and fluid inputs/outputs), synced via
      `datapack_sync` and rendered in EMI's generic recipe viewer.
- [ ] A build for stock Horizon (no Mors fork): untested. Blocked while the SDK for upstream Horizon
      cannot be fetched locally; the code uses only the public mod API (no mixins), so it should
      build by moving `[native] horizon`.
- [x] Cheat mode in creative mode (direct creative give path): verified live (`host.give` adds stacks
      directly with no `/give` chat command).
- [x] Packed `.hmod` launcher build (`v0.4.0`): `dist/emi-0.4.0.hmod` unpacked untouched and built
      cleanly through `horizon-launcher native-build` against the Mors pin.

## Recipes

- [x] Choice of an alternative recipe inside the Recipe Tree / BoM view (`v0.3.0`: interactive
      node-by-node tree graph, click any node for EMI's resolution picker with tag substitutions and
      non-crafting recipes, fold/raw toggles, and ideal zero-leftover batch snapping).
- [x] Fluids (`v0.4.0`): fluid inputs and outputs rendered with Horizon's native fluid draw, fluid
      containers (fill/empty buckets), world interactions (water bottle, mud, concrete hardening,
      axe stripping, tilling, pathing), modded machine fluid JSON support, and click-to-lookup
      Recipes/Uses on fluids.
- [x] Fuel & Composting (`v0.4.0`): live burn times (`item_burn_time`) and composter chances
      (`item_compost_chance`), sorted descending.
- [x] Loot and world recipes (`v0.4.0`): Block Drops, Mob Drops, and Chest Loot indexed via
      `Hooks::loot_table_load` with drop chances shown in tooltips.
- [x] The `+` button on non-crafting views (`v0.3.0`: Furnace, Blast Furnace, Smoker, Stonecutter
      with automatic recipe button selection, Smithing Table, and Brewing Stand).
- [x] Tags that no recipe names (`v0.4.0`: full tag discovery across all registered items via
      `host.tags().item_tags`, so tags like `#swords` work in search and on the `Tag` tab).

## Panel and interface

- [x] Dedicated left-hand favourites sidebar (`v0.3.0`: exclusion-aware left sidebar on survival,
      container, workstation, and creative screens with pagination, scroll paging, and tooltips).
- [ ] Item list in exact creative-tab order (no public Horizon host API exposes vanilla creative-tab
      ordering yet; `v0.4.0` adds `Registry` order under Options > Mods > EMI as the closest option).
- [x] Creative mode right-hand item panel (`v0.4.0`: custom right-hand searchable item panel on
      Creative screens with pagination, live search input, scroll paging, tooltips, exclusion-area
      reporting, Recipes/Uses/Cheat Give clicks, and `R`/`U`/`A` keybinds).
- [x] Rebindable keys (`v0.3.0`: `View Recipes`, `View Uses`, `Toggle Favorite`, and `History Back`
      registered in Options > Controls > EMI).
- [x] Translations beyond English and Russian (`v0.4.0`: 12 languages total — `en_us`, `ru_ru`,
      `de_de`, `fr_fr`, `es_es`, `pt_br`, `zh_cn`, `ja_jp`, `ko_kr`, `uk_ua`, `pl_pl`, `it_it` —
      verified for 100% key parity by automated tests).

## Releases

- [x] A packed `.hmod` on GitHub Releases for the Mors pin, and a note on which pin a player needs (`v0.2.0`).
- [ ] Make the repository public (the owner decides when).
- [ ] CI that packs the `.hmod` and builds it against Horizon (`.github/workflows/ci.yml` runs the
      27-test `emi-core` parity & 12-language suite, verifies manifest versions, and packs + validates
      `.hmod` on every push/PR; native SDK compilation in CI awaits a publicly fetchable Horizon SDK).
- [ ] wasm build with no pin, so one file works on any Horizon build (blocked on Horizon's wasm SDK;
      the code has no mixins, so it should move over unchanged).
