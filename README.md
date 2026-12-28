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
| **Functional** (mechanics, settings, commands) | **Partial** | 34 unit tests in `emi-core` (search, recipe categories, BoM math/resolutions, transfer planning, sidebars, config TOML, chess rules, 12-language key parity); CI native + `wasm32-wasip2` checks; manual in-game checks in Survival and Creative. |
| **Visual** (GUI, rendering, textures, animations) | **Partial** | In-game screenshots of Survival/Creative inventories, `Transparent` / `Modern` / `Vanilla` themes, Config, Presets, Recipe Screen, and Recipe Tree, checked against upstream EMI source and textures (not pixel-diffed against a running Java Minecraft instance). |

### Functional parity details

- **Missing**:
  - `/emi` chat commands (`view recipe`, `view tree`, `tree goal`, `tree resolution`).
  - Client-server EMI packets (multiplayer recipe fill packets, create-item packets, multiplayer
    Chess).
  - Datapack/plugin hooks (`emi/aliases`, `emi/index/stacks`, `emi/recipe/defaults`,
    `emi/tag/exclusions`, `emi/category/properties`, custom `Info` recipe loading, JEI compat,
    modded ghost-slot drag-and-drop).
  - Some upstream settings and binds (about 15 of ~95 upstream config options, including recipe
    book button action, status effect position, recipe screenshots, button anchor/offset,
    inventory highlight style, craft-to-cursor/inventory binds, and delete-cursor-stack).
  - Runtime handlers for three stored config entries (`default_stack` bind, `copy_id` bind, and
    `miscraft_prevention` toggle — saved in `emi-client.toml` and shown in the UI, but not yet
    wired).
  - Loot tables (`Block Drops`, `Mob Drops`, `Chest Loot`) are collected from `loot_table_load`,
    so they only appear when loot tables load locally.
- **Differs**:
  - Settings are saved to `emi-client.toml` instead of `emi.css`, with `cheat`, `mod_name`, and
    `order` synced to Horizon's `Options > Mods > EMI`.
  - `Cheat mode` defaults to `Creative` (uses `give_stack` in Creative mode, `/give` otherwise).
  - Enum settings cycle inline on click rather than opening `ConfigEnumScreen`; the footer globe
    button saves the profile config instead of toggling a separate global config file.
  - Recipe, Recipe Tree, and Config screens hide the container behind them via `screen_render_pre`
    instead of replacing the screen, keeping the open workstation container alive.
- **Added beyond original**:
  - Built-in single-player AI opponent for the Chess sidebar.
  - `Item list order` setting (`Creative`, `ID`, `Name`, `Registry`).
  - Automatic forwarding of server recipe types via `datapack_sync` so generic modded recipes show
    up without a dedicated plugin.
  - 12 bundled translations (`en_us`, `ru_ru`, `de_de`, `fr_fr`, `es_es`, `pt_br`, `zh_cn`,
    `ja_jp`, `ko_kr`, `uk_ua`, `pl_pl`, `it_it`).
- **Not verified in-game**:
  - Workstation `+` transfer on Furnace, Stonecutter, Smithing Table, and Brewing Stand (covered by
    `emi-core` planner unit tests only).
  - `/give` fallback on a remote server.
  - Runtime execution of the `wasm32-wasip2` build (compile-checked in CI only).

### Visual parity details

- **Matches**:
  - Uses upstream MIT EMI texture sheets (`background.png`, `buttons.png`, `config.png`,
    `dash.png`, `grid.png`, `pieces.png`, `widgets.png`) with matching nine-patch and sprite
    coordinates.
  - Bottom-left `EMI` (rainbow hover) and `Tree` buttons, sidebar headers and 2px scrollbar,
    vanilla search box with yellow double-click highlight, and `Transparent` / `Modern` / `Vanilla`
    sidebar themes with dashed subpanels.
  - Centered Recipe Screen over the blurred world (no inventory behind it), overlapping category
    tabs, recessed workstation strip, flanking sidebars, and animated cooking arrow and flame.
  - Full-screen blurred dark Recipe Tree (`BoMScreen`), plus full-screen Config and Presets
    screens with rotating 3-color title, left-edge jump icons, collapsible groups with branch
    lines, and green `true` / red `false` buttons.
- **Missing or differs**:
  - `EmiNameWidget` switches backronyms every 100 ticks without the per-letter morph animation.
  - No `MicroTextRenderer`, no `DisabledToast` on `Ctrl+O`, no animated brewing bubbles/blaze bar
    (uses the standard arrow sprite), and no `ConfigEnumScreen` sub-screen.
  - Fluid slots draw colored bars with amounts rather than animated fluid textures.
  - Recipe Tree zoom scales node spacing instead of applying a matrix scale transform, and
    auto-fits vertically on short screens so `Total Cost` stays visible.
- **Not visually verified**:
  - Live side-by-side comparison against Java Minecraft running EMI.
  - In-game screenshots for Brewing, Anvil, Grinding, Smithing, World Interaction, Loot, and Chess
    screens.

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
  `&`, `*` (favorites), 36-entry history, right-click clear, and double-click inventory highlight.
- **Recipes**: Crafting (including dyeing, banner/book/map copy, shield, fireworks, tipped arrow,
  suspicious stew, decorated pot, and armor trim examples), Smelting, Blasting, Smoking, Campfire
  Cooking, Stonecutting, Smithing, Anvil Repairing & Enchanting, Grinding, Brewing, World
  Interaction, Composting, Fuel, Block/Mob/Chest Loot, Tags, and generic modded recipes, plus
  workstations, default recipes (`defaults.txt`), cost-per-batch tooltips, fluid units, and `+`
  recipe fill.
- **Recipe Tree (BoM)**: pan/zoom graph, Resolution Picker, `Shift+Click` auto-resolve, fold/raw
  toggles, batch multiplier (`xN` ideal batch), `Ctrl+R` random tree, `Ctrl+C` clear, and
  Craft-from-Tree mode (synthetic Favorites steps and chest highlighting).
- **Settings**: Config and Presets screens (`Productive`, `Recipe Book+`, `Low distraction`,
  `Empty search craftables`, `Extended binds`, `Restore defaults`), 13 active rebindable keybinds
  (plus 2 stored), Edit Mode hiding (`hidden.txt`), and `Ctrl+O` toggle.

## Testing and releasing

Run the core test suite with `cargo test --manifest-path src/core/Cargo.toml`.

To release, raise `version` in `horizon-mod.toml`, `Cargo.toml`, and `src/core/Cargo.toml`,
commit, and push an annotated tag `vX.Y.Z` (the Release workflow tests, packs the `.hmod`, and
publishes it with the tag message as release notes).

## Credits and license

Ported from [EMI](https://github.com/emilyploszaj/emi) by Emi, including its MIT-licensed GUI
textures and icon lettering. Licensed under the [MIT License](LICENSE).
