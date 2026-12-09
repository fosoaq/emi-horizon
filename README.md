# EMI for Horizon

A port of [EMI](https://github.com/emilyploszaj/emi), the item and recipe viewer, to
[Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition. It uses only the
public mod API (no mixins), so it is not tied to one client.

## What it does

- A searchable right-hand item list beside the inventory and containers, with every potion, splash
  and lingering potion brewing makes.
  - Search supports plain words (by id or translated name), `@mod`, `#tag`, `-negation`, `a | b`
    OR, `"quoted phrases"`, and `*` for favourites only. Right-click the search box to clear it.
- Left click an item (or press `R` over any item in the inventory, containers, or item list): opens
  EMI's **centered Recipe Screen** near the top of the screen while keeping the right-hand item list
  visible and interactive.
  - Tabs are ordered like EMI's `VanillaPlugin` (Crafting, Smelting, Blasting, Smoking, Campfire
    Cooking, Stonecutting, Smithing, Brewing, modded types), with workstation slots along the bottom
    bar, scrolling page/tab navigation, and full Back/Forward history (`Backspace` / mouse buttons
    4 & 5; `Esc` closes the recipe view without closing the container).
- Right click an item (or press `U`): shows all recipes that use it (direct-item recipes sorted
  before tag recipes, plus workstation uses and a `Tag` tab at the end).
- Special crafting shown with an example: dyeing, banner copying, shield patterns, book copying,
  tipped arrows, fireworks, map zooming, decorated pots, armor trims.
- `+` fill button on crafting recipes moves ingredients from your inventory into the open crafting
  grid (`Shift+click` for max; hovering `+` highlights missing ingredient slots in red).
- `T` **Recipe Tree (Bill of Materials)** button on craftable recipes calculates exact leftover-aware
  raw materials, inventory-counted missing items, and leftover intermediates, with adjustable batch
  size (`-` / `+`, `Shift` steps by 8).
- `A` over any item (including slots in the recipe screen) toggles favourites (component-aware, so
  individual potions are favourited independently, persisted between sessions).
- The mod an item comes from at the foot of every tooltip.
- **Options > Mods > EMI**: cheat mode (a click on the list gives the item preserving components:
  creative mode, or `/give` where you are an operator), mod name in tooltips, and list order (by id
  or by name).
- English and Russian.

## Testing

The game-independent core (`src/core/`, `emi-core`) includes an automated parity test suite checked
against original EMI (`emilyploszaj/emi`, branch `1.21`):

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

## Licence

MIT, like the original EMI. See `LICENSE`.
