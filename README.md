# EMI for Horizon

An item index, recipe viewer, and Recipe Tree (Bill of Materials) mod for
[Horizon](https://playhorizon.dev), the Rust client for Minecraft: Java Edition.

- **Port of**: [EMI](https://github.com/emilyploszaj/emi) by Emi (MIT).
- **Target**: Horizon `26.3`, mod API `0.2` (client-side, no mixins). The manifest pins
  `horizon = "3e35a524c792e74a17615411471887dadf8fbebb"`; CI also checks compilation against the
  public stock Horizon Mod SDK for native and `wasm32-wasip2`.

## Parity status

| Area | Status | How it was verified |
|---|---|---|
| **Functional** (mechanics, settings, commands) | **Partial** (near-complete single-player parity) | 36 unit tests in `emi-core` (search, recipe categories, BoM math/resolutions, 8-station transfer planning, sidebars, full config TOML & `ConfigEnumScreen`, scrollbar drag, chess rules, 12-language key parity); CI native + `wasm32-wasip2` checks; live in-game verification in Survival and Creative of `+` recipe transfer across Crafting Table (3×3), Player Inventory (2×2), Furnace, Stonecutter, Smithing Table, and Brewing Stand, `/emi` client commands, UI click sounds (`minecraft:ui.button.click`), `ConfigEnumScreen`, draggable scrollbar, `DisabledToast`, and full vanilla item tooltips. |
| **Visual** (GUI, rendering, textures, animations) | **Partial** (verified 1:1 on core screens) | Live side-by-side screenshot comparison at `1280×720` (`guiScale=2`) against Java Minecraft `26.2` running EMI across Inventory, Favorites/Index hover tooltips, Crafting & Brewing Recipe Screens, empty and populated Recipe Tree (`BoMScreen`), Config Screen, and `ConfigEnumScreen`; plus in-game screenshots of Anvil Repairing, Grinding, Smithing, World Interaction, Chest Loot, Chess sidebar, Presets, and `DisabledToast`. |

### Functional parity details

- **Verified in-game**:
  - Universal click-based `+` recipe transfer in 2×2 Player Inventory, 3×3 Crafting Table, Furnace,
    Stonecutter (with automatic recipe button selection), Smithing Table, and Brewing Stand.
  - All vanilla recipe categories including all 279 Minecraft `26.3` vanilla Brewing mixes (with
    fallback table when `recipes_of_type("minecraft:brewing")` is empty), Anvil Repairing &
    Enchanting, Grinding, World Interaction, Composting, Fuel, Loot, and generic modded recipes.
  - Client `/emi` commands (`/emi view recipe <id>`, `/emi view tree`, `/emi tree goal <id>`,
    `/emi tree resolution <id>`).
  - Full upstream Config Screen (~80 settings, 26 rebindable keybinds, `ConfigEnumScreen`,
    editable `IntEdit` / `IntGroupWidget` / `ScreenAlignWidget` / `SidebarPagesWidget` /
    `SidebarSubpanelsWidget`, 6px mouse-draggable scrollbar, 11 left-edge jump icons, and Presets).
  - Active runtime handlers for `copy_id` (clipboard), `default_stack`, `miscraft_prevention`,
    `craft_one_to_cursor` / `craft_all_to_cursor` / `craft_one_to_inventory` /
    `craft_all_to_inventory`, `delete_cursor_stack`, `emi_buttons_anchor` / `emi_buttons_offset`,
    `inventory_search_highlight` (`Dim` / `Outline` / `None`), `recipe_screenshot_button`,
    vanilla `minecraft:ui.button.click` sounds on all EMI buttons, and `DisabledToast` on `Ctrl+O`.
- **Missing (platform or multiplayer boundaries)**:
  - Client-server EMI networking packets (server-side multiplayer recipe fill, create-item
    packets, multiplayer Chess).
  - Datapack/plugin JSON loaders (`emi/aliases`, `emi/index/stacks`, `emi/recipe/defaults`,
    `emi/tag/exclusions`, `emi/category/properties`, custom `Info` recipes, JEI compat, modded
    ghost-slot drag-and-drop).
  - Stored settings whose target hooks do not exist in Horizon's public `mod_api` (`effect_location`,
    `recipe_book_action`, `use_batched_renderer`, `recipe_screenshot_scale`, `max_recipe_size`).
  - Loot tables (`Block Drops`, `Mob Drops`, `Chest Loot`) are collected from `loot_table_load`,
    so they only appear when loot tables load locally.
- **Differs**:
  - Settings are saved to `emi-client.toml` instead of `emi.css`, with `cheat`, `mod_name`, and
    `order` synced to Horizon's `Options > Mods > EMI`.
  - `Cheat Mode` defaults to `Creative Only` (uses `give_stack` in Creative mode, `/give`
    otherwise); the footer globe button saves the profile config instead of toggling a separate
    global config file.
  - Recipe, Recipe Tree, and Config screens hide the container behind them via `screen_render_pre`
    instead of replacing the screen, keeping the open workstation container alive.
- **Added beyond original**:
  - Built-in single-player AI opponent for the Chess sidebar.
  - `Item List Order` setting (`Creative`, `ID`, `Name`, `Registry`).
  - Automatic forwarding of server recipe types via `datapack_sync` so generic modded recipes show
    up without a dedicated plugin.
  - 12 bundled translations (`en_us`, `ru_ru`, `de_de`, `fr_fr`, `es_es`, `pt_br`, `zh_cn`,
    `ja_jp`, `ko_kr`, `uk_ua`, `pl_pl`, `it_it`).
- **Not verified in-game**:
  - `/give` fallback on a remote server.
  - Runtime execution of the `wasm32-wasip2` build (compile-checked in CI only).

### Visual parity details

- **Matches (verified side-by-side against Java EMI)**:
  - Uses upstream MIT EMI texture sheets (`background.png`, `buttons.png`, `config.png`,
    `dash.png`, `grid.png`, `pieces.png`, `widgets.png`) with matching nine-patch and sprite
    coordinates.
  - Inventory sidebars (`Page X of Y`, `Search EMI...`, `EMI` / `Tree` buttons, 2px white+gray
    active-page bar, blue hover `Favorites` / `Index` icons with gold `[A]` / `[Left Button]`
    multi-line tooltips, real vanilla item tooltips, and `Transparent` / `Modern` / `Vanilla`
    themes with dashed subpanels).
  - Centered Recipe Screen over the blurred world with inner `RecipeBackground` 9-patch recipe
    frames, 6 tab/category/page `<` / `>` arrows, overlapping category tabs, recessed workstation
    strip, animated cooking arrow/flame, and real `gui/container/brewing_stand` brewing backdrop
    with animated blaze fuel, rising bubbles, and brew arrow.
  - Full-screen blurred dark Recipe Tree (`BoMScreen`) including the 3-color `Welcome to EMI`
    empty state with gold `[ctrl + r]` prompt, plus full-screen Config, `ConfigEnumScreen`, and
    Presets screens with per-letter morphing 3-color `EmiNameWidget`, left-edge jump icons,
    collapsible groups with branch lines, stacked `IntEdit` arrows, green `true` / red `false`
    buttons, `Config Presets` / `Revert N change(s)`, and 6px draggable scrollbar.
- **Missing or differs**:
  - No `MicroTextRenderer` (uses standard vanilla font scaling).
  - Fluid slots draw colored bars with amounts rather than animated fluid block textures.
  - Recipe Tree zoom scales node spacing instead of applying a matrix scale transform, and
    auto-fits vertically on short screens so `Total Cost` stays visible.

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
  vanilla `26.3` mixes), World Interaction, Composting, Fuel, Block/Mob/Chest Loot, Tags, and
  generic modded recipes, plus workstations, default recipes (`defaults.txt`), cost-per-batch
  tooltips, fluid units, and live `+` recipe transfer.
- **Recipe Tree (BoM)**: pan/zoom graph, Resolution Picker, `Shift+Click` auto-resolve, fold/raw
  toggles, batch multiplier (`xN` ideal batch), `Ctrl+R` random tree, `Ctrl+C` clear, and
  Craft-from-Tree mode (synthetic Favorites steps and chest highlighting).
- **Settings & Commands**: Config, `ConfigEnumScreen`, and Presets screens (`Productive`,
  `Recipe Book+`, `Low distraction`, `Empty search craftables`, `Extended binds`,
  `Restore defaults`), 26 rebindable keybinds, `/emi` client commands, Edit Mode hiding
  (`hidden.txt`), and `Ctrl+O` toggle with `DisabledToast`.

## Testing and releasing

Run the core test suite with `cargo test --manifest-path src/core/Cargo.toml`.

To release, raise `version` in `horizon-mod.toml`, `Cargo.toml`, and `src/core/Cargo.toml`,
commit, and push an annotated tag `vX.Y.Z` (the Release workflow tests, packs the `.hmod`, and
publishes it with the tag message as release notes).

## Credits and license

Ported from [EMI](https://github.com/emilyploszaj/emi) by Emi, including its MIT-licensed GUI
textures and icon lettering. Licensed under the [MIT License](LICENSE).
