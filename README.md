# EMI for Horizon

A port of [EMI](https://github.com/emilyploszaj/emi), the item and recipe viewer, to
[Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition. It is built on the mod API's own
item panel, with no mixins, so it is not tied to one client.

## What it does

- A searchable list of every item beside the inventory and containers (search by id or by translated name).
- Left click an item: the recipes that make it, in tabs by station (crafting table, furnace, blast furnace, smoker,
  campfire, stonecutter, smithing table, and the types other mods add). Right click: the recipes that use it.
- A **raw materials** tab for craftable items: everything it takes down to base items, with counts.
- The `+` button on crafting recipes moves the ingredients from your inventory into the open crafting grid.
- `A` over an item favourites it. Favourites lead the list and are kept between sessions; a search that starts
  with `*` lists only them.

Not done yet: recipe tree with your inventory taken into account, fluids, a view of loot and world recipes, and a
look of its own (the panel is the game's).

## Building

It is a native mod (Rust source built by the launcher against your game build):

1. Pack the folder as a `.hmod` (`horizon-mod.toml`, `Cargo.toml`, `src/`).
2. Put it where your launcher builds mods and build. In Mors: the Library's mods folder and **Build**.
3. Pin: `[native] horizon` in `horizon-mod.toml` is the Horizon build it was written against. Use the build your
   game runs; EMI uses only the public mod API (no `[[native.mixin]]` rows), so a nearby build normally works
   by changing that one line.

Status: tested on the Mors fork of Horizon (macOS, arm64). Stock Horizon builds are untested.

## Licence

MIT, like the original EMI. See `LICENSE`.
