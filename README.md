# EMI for Horizon

An item index, recipe viewer, and Recipe Tree (Bill of Materials) mod for
[Horizon](https://playhorizon.dev), the Rust client for Minecraft: Java Edition.

- **Port of**: [EMI](https://github.com/emilyploszaj/emi) by Emi (MIT).
- **Target**: Horizon `26.4.1`, mod API `0.2` (`side = "client"` so joining any Horizon server works
  without requiring EMI on the server; optional networking channels remain registered for integrated
  servers and EMI-enabled servers, no mixins). The
  manifest pins `horizon = "0632bb989214233e82dcd837950a521c15d97d02"`; CI also checks compilation
  against the public stock Horizon Mod SDK for native and `wasm32-wasip2`.

## Parity status

| Area | Status | How it was verified |
|---|---|---|
| **Functional** (mechanics, settings, commands, packs, networking) | **Partial** (near-complete parity on Horizon's public `mod_api`) | 42 unit tests in `emi-core` (search, recipe categories, BoM math/resolutions/zoom, 8-station transfer planning, sidebars, full config TOML & `ConfigEnumScreen`, scrollbar drag, chess rules, all 7 EMI JSON pack loaders, RGBA8 recipe screenshot cropping/scaling, 4 networking packet codecs, recipe book button rect, `MicroTextRenderer` formatting & glyph layout, 12-language key parity); CI native + `wasm32-wasip2` checks; live in-game verification in Survival and Creative of `+` recipe transfer across Crafting Table (3×3), Player Inventory (2×2), Furnace, Stonecutter, Smithing Table, and Brewing Stand, `/emi` client commands, UI click sounds (`minecraft:ui.button.click`), `ConfigEnumScreen`, draggable scrollbar, `DisabledToast`, `EffectLocation::Top` via `screen_render_inventory_mob_effects`, `recipe_book_action` click interception, live resource-pack `emi/aliases` & `emi/recipe/additions` reload, cropped & scaled recipe screenshots (`screenshots/emi/*.png`), integrated-server `emi:ping` + `emi:create_item`, scaled Recipe Tree text & `MicroTextRenderer` badges, and full vanilla item tooltips. |
| **Visual** (GUI, rendering, textures, animations) | **Partial** (verified 1:1 on core screens) | Live side-by-side screenshot comparison at `1280×720` (`guiScale=2`) against Java Minecraft `26.2` running EMI across Inventory, Favorites/Index hover tooltips, Crafting & Brewing Recipe Screens, empty and populated Recipe Tree (`BoMScreen`), Config Screen, and `ConfigEnumScreen`; plus in-game screenshots of Anvil Repairing, Grinding, Smithing, World Interaction, Chest Loot, Chess sidebar, Presets, `DisabledToast`, `EffectLocation::Top` wide & compact cards, zoomed BoM node icons & scaled labels, `MicroTextRenderer` badges on Favorites crafting steps and fluid slots, pack `emi:info` recipes, and cropped `252×124` recipe PNG output. |

### Functional parity details

- **Verified in-game**:
  - Universal click-based `+` recipe transfer in 2×2 Player Inventory, 3×3 Crafting Table, Furnace,
    Stonecutter (with automatic recipe button selection), Smithing Table, and Brewing Stand.
  - All vanilla recipe categories including all 279 Minecraft `26.3` vanilla Brewing mixes (with
    fallback table when `recipes_of_type("minecraft:brewing")` is empty), Anvil Repairing &
    Enchanting, Grinding, World Interaction, Composting, Fuel, Loot, Information, and generic modded
    recipes.
  - All 7 EMI resource-pack JSON loaders via `add_client_reload_listeners`: `emi/aliases`,
    `emi/index/stacks`, `emi/recipe/defaults`, `emi/tag/exclusions`, `emi/category/properties`,
    `emi/recipe/filters`, and `emi/recipe/additions` (`emi:info`, `emi:world_interaction`).
  - All 6 `effect_location` modes (`Top`, `LeftCompressed`, `RightCompressed`, `Left`, `Right`,
    `Hidden`) via `screen_render_inventory_mob_effects` (with custom top effect bar & hover
    tooltips for `Top`).
  - `recipe_book_action` click interception (`ToggleCraftables`, `ToggleVisibility`) via
    `screen_mouse_button_pressed_pre` on Inventory, Crafting Table, Furnace, Blast Furnace, and
    Smoker screens.
  - Cropped & nearest-neighbor-scaled recipe screenshots (`recipe_screenshot_button` +
    `recipe_screenshot_scale`) saved to `screenshots/emi/<recipe>.png` via `Hooks::screenshot`.
  - Optional client-server networking (`PayloadRegistrar::optional()`): `emi:ping` on login,
    server-side `emi:create_item` (direct stack grant in Survival OP without `/give` chat spam),
    server-pushed `emi:command`, and peer-to-peer `emi:chess` relay (`/emi chess <player>` /
    `/emi chess ai`); works seamlessly client-only on vanilla/third-party servers.
  - Client `/emi` commands (`/emi view recipe <id>`, `/emi view tree`, `/emi tree goal <id>`,
    `/emi tree resolution <id>`, `/emi chess <player|ai>`).
  - Full upstream Config Screen (~80 settings, 26 rebindable keybinds, `ConfigEnumScreen`,
    editable `IntEdit` / `IntGroupWidget` / `ScreenAlignWidget` / `SidebarPagesWidget` /
    `SidebarSubpanelsWidget`, 6px mouse-draggable scrollbar, 11 left-edge jump icons, and Presets).
  - Active runtime handlers for `copy_id` (clipboard on native), `default_stack`,
    `miscraft_prevention`, `craft_one_to_cursor` / `craft_all_to_cursor` /
    `craft_one_to_inventory` / `craft_all_to_inventory`, `delete_cursor_stack`,
    `emi_buttons_anchor` / `emi_buttons_offset`, `inventory_search_highlight` (`Dim` / `Outline` /
    `None`), vanilla `minecraft:ui.button.click` sounds on all EMI buttons, and `DisabledToast`.
- **Missing (platform or ecosystem boundaries)**:
  - Visually hiding the vanilla green recipe book button (click interception works, but Horizon's
    public `mod_api` does not yet expose a pre-render cancel hook for the vanilla button).
  - JEI compatibility layer and modded ghost-slot drag-and-drop API.
  - Server-side multiplayer recipe-fill packet (`emi:fill_recipe`; click-based client transfer works
    on all vanilla workstations without server support).
  - Loot tables (`Block Drops`, `Mob Drops`, `Chest Loot`) are collected from `loot_table_load`,
    so they only appear when loot tables load locally.
- **Differs**:
  - Settings are saved to `emi-client.toml` instead of `emi.css`, with `cheat`, `mod_name`, and
    `order` synced to Horizon's `Options > Mods > EMI`.
  - `Cheat Mode` defaults to `Creative Only` (uses `give_stack` in Creative mode, `emi:create_item`
    when connected to an EMI-enabled server with permission level ≥ 2, or `/give` fallback).
  - Recipe, Recipe Tree, and Config screens hide the container behind them via `screen_render_pre`
    instead of replacing the screen, keeping the open workstation container alive.
- **Added beyond original**:
  - Built-in single-player AI opponent for the Chess sidebar (`/emi chess ai`).
  - `Item List Order` setting (`Creative`, `ID`, `Name`, `Registry`).
  - Automatic forwarding of server recipe types via `datapack_sync` so generic modded recipes show
    up without a dedicated plugin.
  - 12 bundled translations (`en_us`, `ru_ru`, `de_de`, `fr_fr`, `es_es`, `pt_br`, `zh_cn`,
    `ja_jp`, `ko_kr`, `uk_ua`, `pl_pl`, `it_it`).
- **Not verified in-game**:
  - Two-player `emi:chess` over a dedicated multiplayer server and `/give` fallback on a remote
    server (codec round-trips verified by unit tests; `emi:ping` + `emi:create_item` verified live
    on the integrated server).
  - Runtime execution of the `wasm32-wasip2` build (compile-checked in CI only).

### Visual parity details

- **Matches (verified side-by-side against Java EMI)**:
  - Uses upstream MIT EMI texture sheets (`background.png`, `buttons.png`, `config.png`,
    `dash.png`, `grid.png`, `microfont.png`, `pieces.png`, `widgets.png`) with matching nine-patch
    and sprite coordinates.
  - Inventory sidebars (`Page X of Y`, `Search EMI...`, `EMI` / `Tree` buttons, 2px white+gray
    active-page bar, blue hover `Favorites` / `Index` icons with gold `[A]` / `[Left Button]`
    multi-line tooltips, real vanilla item tooltips, and `Transparent` / `Modern` / `Vanilla`
    themes with dashed subpanels).
  - Status effect bar above Survival/Creative inventories (`EffectLocation::Top`) using vanilla
    `effect_background` nine-slice cards and `mob_effect/*` sprites.
  - Centered Recipe Screen over the blurred world with inner `RecipeBackground` 9-patch recipe
    frames, 6 tab/category/page `<` / `>` arrows, overlapping category tabs, recessed workstation
    strip, animated cooking arrow/flame, and real `gui/container/brewing_stand` brewing backdrop
    with animated blaze fuel, rising bubbles, and brew arrow.
  - Full-screen blurred dark Recipe Tree (`BoMScreen`) with zoom-scaled node boxes, item icons,
    batch count, `Total Cost` / `Leftovers` headers, and compact scaled stack counts, the 3-color
    `Welcome to EMI` empty state with gold `[ctrl + r]` prompt, `MicroTextRenderer` (`microfont.png`)
    colored badges on synthetic Favorites crafting steps and fluid slots, plus full-screen Config,
    `ConfigEnumScreen`, and Presets screens with per-letter morphing 3-color `EmiNameWidget`,
    left-edge jump icons, collapsible groups with branch lines, stacked `IntEdit` arrows, green
    `true` / red `false` buttons, `Config Presets` / `Revert N change(s)`, and 6px draggable
    scrollbar.
- **Missing or differs**:
  - Fluid slots call `DrawContext::fluid`, which draws sprites for modded fluids that define a
    fluid sprite and flat color fills for vanilla water/lava (with `MicroTextRenderer` volume labels).
  - Recipe Tree auto-fits vertically on short screens so `Total Cost` stays visible by default.

## Installation

1. Download `emi-X.Y.Z.hmod` from [GitHub Releases](https://github.com/fosoaq/emi-horizon/releases)
   (or install from your launcher's Discover list).
2. Place the `.hmod` in your Horizon launcher's mods folder and run **Build**.

To pack from source:

```sh
python3 tools/pack_hmod.py . dist
```

Point `[native] horizon` in `horizon-mod.toml` at your target Horizon build if needed.

## What is implemented

- **Sidebars**: 4 sides (`Left`, `Right`, `Top`, `Bottom`), 7 page types (`Index`, `Craftables`,
  `Favorites`, `Lookup History`, `Craft History`, `Empty`, `Chess`), stacked subpanels, 3 themes,
  scroll paging, exclusion-area avoidance, Favorites drag-reordering, and Creative-tab ordering.
- **Search**: plain text, `@mod`, `#tag`, `$tooltip`, `/regex/`, `"quotes"`, `-negation`, `|`,
  `&`, `*` (favorites), 36-entry history, right-click clear, and double-click inventory highlight
  (`Dim` / `Outline` / `None`).
- **Recipes**: Crafting (including dyeing, banner/book/map copy, shield, fireworks, tipped arrow,
  suspicious stew, decorated pot, and armor trim examples), Smelting, Blasting, Smoking, Campfire
  Cooking, Stonecutting, Smithing, Anvil Repairing & Enchanting, Grinding, Brewing (all 279
  vanilla `26.3` mixes), World Interaction, Composting, Fuel, Block/Mob/Chest Loot, Information,
  Tags, and generic modded recipes, plus workstations, default recipes (`defaults.txt`),
  cost-per-batch tooltips, fluid units, cropped recipe screenshots, and live `+` recipe transfer.
- **Recipe Tree (BoM)**: pan/zoom graph with scaled node icons, Resolution Picker, `Shift+Click`
  auto-resolve, fold/raw toggles, batch multiplier (`xN` ideal batch), `Ctrl+R` random tree,
  `Ctrl+C` clear, and Craft-from-Tree mode (synthetic Favorites steps and chest highlighting).
- **Resource Packs & Networking**: all 7 EMI JSON reload directories (`emi/aliases`,
  `emi/index/stacks`, `emi/recipe/defaults`, `emi/tag/exclusions`, `emi/category/properties`,
  `emi/recipe/filters`, `emi/recipe/additions`) and optional client-server packets (`emi:ping`,
  `emi:create_item`, `emi:command`, `emi:chess`).
- **Settings & Commands**: Config, `ConfigEnumScreen`, and Presets screens (`Productive`,
  `Recipe Book+`, `Low distraction`, `Empty search craftables`, `Extended binds`,
  `Restore defaults`), 26 rebindable keybinds, all 6 `effect_location` modes, `recipe_book_action`
  interception, `/emi` client commands, Edit Mode hiding (`hidden.txt`), and `Ctrl+O` toggle with
  `DisabledToast`.

## Testing and releasing

Run the core test suite with `cargo test --manifest-path src/core/Cargo.toml`.

To release, raise `version` in `horizon-mod.toml`, `Cargo.toml`, and `src/core/Cargo.toml`,
commit, and push an annotated tag `vX.Y.Z` (the Release workflow tests, packs the `.hmod`, and
publishes it with the tag message as release notes).

## Credits and license

Ported from [EMI](https://github.com/emilyploszaj/emi) by Emi, including its MIT-licensed GUI
textures and icon lettering. Licensed under the [MIT License](LICENSE).
