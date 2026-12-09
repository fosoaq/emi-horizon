//! EMI for Horizon: an item and recipe viewer ported from EMI (https://github.com/emilyploszaj/emi, MIT).
//!
//! Behaviour follows original EMI:
//! - Searchable item list in the right sidebar (`@mod`, `#tag`, `-negation`, `a | b`, `"quotes"`, `*favorites`).
//! - Left click (or `R`) opens the centered near-top EMI Recipe Screen showing the actual recipes that
//!   produce the item (Crafting -> Smelting -> Blasting -> Smoking -> Campfire -> Stonecutting -> Smithing
//!   -> Brewing -> Modded), while keeping the right-side item list visible and interactive.
//! - Right click (or `U`) opens Uses (sorted by smallest ingredient presence, plus workstation uses & tags).
//! - Each craftable recipe provides a `+` Fill button (Shift for max; highlights missing slots on hover)
//!   and a `T` Tree button opening EMI's leftover-aware Recipe Tree / Raw Materials breakdown.
//! - Full Back/Forward navigation history (Backspace / Mouse Back / Mouse Forward) and Escape to close.
//! - `A` toggles component-aware favorites (persisted across sessions); cheat mode gives stacks preserving components.

mod recipes;
mod ui;

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;

use emi_core::bom::{compute_bom, BomReport};
use emi_core::history::History;
use emi_core::layout::{
    compute_layout, hit_test, rect_contains, HitTarget, RecipeScreenState, ScreenLayout,
};
use emi_core::model::{format_give_command, format_mod_name, ItemEntry, StackKey};
use emi_core::recipes::RecipeIndex;
use emi_core::search::{SearchItem, SearchQuery};
use mod_api::{
    ClientHost, ClientTickPostEvent, ConfigPath, Flow, Hooks, ItemKey, PanelEvent, PanelStyle,
    RenderFramePostEvent, ScreenClosingEvent, ScreenKeyPressedPreEvent,
    ScreenMouseButtonPressedPreEvent, ScreenMouseScrolledPreEvent, ScreenRenderForegroundEvent,
    ScreenRenderPostEvent, Stack,
};

pub(crate) const ID: &str = "emi";
const FAVORITES: &str = "favorites.txt";

/// Setting keys (Options > Mods > EMI).
pub(crate) const CHEAT: &str = "cheat";
pub(crate) const MOD_NAME: &str = "mod_name";
pub(crate) const ORDER: &str = "order";

/// The selected language's text for `emi.<key>`, else the English fallback.
pub(crate) fn tr(host: &dyn ClientHost, key: &str, english: &str) -> String {
    host.translate(&format!("{ID}.{key}"))
        .unwrap_or_else(|| english.to_owned())
}

pub(crate) fn name_of(host: &dyn ClientHost, id: &str) -> String {
    let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id));
    let path = path.replace('/', ".");
    ["item", "block"]
        .iter()
        .find_map(|kind| host.translate(&format!("{kind}.{namespace}.{path}")))
        .unwrap_or_default()
}

/// Deferred mutable host operations queued from read-only screen input hooks and executed on the
/// very next frame (`render_frame_post` / `client_tick_post`).
enum PendingAction {
    TransferRecipe { id: String, max: bool },
    Give { entry: ItemEntry, full: bool },
    RefreshItems,
    SaveFavorites,
    ClearSearch,
}

struct State {
    ids: HashMap<ItemKey, String>,
    id_to_key: HashMap<String, ItemKey>,
    index: RecipeIndex,
    all: Vec<(Stack, SearchItem)>,
    shown: Vec<Stack>,
    query: String,
    favorites: Vec<StackKey>,
    history: History<RecipeScreenState>,
    opened_at: Instant,
    last_mouse: [f32; 2],
    last_screen_size: [f32; 2],
    last_right_panel_left: Option<f32>,
    search_focused: bool,
    pending: Vec<PendingAction>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            ids: HashMap::new(),
            id_to_key: HashMap::new(),
            index: RecipeIndex::default(),
            all: Vec::new(),
            shown: Vec::new(),
            query: String::new(),
            favorites: Vec::new(),
            history: History::default(),
            opened_at: Instant::now(),
            last_mouse: [0.0, 0.0],
            last_screen_size: [640.0, 360.0],
            last_right_panel_left: None,
            search_focused: false,
            pending: Vec::new(),
        }
    }
}

#[derive(Default)]
struct Emi(Mutex<State>);

/// Compute the left edge of Horizon's right-side item panel (`PanelStyle::Viewer` layout from
/// `native_panel.rs:443-460`), returning `None` if the screen is too narrow to show the panel.
fn compute_right_panel_left(screen_w: f32, container_rect: [f32; 4]) -> Option<f32> {
    let window_right = container_rect[0] + container_rect[2];
    let left = window_right + 8.0;
    let right = screen_w - 8.0;
    let columns = (((right - left) / 18.0).floor().max(0.0) as usize).min(12);
    (columns >= 2).then_some(left)
}

/// Gives the player `count` of `entry`: through the creative inventory when plain + creative,
/// else by `/give` (preserving item components like potion effects).
fn give_entry(
    host: &mut dyn ClientHost,
    id_to_key: &HashMap<String, ItemKey>,
    entry: &ItemEntry,
    full: bool,
) {
    let Some(&key) = id_to_key.get(&entry.id) else { return };
    let count = if full {
        host.max_stack_size(key).unwrap_or(64).max(1)
    } else {
        1
    };
    let creative = host
        .local_player()
        .and_then(|player| player.is_creative(host))
        .unwrap_or(false);
    if creative && entry.components.is_empty() && host.give(key, count).is_ok() {
        return;
    }
    let _ = host.send_chat(&format_give_command(entry, count));
}

impl State {
    fn reset_world(&mut self) {
        self.ids.clear();
        self.id_to_key.clear();
        self.index = RecipeIndex::default();
        self.all.clear();
        self.shown.clear();
        self.history.close();
        self.search_focused = false;
        self.pending.clear();
    }

    fn load(&mut self, host: &mut dyn ClientHost) {
        let mut ids = host.registry_entries("minecraft:item").unwrap_or_default();
        ids.sort_by_key(|id| id.to_string());
        self.ids.clear();
        self.id_to_key.clear();

        for id in &ids {
            let text = id.to_string();
            if text == "minecraft:air" {
                continue;
            }
            if let Some(key) = host.item_key(id) {
                self.ids.insert(key, text.clone());
                self.id_to_key.insert(text, key);
            }
        }

        // Build complete recipe & tag index once per world load.
        self.index = recipes::build_index(host, &self.ids);
        let potions = recipes::potions(host, &self.id_to_key);

        let mut items: Vec<(Stack, SearchItem, String)> = Vec::new();
        for id in ids {
            let text = id.to_string();
            if text == "minecraft:air" {
                continue;
            }
            let Some(&key) = self.id_to_key.get(&text) else { continue };
            let tags = self
                .index
                .item_tags
                .get(&text)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let name = name_of(host, &text);
            items.push((
                Stack { item: key, count: 1, components: String::new() },
                SearchItem::new(StackKey::plain(&text), &name, tags),
                name.clone(),
            ));
            for variant in potions.iter().filter(|stack| stack.item == key) {
                let vname = recipes::display_name(host, &self.id_to_key, &text, &variant.components);
                items.push((
                    variant.clone(),
                    SearchItem::new(StackKey::new(&text, &variant.components), &vname, tags),
                    vname,
                ));
            }
        }

        // Order 1: by translated name (A to Z); else by id, keeping each mod's items together.
        if host.setting_choice(ORDER) == Some(1) {
            items.sort_by(|a, b| a.2.to_lowercase().cmp(&b.2.to_lowercase()));
        }
        self.all = items.into_iter().map(|(stack, search, _)| (stack, search)).collect();
    }

    fn refilter(&mut self) {
        let parsed = SearchQuery::parse(&self.query);
        let mut fav_matches = Vec::new();
        let mut other_matches = Vec::new();
        for (stack, item) in &self.all {
            let is_fav = self.favorites.contains(&item.key);
            if parsed.matches(item, is_fav) {
                if is_fav {
                    fav_matches.push(stack.clone());
                } else {
                    other_matches.push(stack.clone());
                }
            }
        }
        fav_matches.extend(other_matches);
        self.shown = fav_matches;
    }

    fn load_favorites(&mut self, host: &dyn ClientHost) {
        let Ok(path) = ConfigPath::new(FAVORITES) else { return };
        let Ok(bytes) = host.data_files().read(&path) else { return };
        self.favorites = String::from_utf8_lossy(&bytes)
            .lines()
            .filter_map(StackKey::from_line)
            .filter(|k| self.id_to_key.contains_key(&k.id))
            .collect();
    }

    fn save_favorites(&self, host: &dyn ClientHost) {
        let Ok(path) = ConfigPath::new(FAVORITES) else { return };
        let lines: Vec<String> = self.favorites.iter().map(StackKey::to_line).collect();
        let _ = host.data_files().write(&path, lines.join("\n").as_bytes());
    }

    fn toggle_favorite(&mut self, key: StackKey) {
        match self.favorites.iter().position(|k| *k == key) {
            Some(at) => {
                self.favorites.remove(at);
            }
            None => self.favorites.push(key),
        }
    }

    fn show_items(&mut self, host: &mut dyn ClientHost, in_search_event: bool) {
        self.refilter();
        // During `PanelEvent::Search`, Horizon keeps the search box open even when `items` is empty.
        // Outside a search event, sending an empty list would hide the panel, so keep a placeholder
        // barrier only if the query matched nothing outside `Search`.
        let items = if self.shown.is_empty() && !in_search_event {
            self.all
                .iter()
                .find(|(_, item)| item.key.id == "minecraft:barrier")
                .map(|(s, _)| vec![s.clone()])
                .unwrap_or_default()
        } else {
            self.shown.clone()
        };
        host.panel_items(ID, items);
    }

    fn stack_to_entry(&self, stack: &Stack) -> Option<ItemEntry> {
        let id = self.ids.get(&stack.item)?;
        Some(ItemEntry::with_components(id, stack.count.max(1), &stack.components))
    }

    fn open_recipes(&mut self, entry: &ItemEntry, uses: bool) {
        let tabs = if uses {
            self.index.uses_for(entry)
        } else {
            self.index.recipes_for(entry)
        };
        if let Some(screen) = RecipeScreenState::recipes(tabs) {
            self.history.open(screen);
            self.opened_at = Instant::now();
            self.search_focused = false;
        }
    }

    fn open_workstation(&mut self, workstation_id: &str) {
        let tabs = self.index.recipes_for_workstation(workstation_id);
        if let Some(screen) = RecipeScreenState::recipes(tabs) {
            self.history.open(screen);
            self.opened_at = Instant::now();
            self.search_focused = false;
        }
    }

    fn open_all_recipes(&mut self) {
        let tabs = self.index.all_recipes();
        if let Some(screen) = RecipeScreenState::recipes(tabs) {
            self.history.open(screen);
            self.opened_at = Instant::now();
            self.search_focused = false;
        }
    }

    fn current_bom(&self, host: &dyn ClientHost) -> Option<BomReport> {
        let RecipeScreenState::Bom { recipe, batches } = self.history.current()? else {
            return None;
        };
        let inv = recipes::inventory_snapshot(host, &self.ids);
        compute_bom(&self.index, recipe, *batches, &inv)
    }

    fn current_layout(&self, host: &dyn ClientHost) -> Option<ScreenLayout> {
        let state = self.history.current()?;
        let bom = self.current_bom(host);
        Some(compute_layout(
            state,
            self.last_screen_size[0],
            self.last_screen_size[1],
            self.last_right_panel_left,
            bom.as_ref(),
        ))
    }

    fn cycle_tick(&self) -> usize {
        self.opened_at.elapsed().as_secs() as usize
    }

    fn drain_pending(&mut self, host: &mut dyn ClientHost) {
        let actions = std::mem::take(&mut self.pending);
        for action in actions {
            match action {
                PendingAction::TransferRecipe { id, max } => {
                    host.transfer_recipe_id(&id, max);
                }
                PendingAction::Give { entry, full } => {
                    give_entry(host, &self.id_to_key, &entry, full);
                }
                PendingAction::RefreshItems => {
                    self.show_items(host, false);
                }
                PendingAction::SaveFavorites => {
                    self.save_favorites(host);
                }
                PendingAction::ClearSearch => {
                    host.panel_search(ID, "");
                    self.query.clear();
                    self.show_items(host, false);
                }
            }
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for Emi {
    fn register(&self, registrar: &mut dyn mod_api::Registrar, _: &mod_api::RegistrationContext) {
        let settings = [
            mod_api::SettingSpec::toggle(CHEAT, "emi.settings.cheat", false)
                .tooltip("emi.settings.cheat.tooltip"),
            mod_api::SettingSpec::toggle(MOD_NAME, "emi.settings.mod_name", true)
                .tooltip("emi.settings.mod_name.tooltip"),
            mod_api::SettingSpec::choice(
                ORDER,
                "emi.settings.order",
                ["emi.settings.order.id", "emi.settings.order.name"],
                0,
            ),
        ];
        for setting in settings {
            let _ = registrar.register_setting(setting);
        }
    }

    fn setting_changed(&self, host: &mut dyn ClientHost, event: &mut mod_api::SettingChangedEvent<'_>) {
        if event.mod_id != ID || event.key != ORDER {
            return;
        }
        let mut state = self.0.lock().unwrap();
        if state.all.is_empty() {
            return;
        }
        state.load(host);
        state.show_items(host, false);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        let mut state = self.0.lock().unwrap();
        if host.local_player().is_none() {
            if !state.all.is_empty() {
                state.reset_world();
            }
            return;
        }
        state.drain_pending(host);
        if !state.all.is_empty() {
            return;
        }
        state.load(host);
        state.load_favorites(host);
        if state.all.is_empty() {
            return;
        }
        host.panel_style(ID, PanelStyle::Viewer);
        // Ensure Horizon's built-in right-panel recipe mode is always cleared: EMI renders its
        // own centered near-top Recipe Screen while keeping the right panel as the item list.
        host.panel_recipes(ID, "", Vec::new(), 0, Vec::new());
        state.show_items(host, false);
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, _: &mut RenderFramePostEvent) {
        if let Ok(mut state) = self.0.try_lock() {
            if !state.pending.is_empty() {
                state.drain_pending(host);
            }
        }
    }

    /// Ask the server to send every recipe type so modded machines' recipes are visible too.
    fn datapack_sync(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::DatapackSyncEvent<'_>) {
        *event.recipe_types = host.recipe_types().to_vec();
    }

    /// Suppress underlying container slot tooltips when the centered EMI Recipe Screen covers the
    /// container; otherwise append the blue italic mod name at the foot of item tooltips.
    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut mod_api::ItemTooltipEvent<'_>) {
        let Ok(state) = self.0.try_lock() else { return };
        if state.history.is_open()
            && state
                .last_right_panel_left
                .is_none_or(|rp| state.last_mouse[0] < rp)
        {
            event.lines.clear();
            return;
        }
        if host.setting_bool(MOD_NAME) == Some(false) {
            return;
        }
        let Some(id) = state.ids.get(&event.stack.item()) else { return };
        let namespace = id.split(':').next().unwrap_or("minecraft");
        let mut style = mod_api::text::TextStyle::default();
        style.color = Some("blue".into());
        style.italic = Some(true);
        event
            .lines
            .push((mod_api::Text::literal(format_mod_name(namespace)).with_style(style), u32::MAX));
    }

    fn panel_event(&self, host: &mut dyn ClientHost, event: &mut mod_api::PanelEventEvent) {
        if event.mod_id != ID {
            return;
        }
        let mut state = self.0.lock().unwrap();
        match event.event.clone() {
            PanelEvent::Search(text) => {
                state.query = text;
                state.show_items(host, true);
            }
            PanelEvent::Clicked { index, right } => {
                let Some(stack) = state.shown.get(index as usize).cloned() else { return };
                let Some(entry) = state.stack_to_entry(&stack) else { return };
                if host.setting_bool(CHEAT) == Some(true) {
                    give_entry(host, &state.id_to_key, &entry, !right);
                } else {
                    state.open_recipes(&entry, right);
                }
            }
            PanelEvent::Key { key, stack } => {
                let Some(entry) = state.stack_to_entry(&stack) else { return };
                match key.as_str() {
                    "key.keyboard.a" => {
                        state.toggle_favorite(entry.identity());
                        state.save_favorites(host);
                        state.show_items(host, false);
                    }
                    "key.keyboard.r" => state.open_recipes(&entry, false),
                    "key.keyboard.u" => state.open_recipes(&entry, true),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// Draw the centered near-top EMI Recipe Screen during `Foreground` so Horizon's right-side
    /// item panel tooltips still render cleanly on top when hovering the right sidebar.
    fn screen_render_foreground(&self, host: &dyn ClientHost, event: &mut ScreenRenderForegroundEvent<'_>) {
        if event.screen.id != "inventory" {
            return;
        }
        let Ok(mut state) = self.0.try_lock() else { return };
        let screen_size = event.draw.size();
        state.last_screen_size = screen_size;
        state.last_mouse = event.screen.mouse;
        state.last_right_panel_left = compute_right_panel_left(screen_size[0], event.screen.rect);

        if !state.history.is_open() {
            return;
        }
        let Some(screen_state) = state.history.current().cloned() else { return };
        let bom_report = state.current_bom(host);
        let layout = compute_layout(
            &screen_state,
            screen_size[0],
            screen_size[1],
            state.last_right_panel_left,
            bom_report.as_ref(),
        );
        let inventory = recipes::inventory_snapshot(host, &state.ids);
        let cycle = state.cycle_tick();
        ui::draw_recipe_screen(
            host,
            event.draw,
            &screen_state,
            &layout,
            &state.id_to_key,
            &inventory,
            state.last_right_panel_left,
            event.screen.mouse,
            cycle,
        );
    }

    /// Draw the centered EMI Recipe Screen's hover tooltips during `Post` (above everything).
    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if event.screen.id != "inventory" {
            return;
        }
        let Ok(state) = self.0.try_lock() else { return };
        if !state.history.is_open() {
            return;
        }
        let Some(screen_state) = state.history.current() else { return };
        let bom_report = state.current_bom(host);
        let layout = compute_layout(
            screen_state,
            state.last_screen_size[0],
            state.last_screen_size[1],
            state.last_right_panel_left,
            bom_report.as_ref(),
        );
        let inventory = recipes::inventory_snapshot(host, &state.ids);
        ui::draw_recipe_tooltip(
            host,
            event.draw,
            screen_state,
            &layout,
            &state.id_to_key,
            &inventory,
            bom_report.as_ref(),
            event.screen.mouse,
            state.cycle_tick(),
        );
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if event.screen.id != "inventory" {
            return Flow::Continue;
        }
        let Ok(mut state) = self.0.try_lock() else {
            return Flow::Continue;
        };
        let [mx, my] = event.screen.mouse;
        state.last_mouse = [mx, my];

        // Track search box focus on the right-side item panel; right-clicking the search box
        // clears it immediately (matching EMI's `EmiSearchWidget`).
        if let Some(rp) = state.last_right_panel_left {
            if mx >= rp {
                let on_search = my >= state.last_screen_size[1] - 26.0;
                if on_search && event.button == 1 {
                    state.search_focused = true;
                    state.pending.push(PendingAction::ClearSearch);
                    return Flow::Cancel;
                }
                state.search_focused = on_search;
                // Let Horizon's right-side item panel handle clicks on its items/search/arrows!
                return Flow::Continue;
            }
        }
        state.search_focused = false;

        if !state.history.is_open() {
            return Flow::Continue;
        }

        // Mouse Back (3) and Mouse Forward (4) navigate EMI history.
        if event.button == 3 {
            state.history.back();
            return Flow::Cancel;
        }
        if event.button == 4 {
            state.history.forward();
            return Flow::Cancel;
        }

        let right_click = event.button == 1;
        let shift = (event.modifiers & 1) != 0;
        let Some(layout) = state.current_layout(host) else {
            return Flow::Continue;
        };
        let cycle = state.cycle_tick();
        let target = hit_test(&layout, mx, my);

        match target {
            HitTarget::TabPrev => {
                if let Some(cur) = state.history.current_mut() {
                    cur.step_tab_page(-1);
                }
                Flow::Cancel
            }
            HitTarget::TabNext => {
                if let Some(cur) = state.history.current_mut() {
                    cur.step_tab_page(1);
                }
                Flow::Cancel
            }
            HitTarget::Tab(idx) => {
                if let Some(cur) = state.history.current_mut() {
                    cur.set_tab(idx as isize);
                }
                Flow::Cancel
            }
            HitTarget::CategoryPrev => {
                if let Some(cur) = state.history.current_mut() {
                    if let RecipeScreenState::Recipes { tab, .. } = cur {
                        let next = *tab as isize - 1;
                        cur.set_tab(next);
                    }
                }
                Flow::Cancel
            }
            HitTarget::CategoryNext => {
                if let Some(cur) = state.history.current_mut() {
                    if let RecipeScreenState::Recipes { tab, .. } = cur {
                        let next = *tab as isize + 1;
                        cur.set_tab(next);
                    }
                }
                Flow::Cancel
            }
            HitTarget::CategoryHeader => {
                if !right_click {
                    state.open_all_recipes();
                }
                Flow::Cancel
            }
            HitTarget::PagePrev => {
                if let Some(cur) = state.history.current_mut() {
                    cur.step_page(-1, layout.page_count);
                }
                Flow::Cancel
            }
            HitTarget::PageNext => {
                if let Some(cur) = state.history.current_mut() {
                    cur.step_page(1, layout.page_count);
                }
                Flow::Cancel
            }
            HitTarget::Workstation(ws_id) => {
                if right_click {
                    state.open_recipes(&ItemEntry::plain(ws_id), true);
                } else {
                    state.open_workstation(&ws_id);
                }
                Flow::Cancel
            }
            HitTarget::RecipeSlot { stacks, .. } => {
                if let Some(entry) = ui::cycling_stack(&stacks, cycle).cloned() {
                    if host.setting_bool(CHEAT) == Some(true) && shift {
                        state.pending.push(PendingAction::Give { entry, full: !right_click });
                    } else {
                        state.open_recipes(&entry, right_click);
                    }
                }
                Flow::Cancel
            }
            HitTarget::FillButton { recipe_id, .. } => {
                if !right_click && !recipe_id.is_empty() {
                    state.pending.push(PendingAction::TransferRecipe { id: recipe_id, max: shift });
                    // Close the recipe overlay so the player immediately sees the filled grid.
                    state.history.close();
                }
                Flow::Cancel
            }
            HitTarget::TreeButton { recipe_index } => {
                let recipe = state
                    .history
                    .current()
                    .and_then(|cur| cur.active_tab())
                    .and_then(|tab| tab.recipes.get(recipe_index))
                    .cloned();
                if let Some(rec) = recipe {
                    state.history.open(RecipeScreenState::bom(rec));
                }
                Flow::Cancel
            }
            HitTarget::BomBack => {
                state.history.back();
                Flow::Cancel
            }
            HitTarget::BomBatchDelta(delta) => {
                let step = if shift { delta * 8 } else { delta };
                if let Some(cur) = state.history.current_mut() {
                    cur.step_bom_batches(step);
                }
                Flow::Cancel
            }
            HitTarget::BomItem(entry) => {
                state.open_recipes(&entry, right_click);
                Flow::Cancel
            }
            HitTarget::DecorationTooltip(_) | HitTarget::PanelBody => Flow::Cancel,
            HitTarget::Outside => {
                // Clicking outside both the EMI window and the right panel dismisses the recipe screen.
                state.history.close();
                Flow::Cancel
            }
        }
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        if event.screen.id != "inventory" {
            return Flow::Continue;
        }
        let Ok(mut state) = self.0.try_lock() else {
            return Flow::Continue;
        };
        if !state.history.is_open() {
            return Flow::Continue;
        }
        let [mx, my] = event.screen.mouse;
        let Some(layout) = state.current_layout(host) else {
            return Flow::Continue;
        };
        if !rect_contains(layout.outer, mx, my) {
            return Flow::Continue;
        }
        let delta: isize = if event.scroll[1] > 0.0 {
            -1
        } else if event.scroll[1] < 0.0 {
            1
        } else {
            0
        };
        if delta != 0 {
            let shift = (event.modifiers & 1) != 0;
            let on_tabs = my < layout.panel[1];
            if let Some(cur) = state.history.current_mut() {
                if shift || on_tabs {
                    if let RecipeScreenState::Recipes { tab, .. } = cur {
                        let next = *tab as isize + delta;
                        cur.set_tab(next);
                    }
                } else {
                    cur.step_page(delta, layout.page_count);
                }
            }
        }
        Flow::Cancel
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        if event.screen.id != "inventory" {
            return Flow::Continue;
        }
        let Ok(mut state) = self.0.try_lock() else {
            return Flow::Continue;
        };
        if !state.history.is_open() {
            return Flow::Continue;
        }

        // Escape always closes the EMI Recipe Screen first (leaving the container screen open).
        if event.key == "key.keyboard.escape" {
            state.history.close();
            state.search_focused = false;
            return Flow::Cancel;
        }

        // While typing in the right-side search box, pass all other keys through.
        if state.search_focused {
            return Flow::Continue;
        }

        match event.key {
            "key.keyboard.backspace" => {
                state.history.back();
                Flow::Cancel
            }
            "key.keyboard.e" => {
                state.history.close();
                Flow::Cancel
            }
            "key.keyboard.left" => {
                if let Some(cur) = state.history.current_mut() {
                    if let RecipeScreenState::Recipes { tab, .. } = cur {
                        let next = *tab as isize - 1;
                        cur.set_tab(next);
                    }
                }
                Flow::Cancel
            }
            "key.keyboard.right" => {
                if let Some(cur) = state.history.current_mut() {
                    if let RecipeScreenState::Recipes { tab, .. } = cur {
                        let next = *tab as isize + 1;
                        cur.set_tab(next);
                    }
                }
                Flow::Cancel
            }
            "key.keyboard.r" | "key.keyboard.u" | "key.keyboard.a" => {
                // If hovering the right-side item panel, let Horizon's `native_panel_key` deliver
                // `PanelEvent::Key` for the item under the cursor.
                if let Some(rp) = state.last_right_panel_left {
                    if state.last_mouse[0] >= rp {
                        return Flow::Continue;
                    }
                }
                if let Some(layout) = state.current_layout(host) {
                    let [mx, my] = state.last_mouse;
                    let cycle = state.cycle_tick();
                    let hovered_entry = match hit_test(&layout, mx, my) {
                        HitTarget::RecipeSlot { stacks, .. } => ui::cycling_stack(&stacks, cycle).cloned(),
                        HitTarget::BomItem(entry) => Some(entry),
                        HitTarget::Workstation(id) => Some(ItemEntry::plain(id)),
                        _ => None,
                    };
                    if let Some(entry) = hovered_entry {
                        match event.key {
                            "key.keyboard.r" => state.open_recipes(&entry, false),
                            "key.keyboard.u" => state.open_recipes(&entry, true),
                            "key.keyboard.a" => {
                                state.toggle_favorite(entry.identity());
                                state.pending.push(PendingAction::SaveFavorites);
                                state.pending.push(PendingAction::RefreshItems);
                            }
                            _ => {}
                        }
                    }
                }
                Flow::Cancel
            }
            _ => Flow::Continue,
        }
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut ScreenClosingEvent<'_>) {
        if let Ok(mut state) = self.0.try_lock() {
            state.history.close();
            state.search_focused = false;
        }
    }
}
