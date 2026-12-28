# EMI for Horizon

A full port of [EMI](https://github.com/emilyploszaj/emi), the item and recipe viewer, to
[Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition. It uses only the
public mod API (no mixins), so one source tree compiles against stock Horizon (native and
`wasm32-wasip2`) as well as Mors.

## What it does

- **Unified 4-side Sidebar Manager** (`Left`, `Right`, `Top`, `Bottom`) across survival inventory,
  containers, workstations, and the **Creative inventory**:
  - Supports all EMI sidebar types: **Index**, **Craftables** (live inventory-aware craftable list),
    **Favorites**, **Lookup History**, **Craft History**, **Empty**, and **Chess** (playable 8x8
    minigame).
  - Supports **stacked subpanels** with a dashed divider (for example Craftables docked below
    Favorites), **3 themes** (`Transparent`, `Vanilla`, `Modern`), configurable columns/rows/margins,
    header page cycling, scroll-wheel paging, automatic screen exclusion avoidance (such as the
    vanilla Recipe Book), and drag-and-drop reordering in Favorites.
  - **Exact Creative-tab item order** (default), plus `Registry`, `ID`, and `Name` sorting, and
    `Creative` or `Registry` index sources, including every brewed potion variant and component-rich
    creative stack.
- **Full EMI Search Syntax**:
  - Plain text (name or ID), `@mod`, `#tag` (covering **every** item tag), `$tooltip`, `/regex/`,
    `"quoted phrases"`, `-negation`, `a | b` OR, `a & b` AND, and `*` favorites.
  - 36-entry search history (`Up` / `Down`), right-click to clear, and **double-click inventory
    search highlight** (yellow border dimming non-matching slots in your inventory and open
    containers).
- **In-Game EMI Configuration Screen** (`EMI` button at bottom-left of any inventory/container screen):
  - Full-screen Minecraft menu layout with animated 3-color rotating EMI title, left-edge section
    jump icons (`config.png`), collapsible groups and subgroups with tree lines, vanilla toggle
    (`true`/`false`), enum, numeric stepper, and keybind buttons, live search, `Reset`, and
    a dedicated **Presets** screen (`Productive`, `Recipe Book+`, `Low distraction`, `Empty search
    craftables`, `Extended binds`, `Restore defaults`).
  - Persisted to `emi-client.toml` via Horizon's config system, with legacy Options > Mods > EMI
    settings kept in sync.
  - **15 rebindable keybinds** (with `Ctrl`/`Shift`/`Alt` modifier capture), including `Ctrl+O`
    (toggle EMI visibility), `Ctrl+F` (focus search), `R` (Recipes), `U` (Uses), `A` (Favorite),
    `Backspace` (History Back), `Ctrl+D` (Default recipe), `Ctrl+C` (Copy ID), and Edit Mode hiding.
- **Centered Recipe Screen** (left-click / `R` for Recipes, right-click / `U` for Uses, over any
  slot in inventories, containers, creative tabs, or sidebars):
  - Opens as a clean standalone vertically centered screen over the blurred live world (without the
    inventory drawn behind it), rendered with EMI's nine-patch panels, overlapping category tabs,
    slot/arrow/flame widgets, and `buttons.png` controls, flanked by EMI sidebars.
  - Full `VanillaPlugin` category ordering: **Crafting**, **Smelting**, **Blasting**, **Smoking**,
    **Campfire Cooking**, **Stonecutting**, **Smithing**, **Anvil Repairing** (material repair,
    tool combining, and enchanting via live enchantment registry), **Grinding** (repair and
    disenchanting with XP ranges), **Brewing**, **World Interaction** (fluid buckets, cobble/stone/
    obsidian/basalt generators, water bottles, mud, concrete hardening, axe stripping, copper
    waxing/unwaxing/scraping, pumpkin shearing, tall flower bonemealing, tilling, pathing),
    **Composting**, **Fuel**, **Block Drops**, **Mob Drops**, **Chest Loot**, **Information**,
    and **modded recipe types** (with automatic `datapack_sync` and item + fluid JSON parsing).
  - Special crafting examples: dyeing, banner copying, shield patterns, book copying, tipped arrows,
    fireworks, map zooming & cloning, suspicious stew, decorated pots, armor trims.
  - Configurable workstation placement (`Bottom`, `Left`, `Right`, `None`), **Default Recipe (`★`)**
    pinning (`defaults.txt`), **Cost per batch** tooltips on recipe outputs, configurable fluid units
    (`mB`, `L`, `Droplets`), and optional recipe IDs in Dev mode.
  - **`+` Fill button** on Crafting, Furnace, Blast Furnace, Smoker, Stonecutter (including recipe
    button selection), Smithing Table, and Brewing Stand (`Shift+click` for max; hovering highlights
    missing ingredients in red).
- **Full-Screen Interactive Recipe Tree (Bill of Materials)** (`Tree` button on recipes or bottom-left corner):
  - Node-by-node crafting graph with **drag-to-pan** and **scroll-to-zoom**, orthogonal connectors,
    and leftover-aware raw/missing/leftover totals.
  - Left-click any node to open the **Recipe Resolution Picker** (tag substitutions and alternative
    recipes), `Shift+Left-click` to **auto-resolve** from items in your inventory, right-click to
    fold/unfold, `Shift+Right-click` to mark as Raw/Base.
  - Batch multiplier (`-`/`+`, scroll, `Shift +/-16`, `Ctrl x2 / /2`, click `xN` for ideal
    zero-leftover batch), `Ctrl+R` random recipe tree, `Ctrl+C` clear tree.
  - **Craft-from-Tree mode**: pins live step-by-step crafting progress (color-coded Ready / Partial /
    Uncraftable / Raw Missing) into the Favorites sidebar and highlights needed materials inside open
    containers and chests.
- **Component-aware Creative Cheat Mode**: uses Horizon's `give_stack` in Creative mode (preserving
  full item components without chat commands) or `/give` when operator.
- **12 languages**: English (`en_us`), Russian (`ru_ru`), German (`de_de`), French (`fr_fr`),
  Spanish (`es_es`), Brazilian Portuguese (`pt_br`), Simplified Chinese (`zh_cn`), Japanese (`ja_jp`),
  Korean (`ko_kr`), Ukrainian (`uk_ua`), Polish (`pl_pl`), and Italian (`it_it`).

## Testing

The game-independent core (`src/core/`, `emi-core`) includes a 34-test parity suite verified against
upstream EMI (`emilyploszaj/emi`, branch `1.21`), including 100% key parity across all 12
translation files:

```sh
cargo test --manifest-path src/core/Cargo.toml
```

CI additionally fetches the public stock Horizon Mod SDK (`api-source.tar.xz` from
`horizon-rust/horizon`) and verifies both native (`cargo check`) and WASM
(`cargo check --target wasm32-wasip2`) compilation on every push and pull request.

See [ROADMAP.md](ROADMAP.md) for the complete parity checklist.

## Building

EMI is packaged as a `.hmod` built by the launcher against your Horizon build:

1. Pack the folder with `python3 tools/pack_hmod.py . dist`.
2. Put the `.hmod` into your launcher's mods folder and **Build**.
3. `[native] horizon` in `horizon-mod.toml` names the Horizon build it is pinned to. Because EMI
   uses only the public mod API (zero mixins), it compiles cleanly on both stock Horizon and Mors by
   pointing `[native] horizon` at your target build.

## Releasing

Raise `version` in `horizon-mod.toml`, `Cargo.toml` and `src/core/Cargo.toml` (CI checks they
agree), commit, then tag and push:

```sh
git tag -a vX.Y.Z -m "What changed, in a line or two"
git push origin vX.Y.Z
```

The **Release** workflow runs the test suite, packs the `.hmod` (`tools/pack_hmod.py`), and attaches
it to a GitHub release using the annotated tag's message as release notes.

## Licence

MIT, like the original EMI. See `LICENSE`.
