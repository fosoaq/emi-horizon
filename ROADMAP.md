# Roadmap

What EMI for Horizon does today is summarised in the [README](README.md). Every major milestone of
the EMI 1.21 port has been implemented and verified.

## Verification & Compatibility

- [x] Recipes of other mods (`v0.4.0`): verified live with a custom-registered third-party recipe
      type (`register_raw_recipe_serializer` with item and fluid inputs/outputs), synced via
      `datapack_sync` and rendered in EMI's generic recipe viewer.
- [x] Build against stock Horizon (`v0.5.0`): verified compiling cleanly against the public
      `horizon-rust/horizon` Mod SDK (`api-source.tar.xz`) on every CI run (zero mixins).
- [x] WASM target compatibility (`v0.5.0`): verified compiling cleanly for `wasm32-wasip2` against
      the public Horizon Mod SDK in CI (no host-only clock or filesystem dependencies in mod code).
- [x] Cheat mode in Creative mode (`v0.5.0`): verified live with `host.give_stack`, giving
      component-rich stacks directly into the player's inventory without chat commands.
- [x] Packed `.hmod` launcher build (`v0.5.0`): built and tested live in Survival and Creative
      screens via `horizon-launcher native-build`.

## Recipes & Categories

- [x] Full `VanillaPlugin` category suite (`v0.5.0`): Crafting, Smelting, Blasting, Smoking,
      Campfire Cooking, Stonecutting, Smithing, **Anvil Repairing** (material repair, tool combining,
      and enchanting via live enchantment registry), **Grinding** (repair and disenchanting with XP
      ranges), Brewing, expanded **World Interaction** (fluid buckets, cobble/stone/obsidian/basalt
      generators, water bottles, mud, concrete hardening, axe stripping, copper waxing/unwaxing/
      scraping, pumpkin shearing, tall flower bonemealing, tilling, pathing), Composting, Fuel,
      Block Drops, Mob Drops, Chest Loot, Information, and modded recipe types.
- [x] Special crafting examples (`v0.5.0`): dyeing, banner copying, shield patterns, book copying,
      tipped arrows, fireworks, map zooming & cloning, suspicious stew, decorated pots, armor trims.
- [x] Default Recipes (`★`), Cost per batch tooltips, and configurable fluid units (`mB`/`L`/`Droplets`)
      (`v0.5.0`).
- [x] `+` Fill button on crafting and all workstations (`v0.3.0`: Furnace, Blast Furnace, Smoker,
      Stonecutter with automatic recipe button selection, Smithing Table, and Brewing Stand).
- [x] Full tag discovery across all registered items (`v0.4.0`).

## Recipe Tree (Bill of Materials)

- [x] Interactive node-by-node crafting tree with Resolution Picker, tag substitutions, fold/raw
      toggles, and ideal zero-leftover batch snapping (`v0.3.0`).
- [x] Pan & zoom viewport, `Shift+Left-click` auto-resolve from inventory, `Ctrl+R` random tree,
      `Ctrl+C` clear tree, and **Craft-from-Tree mode** with live Favorites sidebar progress and
      container/chest item highlighting (`v0.5.0`).

## Interface, Sidebars & Configuration

- [x] Unified 4-side `SidebarManager` (`Left`/`Right`/`Top`/`Bottom`), 7 sidebar types (`Index`,
      `Craftables`, `Favorites`, `Lookup History`, `Craft History`, `Empty`, `Chess`), stacked
      subpanels with dashed divider, 3 themes (`Transparent`, `Vanilla`, `Modern`), exclusion-area
      avoidance, and Favorites drag-and-drop reordering (`v0.5.0`).
- [x] Exact Creative-tab item ordering (`built_creative_tabs()` / `creative_tabs()` /
      `creative_search_items()`) and component-preserving Creative catalog indexing (`v0.5.0`).
- [x] Full in-game **EMI Configuration Screen** and **Presets Screen** (full-screen menu layout,
      animated 3-color `EmiNameWidget`, left-edge `config.png` jump icons, collapsible groups and
      subgroups, vanilla controls, live search, 6 one-click presets, 15 rebindable keybinds with
      modifiers, `emi-client.toml` persistence) (`v0.6.0`).
- [x] Pixel-accurate EMI GUI rendering using upstream MIT EMI texture sheets (`background.png`,
      `buttons.png`, `widgets.png`, `config.png`, `dash.png`, `grid.png`, `pieces.png`), standalone
      vertically centered Recipe Screen over blurred live world (no inventory behind), and full-screen
      interactive `BoMScreen` (`v0.6.0`).
- [x] Full EMI search syntax (`@mod`, `#tag`, `$tooltip`, `/regex/`, `"quotes"`, `-negation`,
      `|`, `&`, `*`), 36-entry search history, and double-click inventory search highlight (`v0.5.0`).
- [x] Index Edit mode (`Ctrl+Click` / `Ctrl+Shift+Click` to hide stacks or IDs, persisted to
      `hidden.txt`) and `Ctrl+O` global visibility toggle (`v0.5.0`).
- [x] 12 languages (`en_us`, `ru_ru`, `de_de`, `fr_fr`, `es_es`, `pt_br`, `zh_cn`, `ja_jp`,
      `ko_kr`, `uk_ua`, `pl_pl`, `it_it`) with 248 keys each and automated 100% key parity tests
      (`v0.6.0`).

## Releases & CI

- [x] Public repository (`fosoaq/emi-horizon`) with `.hmod` releases on GitHub Releases.
- [x] Automated CI running `rustfmt`, the 34-test `emi-core` parity & 12-language suite, version
      consistency check, native & `wasm32-wasip2` compilation against the public stock Horizon Mod
      SDK, and `.hmod` packaging (`v0.5.0`).
