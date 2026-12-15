# EMI for Horizon

A port of [EMI](https://github.com/emilyploszaj/emi), the item and recipe viewer, to
[Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition. It uses only the
public mod API (no mixins), so it is not tied to one client.

## What it does

- A searchable right-hand item list beside the inventory, containers, and **Creative inventory**
  (via a dedicated custom right-hand Creative Mode item panel), with every potion, splash, and
  lingering potion brewing makes.
  - Search supports plain words (by id or translated name), `@mod`, `#tag` (covering **every** item
    tag, including tags no recipe references such as `#swords`), `-negation`, `a | b` OR,
    `"quoted phrases"`, and `*` for favourites only. Right-click the search box to clear it.
- **Dedicated left-hand Favourites Sidebar** beside survival inventory, container, workstation, and
  creative screens, automatically avoiding screen exclusion areas (such as the vanilla Recipe Book),
  with pagination (`< 1 / N >`), scroll-wheel paging, hover tooltips, and component-aware persistence
  between sessions.
- Left click an item or fluid (or press `View Recipes`, default `R`, over any item in the inventory,
  containers, creative tabs, right item list, or left favourites sidebar): opens EMI's **centered
  Recipe Screen** near the top of the screen while keeping both sidebars visible and interactive.
  - Tabs are ordered like EMI's `VanillaPlugin`: Crafting, Smelting, Blasting, Smoking, Campfire
    Cooking, Stonecutting, Smithing, Brewing, **World Interaction** (fluid buckets, water bottles,
    mud, concrete hardening, axe stripping, tilling, pathing), **Composting**, **Fuel**,
    **Block Drops**, **Mob Drops**, **Chest Loot**, and **modded recipe types** (with automatic
    `datapack_sync` and item + fluid JSON parsing).
  - Workstation slots along the bottom bar, scrolling page/tab navigation, and full Back/Forward
    history (`History Back`, default `Backspace`, or mouse buttons 4 & 5; `Esc` closes the recipe
    view without closing the container).
- Right click an item or fluid (or press `View Uses`, default `U`): shows all recipes that use it
  (direct-item recipes sorted before tag recipes, plus workstation uses and a complete `Tag` tab at
  the end).
- **Fluids & fluid containers**: renders fluid inputs and outputs with Horizon's native fluid
  renderer (`1B` / `250mB` badges and localized fluid tooltips), supports clicking fluids for
  Recipes/Uses, and parses fluid fields in third-party modded machine recipes.
- **Fuel, Composting & Loot Tables**: live furnace fuel burn times, composter chances, and
  block/mob/chest loot drops (with per-drop probabilities in tooltips) indexed automatically on
  world load and `/reload`.
- Special crafting shown with an example: dyeing, banner copying, shield patterns, book copying,
  tipped arrows, fireworks, map zooming, decorated pots, armor trims.
- **`+` Fill button** on crafting recipes AND workstation recipes (**Furnace, Blast Furnace, Smoker,
  Stonecutter** — including selecting the exact stonecutting recipe button — **Smithing Table, and
  Brewing Stand**) moves ingredients from your inventory into the open station (`Shift+click` for
  max; hovering `+` highlights missing ingredient slots in red).
- **`T` Interactive Recipe Tree (Bill of Materials)** on Crafting, Cooking, Stonecutting, Smithing,
  and Brewing recipes renders a node-by-node crafting tree with orthogonal connectors and leftover-aware
  raw/missing/leftover totals:
  - Left-click any node to open EMI's **Recipe Resolution Picker** and switch to an alternative
    recipe (including tag substitutions like Birch Planks instead of Oak Planks, or expanding base
    items like Iron Ingot via Smelting/Blasting) or mark it as a Raw/Base material.
  - Right-click a node to fold/unfold its branch; `Shift+Right-click` toggles Raw/Base directly.
  - Adjust batch size with `-` / `+` (`Shift` steps by 8), or click the `xN` batch label to snap to
    the **ideal zero-leftover batch**; click `R` in the header to reset custom recipe choices.
- **Rebindable keys** under **Options > Controls > EMI**: `View Recipes` (`R`), `View Uses` (`U`),
  `Toggle Favorite` (`A`), and `History Back` (`Backspace`).
- The mod an item comes from at the foot of every tooltip.
- **Options > Mods > EMI**: cheat mode (a click on the item list or favourites sidebar gives the item
  preserving components: direct creative give in creative mode, or `/give` where you are an operator),
  mod name in tooltips, and list order (`ID`, `Name`, or `Registry`).
- **12 languages**: English (`en_us`), Russian (`ru_ru`), German (`de_de`), French (`fr_fr`),
  Spanish (`es_es`), Brazilian Portuguese (`pt_br`), Simplified Chinese (`zh_cn`), Japanese (`ja_jp`),
  Korean (`ko_kr`), Ukrainian (`uk_ua`), Polish (`pl_pl`), and Italian (`it_it`).

## Testing

The game-independent core (`src/core/`, `emi-core`) includes an automated 27-test parity suite
checked against original EMI (`emilyploszaj/emi`, branch `1.21`), including validation of all 12
translation files:

```sh
cargo test --manifest-path src/core/Cargo.toml
```

Not done yet: see [ROADMAP.md](ROADMAP.md).

## Building

It is a native mod (Rust source built by the launcher against your game build):

1. Pack the folder as a `.hmod` (`horizon-mod.toml`, `Cargo.toml`, `src/`, `assets/`).
2. Put it where your launcher builds mods and build. In Mors: the Library's mods folder and **Build**.
3. Pin: `[native] horizon` in `horizon-mod.toml` is the Horizon build it was written against. Use the
   build your game runs; EMI uses only the public mod API (no `[[native.mixin]]` rows), so a nearby
   build normally works by changing that one line.

Status: tested on the Mors fork of Horizon (macOS, arm64). Stock Horizon builds are untested.

## Releasing

Raise `version` in `horizon-mod.toml`, `Cargo.toml` and `src/core/Cargo.toml` (CI checks they agree), commit, then tag and push:

```sh
git tag -a vX.Y.Z -m "What changed, in a line or two"
git push origin vX.Y.Z
```

The workflow **Release** runs the tests, packs the `.hmod` (`tools/pack_hmod.py`) and attaches it to a GitHub release;
the tag's message becomes the release notes. Mors' launcher then offers the new version in Discover within a few hours.

## Licence

MIT, like the original EMI. See `LICENSE`.
