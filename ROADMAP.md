# Roadmap

What EMI for Horizon does today is summarised in the [README](README.md). Every major milestone
supported by Horizon's public `mod_api` has been implemented and verified live in-game, including
side-by-side visual verification against Java Minecraft running EMI.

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
- [x] Live side-by-side parity & workstation verification (`v0.7.0`): verified live in-game `+`
      recipe transfer across Player Inventory (2×2), Crafting Table (3×3), Furnace, Stonecutter,
      Smithing Table, and Brewing Stand; verified live screenshots side-by-side against Java
      Minecraft `26.2` running EMI.
- [x] Resource-pack JSON loaders, recipe screenshot cropping, `effect_location`, `recipe_book_action`
      interception, BoM zoom icon scaling, and optional EMI networking (`v0.8.0`): verified live
      in-game in Survival and Creative.
- [x] Scaled text rendering & `MicroTextRenderer` (`v0.8.1`): proportional zoomed text across the
      Recipe Tree via `DrawContext::gui_paint` (`PoseOp::Scale`), auto-fitted stack counts in
      Crafting Mode, and upstream `microfont.png` badges on synthetic Favorites steps and fluid
      slots; verified live in-game.

## Recipes & Categories

- [x] Full `VanillaPlugin` category suite (`v0.5.0`, brewing completed in `v0.7.0`): Crafting,
      Smelting, Blasting, Smoking, Campfire Cooking, Stonecutting, Smithing, Anvil Repairing &
      Enchanting, Grinding, Brewing (all 279 vanilla `26.3` mixes with real `brewing_stand`
      backdrop and animated fuel/bubbles/arrow), World Interaction, Composting, Fuel, Block Drops,
      Mob Drops, Chest Loot, Information, and modded recipe types.
- [x] Special crafting examples (`v0.5.0`): dyeing, banner copying, shield patterns, book copying,
      tipped arrows, fireworks, map zooming & cloning, suspicious stew, decorated pots, armor trims.
- [x] Default Recipes (`default_stack`), Cost per batch tooltips, `copy_id`, `miscraft_prevention`,
      configurable fluid units (`mB`/`L`/`Droplets`), and live `+` transfer on all vanilla
      workstations (`v0.7.0`).
- [x] All 7 EMI resource-pack JSON loaders (`emi/aliases`, `emi/index/stacks`,
      `emi/recipe/defaults`, `emi/tag/exclusions`, `emi/category/properties`, `emi/recipe/filters`,
      `emi/recipe/additions`) via `add_client_reload_listeners` (`v0.8.0`).
- [x] Cropped & nearest-neighbor-scaled recipe screenshots (`screenshots/emi/<recipe>.png`) via
      `Hooks::screenshot` (`v0.8.0`).
- [x] Full tag discovery across all registered items (`v0.4.0`).

## Recipe Tree (Bill of Materials)

- [x] Interactive node-by-node crafting tree with Resolution Picker, tag substitutions, fold/raw
      toggles, and ideal zero-leftover batch snapping (`v0.3.0`).
- [x] Pan & zoom viewport with scaled node boxes, item icons, headers, and stack counts,
      `Shift+Left-click` auto-resolve from inventory, `Ctrl+R` random tree, `Ctrl+C` clear tree,
      exact `Welcome to EMI` empty state, and **Craft-from-Tree mode** with `MicroTextRenderer`
      badges in Favorites and container/chest item highlighting (`v0.5.0`, `v0.7.0`, `v0.8.0`,
      `v0.8.1`).

## Interface, Sidebars, Configuration, Commands & Networking

- [x] Unified 4-side `SidebarManager` (`Left`/`Right`/`Top`/`Bottom`), 7 sidebar types (`Index`,
      `Craftables`, `Favorites`, `Lookup History`, `Craft History`, `Empty`, `Chess`), stacked
      subpanels with dashed divider, 3 themes (`Transparent`, `Vanilla`, `Modern`), exclusion-area
      avoidance, Favorites drag-and-drop reordering, and exact `SidebarButtonWidget` hover tooltips
      (`v0.5.0`, `v0.7.0`).
- [x] All 6 `effect_location` modes (`Top`, `LeftCompressed`, `RightCompressed`, `Left`, `Right`,
      `Hidden`) via `screen_render_inventory_mob_effects`, plus `recipe_book_action` click
      interception (`ToggleCraftables`, `ToggleVisibility`) via `screen_mouse_button_pressed_pre`
      (`v0.8.0`).
- [x] Optional client-server networking (`PayloadRegistrar::optional()`): `emi:ping`,
      `emi:create_item`, `emi:command`, and peer-to-peer `emi:chess` relay (`v0.8.0`).
- [x] Exact Creative-tab item ordering (`built_creative_tabs()` / `creative_tabs()` /
      `creative_search_items()`) and real vanilla item tooltips via `ItemResource::of(&stack)`
      (`v0.5.0`, `v0.7.0`).
- [x] 1:1 **EMI Configuration Screen**, **`ConfigEnumScreen`**, and **Presets Screen**: per-letter
      morphing 3-color `EmiNameWidget`, 6px mouse-draggable scrollbar, `IntEdit` / `IntGroupWidget`
      / `ScreenAlignWidget` / `SidebarPagesWidget` / `SidebarSubpanelsWidget`, 11 left-edge jump
      icons, ~80 settings, 26 rebindable keybinds, UI click sounds (`minecraft:ui.button.click`),
      `DisabledToast` on `Ctrl+O`, and `/emi` client commands (`v0.7.0`, `v0.8.0`).
- [x] Pixel-accurate EMI GUI rendering using upstream MIT EMI texture sheets (`background.png`
      including `RecipeBackground` inner recipe frames, `buttons.png`, `widgets.png`, `config.png`,
      `dash.png`, `grid.png`, `pieces.png`), standalone centered Recipe Screen over blurred live
      world, and full-screen interactive `BoMScreen` (`v0.6.0`, `v0.7.0`).
- [x] 12 languages (`en_us`, `ru_ru`, `de_de`, `fr_fr`, `es_es`, `pt_br`, `zh_cn`, `ja_jp`,
      `ko_kr`, `uk_ua`, `pl_pl`, `it_it`) with automated 100% key parity tests (`v0.6.0`).

## Remaining Future Work (Waiting on Upstream API / Ecosystem)

- [ ] Visually hiding the vanilla recipe book toggle button once Horizon exposes a pre-render
      cancel hook with the button's `rect`.
- [ ] Dedicated multiplayer server-side recipe-fill packet (`emi:fill_recipe`), JEI compat, and
      modded ghost-slot drag-and-drop API.

## Releases & CI

- [x] Public repository (`fosoaq/emi-horizon`) with `.hmod` releases on GitHub Releases.
- [x] Automated CI running `rustfmt`, the 42-test `emi-core` parity & 12-language suite, version
      consistency check, native & `wasm32-wasip2` compilation against the public stock Horizon Mod
      SDK, and `.hmod` packaging (`v0.8.1`).
