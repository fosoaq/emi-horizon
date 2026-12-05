# EMI for Horizon

A port of [EMI](https://github.com/emilyploszaj/emi), the item and recipe viewer, to
[Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition. It is built on the mod API's own
item panel, with no mixins, so it is not tied to one client.

## What it does

- A searchable list of every item beside the inventory and containers (search by id or by translated name;
  `@namespace` keeps one mod's items), with every potion, splash and lingering potion brewing makes.
- Left click an item (or `R` over any item, the inventory's too): the recipes that make it, in tabs by station
  (crafting table, furnace, blast furnace, smoker, campfire, stonecutter, smithing table, brewing stand, and the
  types other mods add). Right click (or `U`): the recipes that use it.
- Special crafting shown with an example: dyeing, banner copying, shield patterns, book copying, tipped arrows,
  fireworks, map zooming, decorated pots, armor trims.
- A **raw materials** tab for craftable items: everything it takes down to base items, with counts, and what is
  still missing once your inventory is counted.
- A **tags** tab: the tags an item belongs to (as recipes name them), each with all its items.
- The `+` button on crafting recipes moves the ingredients from your inventory into the open crafting grid.
- `A` over an item favourites it. Favourites lead the list and are kept between sessions; a search that starts
  with `*` lists only them.
- The mod an item comes from at the foot of every tooltip.
- **Options > Mods > EMI**: cheat mode (a click on the list gives the item: creative mode, or `/give` where you are
  an operator), the mod name in tooltips, and the list order (by id or by name).
- English and Russian.

Not done yet: see [ROADMAP.md](ROADMAP.md) (fluids, loot and world drops, a look of its own).

## Building

It is a native mod (Rust source built by the launcher against your game build):

1. Pack the folder as a `.hmod` (`horizon-mod.toml`, `Cargo.toml`, `src/`, `assets/`).
2. Put it where your launcher builds mods and build. In Mors: the Library's mods folder and **Build**.
3. Pin: `[native] horizon` in `horizon-mod.toml` is the Horizon build it was written against. Use the build your
   game runs; EMI uses only the public mod API (no `[[native.mixin]]` rows), so a nearby build normally works
   by changing that one line.

Status: tested on the Mors fork of Horizon (macOS, arm64). Stock Horizon builds are untested.

## Licence

MIT, like the original EMI. See `LICENSE`.
