//! EMI for Horizon: an item and recipe viewer ported from EMI (https://github.com/emilyploszaj/emi, MIT).
//!
//! Behaviour follows original EMI:
//! - Searchable item list in the right sidebar (`@mod`, `#tag`, `-negation`, `a | b`, `"quotes"`, `*favorites`)
//!   and a dedicated left-hand Favourites sidebar beside inventory, container, and creative screens.
//! - Left click (or `View Recipes`, default `R`) opens the centered near-top EMI Recipe Screen showing
//!   the actual recipes that produce the item (Crafting -> Smelting -> Blasting -> Smoking -> Campfire
//!   -> Stonecutting -> Smithing -> Brewing -> Modded), while keeping both sidebars visible and interactive.
//! - Right click (or `View Uses`, default `U`) opens Uses (sorted by smallest ingredient presence, plus
//!   workstation uses & tags).
//! - `+` Fill button on crafting AND workstation recipes (Furnace, Blast Furnace, Smoker, Stonecutter,
//!   Smithing Table, Brewing Stand; Shift for max; hovering `+` highlights missing slots in red).
//! - `T` Interactive Recipe Tree (Bill of Materials) with node-by-node tree graph, alternative recipe
//!   resolution picker, fold/raw toggles, ideal batch snapping, and leftover-aware totals.
//! - Full Back/Forward navigation history (rebindable Back key / Mouse 4 & 5) and Escape to close.
//! - Rebindable keys in Options > Controls (`View Recipes`, `View Uses`, `Toggle Favorite`, `History Back`).
//! - Component-aware favorites persisted between sessions; cheat mode gives stacks preserving components.

mod recipes;
mod ui;

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;

use emi_core::bom::{compute_bom_with_resolutions, BomReport, NodeResolution};
use emi_core::favorites::{
    compute_favorites_layout, hit_test_favorites, FavoritesHit, FavoritesLayout,
};
use emi_core::history::History;
use emi_core::layout::{
    compute_layout_with_station, hit_test, rect_contains, wrap_index, HitTarget,
    RecipeScreenState, ResolveTarget, ScreenLayout,
};
use emi_core::model::{format_give_command, format_mod_name, ItemEntry, RecipeEntry, StackKey};
use emi_core::recipes::RecipeIndex;
use emi_core::search::{SearchItem, SearchQuery};
use emi_core::transfer::StationMenu;
use mod_api::{
    ClientHost, ClientTickPostEvent, ConfigPath, Flow, Hooks, ItemKey, KeyConflictContext,
    KeyRegistration, PanelEvent, PanelStyle, RenderFramePostEvent, ScreenClosingEvent,
    ScreenExclusionAreasEvent, ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent,
    ScreenMouseScrolledPreEvent, ScreenRenderForegroundEvent, ScreenRenderPostEvent, Stack,
};

pub(crate) const ID: &str = "emi";
const FAVORITES: &str = "favorites.txt";

/// Setting keys (Options > Mods > EMI).
pub(crate) const CHEAT: &str = "cheat";
pub(crate) const MOD_NAME: &str = "mod_name";
pub(crate) const ORDER: &str = "order";

/// Rebindable key mapping ids (Options > Controls > EMI).
const KEY_RECIPES: &str = "view_recipes";
const KEY_USES: &str = "view_uses";
const KEY_FAVORITE: &str = "favorite";
const KEY_BACK: &str = "back";

const DEFAULT_KEY_RECIPES: &str = "key.keyboard.r";
const DEFAULT_KEY_USES: &str = "key.keyboard.u";
const DEFAULT_KEY_FAVORITE: &str = "key.keyboard.a";
const DEFAULT_KEY_BACK: &str = "key.keyboard.backspace";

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

fn is_supported_screen(id: &str) -> bool {
    id == "inventory" || id == "creative"
}

/// Match a physical key press + GLFW modifier bitmask against a player's configured EMI keybind.
fn matches_keybind(
    host: &dyn ClientHost,
    binding_id: &str,
    default_key: &str,
    key: &str,
    modifiers: u32,
) -> bool {
    let (bound_key, bound_mods) = match host.mod_key(ID, binding_id) {
        Some((k, m)) => (k, m.bits & 0x7),
        None => (default_key.to_owned(), 0),
    };
    bound_key == key && (modifiers & 0x7) == bound_mods
}

/// Deferred mutable host operations queued from read-only screen input hooks and executed on the
/// very next frame (`render_frame_post` / `client_tick_post`).
enum PendingAction {
    TransferRecipe { id: String, max: bool },
    TransferStation { station: StationMenu, recipe: RecipeEntry, max: bool },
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
    fav_page: usize,
    history: History<RecipeScreenState>,
    opened_at: Instant,
    last_mouse: [f32; 2],
    last_screen_size: [f32; 2],
    last_container_rect: [f32; 4],
    last_right_panel_left: Option<f32>,
    last_fav_panel: Option<[f32; 4]>,
    last_exclusions: Vec<[f32; 4]>,
    last_tooltip_item: Option<(ItemKey, Instant)>,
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
            fav_page: 0,
            history: History::default(),
            opened_at: Instant::now(),
            last_mouse: [0.0, 0.0],
            last_screen_size: [640.0, 360.0],
            last_container_rect: [232.0, 97.0, 176.0, 166.0],
            last_right_panel_left: None,
            last_fav_panel: None,
            last_exclusions: Vec::new(),
            last_tooltip_item: None,
            search_focused: false,
            pending: Vec::new(),
        }
    }
}

#[derive(Default)]
struct Emi(Mutex<State>);

/// Compute the left edge of Horizon's right-side item panel (`PanelStyle::Viewer` layout from
/// `native_panel.rs:443-460`), returning `None` on creative or narrow screens.
fn compute_right_panel_left(screen_id: &str, screen_w: f32, container_rect: [f32; 4]) -> Option<f32> {
    if screen_id == "creative" {
        return None;
    }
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

fn rects_almost_equal(a: [f32; 4], b: [f32; 4]) -> bool {
    (a[0] - b[0]).abs() < 0.5
        && (a[1] - b[1]).abs() < 0.5
        && (a[2] - b[2]).abs() < 0.5
        && (a[3] - b[3]).abs() < 0.5
}

impl State {
    fn reset_world(&mut self) {
        self.ids.clear();
        self.id_to_key.clear();
        self.index = RecipeIndex::default();
        self.all.clear();
        self.shown.clear();
        self.history.close();
        self.fav_page = 0;
        self.last_fav_panel = None;
        self.last_exclusions.clear();
        self.last_tooltip_item = None;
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

    fn open_resolve_picker(&mut self, candidates: &[ItemEntry], target: ResolveTarget) {
        let tabs = self.index.recipes_for_candidates(candidates);
        if let Some(screen) = RecipeScreenState::resolve(tabs, target) {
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

    fn open_station(host: &dyn ClientHost) -> Option<StationMenu> {
        let screen = host.current_screen()?;
        if screen.id != "inventory" {
            return None;
        }
        StationMenu::from_menu_id(screen.menu.as_deref())
    }

    fn current_bom(&self, host: &dyn ClientHost) -> Option<BomReport> {
        let RecipeScreenState::Bom { recipe, batches, resolutions } = self.history.current()? else {
            return None;
        };
        let inv = recipes::inventory_snapshot(host, &self.ids);
        compute_bom_with_resolutions(&self.index, recipe, *batches, &inv, resolutions)
    }

    fn current_layout(&self, host: &dyn ClientHost) -> Option<ScreenLayout> {
        let state = self.history.current()?;
        let bom = self.current_bom(host);
        let station = Self::open_station(host);
        Some(compute_layout_with_station(
            state,
            self.last_screen_size[0],
            self.last_screen_size[1],
            self.last_right_panel_left,
            bom.as_ref(),
            station,
        ))
    }

    fn current_favorites_layout(&self) -> Option<FavoritesLayout> {
        let filtered: Vec<[f32; 4]> = self
            .last_exclusions
            .iter()
            .copied()
            .filter(|r| !self.last_fav_panel.is_some_and(|own| rects_almost_equal(*r, own)))
            .collect();
        compute_favorites_layout(
            self.favorites.len(),
            self.fav_page,
            self.last_screen_size[0],
            self.last_screen_size[1],
            self.last_container_rect,
            &filtered,
        )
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
                PendingAction::TransferStation { station, recipe, max } => {
                    recipes::execute_station_transfer(host, &self.ids, &self.index, station, &recipe, max);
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

        // Rebindable GUI key mappings listed under Options > Controls > EMI.
        let keys = [
            KeyRegistration::new(KEY_RECIPES, DEFAULT_KEY_RECIPES)
                .label("emi.key.view_recipes")
                .category("emi.key.category")
                .context(KeyConflictContext::Gui),
            KeyRegistration::new(KEY_USES, DEFAULT_KEY_USES)
                .label("emi.key.view_uses")
                .category("emi.key.category")
                .context(KeyConflictContext::Gui),
            KeyRegistration::new(KEY_FAVORITE, DEFAULT_KEY_FAVORITE)
                .label("emi.key.favorite")
                .category("emi.key.category")
                .context(KeyConflictContext::Gui),
            KeyRegistration::new(KEY_BACK, DEFAULT_KEY_BACK)
                .label("emi.key.back")
                .category("emi.key.category")
                .context(KeyConflictContext::Gui),
        ];
        for mapping in keys {
            registrar.register_key_mapping(mapping);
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

    /// Report our left-hand favourites sidebar as a screen exclusion area so other mods clear it.
    fn screen_exclusion_areas(&self, _host: &dyn ClientHost, event: &mut ScreenExclusionAreasEvent<'_>) {
        if !is_supported_screen(event.screen.id) {
            return;
        }
        let Ok(state) = self.0.try_lock() else { return };
        if let Some(panel) = state.last_fav_panel {
            event.areas.push(panel);
        }
    }

    /// Suppress underlying container slot tooltips when the centered EMI Recipe Screen or left
    /// favourites sidebar covers the cursor; otherwise append the blue italic mod name and record
    /// the hovered item (used on Creative screens where `screen_hovered_item` returns `None`).
    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut mod_api::ItemTooltipEvent<'_>) {
        let Ok(mut state) = self.0.try_lock() else { return };
        if state.last_fav_panel.is_some_and(|r| rect_contains(r, state.last_mouse[0], state.last_mouse[1])) {
            event.lines.clear();
            return;
        }
        if state.history.is_open()
            && state
                .last_right_panel_left
                .is_none_or(|rp| state.last_mouse[0] < rp)
        {
            event.lines.clear();
            return;
        }
        state.last_tooltip_item = Some((event.stack.item(), Instant::now()));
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
                let mods = host.modifiers().bits;
                if matches_keybind(host, KEY_FAVORITE, DEFAULT_KEY_FAVORITE, &key, mods) {
                    state.toggle_favorite(entry.identity());
                    state.save_favorites(host);
                    state.show_items(host, false);
                } else if matches_keybind(host, KEY_RECIPES, DEFAULT_KEY_RECIPES, &key, mods) {
                    state.open_recipes(&entry, false);
                } else if matches_keybind(host, KEY_USES, DEFAULT_KEY_USES, &key, mods) {
                    state.open_recipes(&entry, true);
                }
            }
            _ => {}
        }
    }

    /// Draw the centered EMI Recipe Screen and dedicated left-hand Favourites Sidebar during
    /// `Foreground` so Horizon's right-side item panel tooltips still render cleanly on top.
    fn screen_render_foreground(&self, host: &dyn ClientHost, event: &mut ScreenRenderForegroundEvent<'_>) {
        if !is_supported_screen(event.screen.id) {
            return;
        }
        let Ok(mut state) = self.0.try_lock() else { return };
        let screen_size = event.draw.size();
        state.last_screen_size = screen_size;
        state.last_mouse = event.screen.mouse;
        state.last_container_rect = event.screen.rect;
        state.last_right_panel_left =
            compute_right_panel_left(event.screen.id, screen_size[0], event.screen.rect);
        state.last_exclusions = host.screen_exclusion();

        let fav_layout = state.current_favorites_layout();
        state.last_fav_panel = fav_layout.as_ref().map(|f| f.panel);
        if let Some(fl) = &fav_layout {
            state.fav_page = fl.page;
        }

        // Draw centered Recipe Screen / BoM first (including dim backdrop), then draw the left-hand
        // Favourites Sidebar bright and interactive on top (matching original EMI!).
        if state.history.is_open() {
            if let Some(screen_state) = state.history.current().cloned() {
                let bom_report = state.current_bom(host);
                let open_station = State::open_station(host);
                let layout = compute_layout_with_station(
                    &screen_state,
                    screen_size[0],
                    screen_size[1],
                    state.last_right_panel_left,
                    bom_report.as_ref(),
                    open_station,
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
        }

        if let Some(fl) = &fav_layout {
            ui::draw_favorites_sidebar(
                host,
                event.draw,
                fl,
                &state.favorites,
                &state.id_to_key,
                event.screen.mouse,
            );
        }
    }

    /// Draw hover tooltips for the left-hand Favourites Sidebar and centered EMI Recipe Screen during `Post`.
    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if !is_supported_screen(event.screen.id) {
            return;
        }
        let Ok(state) = self.0.try_lock() else { return };

        if let Some(fl) = state.current_favorites_layout() {
            if ui::draw_favorites_tooltip(
                host,
                event.draw,
                &fl,
                &state.favorites,
                &state.id_to_key,
                event.screen.mouse,
            ) {
                return;
            }
        }

        if !state.history.is_open() {
            return;
        }
        let Some(screen_state) = state.history.current() else { return };
        let bom_report = state.current_bom(host);
        let open_station = State::open_station(host);
        let layout = compute_layout_with_station(
            screen_state,
            state.last_screen_size[0],
            state.last_screen_size[1],
            state.last_right_panel_left,
            bom_report.as_ref(),
            open_station,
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
        if !is_supported_screen(event.screen.id) {
            return Flow::Continue;
        }
        let Ok(mut state) = self.0.try_lock() else {
            return Flow::Continue;
        };
        let [mx, my] = event.screen.mouse;
        state.last_mouse = [mx, my];
        let right_click = event.button == 1;
        let shift = (event.modifiers & 1) != 0;

        // 1. Dedicated Left-Hand Favourites Sidebar clicks (interactive whether or not Recipe Screen is open).
        if let Some(fl) = state.current_favorites_layout() {
            match hit_test_favorites(&fl, mx, my) {
                FavoritesHit::PrevPage => {
                    state.fav_page = wrap_index(fl.page as isize - 1, fl.page_count);
                    state.search_focused = false;
                    return Flow::Cancel;
                }
                FavoritesHit::NextPage => {
                    state.fav_page = wrap_index(fl.page as isize + 1, fl.page_count);
                    state.search_focused = false;
                    return Flow::Cancel;
                }
                FavoritesHit::Slot(idx) => {
                    state.search_focused = false;
                    if let Some(key) = state.favorites.get(idx).cloned() {
                        let entry = ItemEntry::with_components(key.id, 1, key.components);
                        if host.setting_bool(CHEAT) == Some(true) {
                            state.pending.push(PendingAction::Give { entry, full: !right_click });
                        } else {
                            state.open_recipes(&entry, right_click);
                        }
                    }
                    return Flow::Cancel;
                }
                FavoritesHit::Body => {
                    state.search_focused = false;
                    return Flow::Cancel;
                }
                FavoritesHit::Outside => {}
            }
        }

        // 2. Track search box focus on the right-side item panel; right-clicking the search box
        // clears it immediately (matching EMI's `EmiSearchWidget`).
        if let Some(rp) = state.last_right_panel_left {
            if mx >= rp {
                let on_search = my >= state.last_screen_size[1] - 26.0;
                if on_search && right_click {
                    state.search_focused = true;
                    state.pending.push(PendingAction::ClearSearch);
                    return Flow::Cancel;
                }
                state.search_focused = on_search;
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
                if !right_click && !layout.resolving {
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
            HitTarget::FillButton { recipe_index, recipe_id } => {
                if !right_click {
                    let chosen_recipe = state
                        .history
                        .current()
                        .and_then(|cur| cur.active_tab())
                        .and_then(|tab| tab.recipes.get(recipe_index))
                        .cloned();
                    let open_station = State::open_station(host);
                    if let (Some(station), Some(rec)) = (open_station, chosen_recipe) {
                        if !station.is_crafting_grid() && station.supports_category(&rec.category) {
                            state.pending.push(PendingAction::TransferStation {
                                station,
                                recipe: rec,
                                max: shift,
                            });
                            state.history.close();
                            return Flow::Cancel;
                        }
                    }
                    if !recipe_id.is_empty() {
                        state.pending.push(PendingAction::TransferRecipe { id: recipe_id, max: shift });
                        state.history.close();
                    }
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
            HitTarget::ResolveButton { recipe_index } => {
                let (resolve_target, chosen) = match state.history.current() {
                    Some(RecipeScreenState::Recipes { tabs, tab, resolve_target, .. }) => (
                        resolve_target.clone(),
                        tabs.get(*tab).and_then(|t| t.recipes.get(recipe_index)).cloned(),
                    ),
                    _ => (None, None),
                };
                if let (Some(rt), Some(chosen_recipe)) = (resolve_target, chosen) {
                    if state.history.back() {
                        if let Some(RecipeScreenState::Bom { recipe, resolutions, .. }) =
                            state.history.current_mut()
                        {
                            if rt.is_root {
                                *recipe = chosen_recipe;
                            } else if let Some(out) = chosen_recipe.primary_output() {
                                resolutions.set_recipe(rt.slot_key, out.identity(), chosen_recipe.id);
                            }
                        }
                    }
                }
                Flow::Cancel
            }
            HitTarget::ResolveRawButton => {
                let resolve_target = match state.history.current() {
                    Some(RecipeScreenState::Recipes { resolve_target, .. }) => resolve_target.clone(),
                    _ => None,
                };
                if let Some(rt) = resolve_target {
                    if !rt.is_root && state.history.back() {
                        if let Some(RecipeScreenState::Bom { resolutions, .. }) =
                            state.history.current_mut()
                        {
                            resolutions.recipes.insert(rt.key, NodeResolution::Raw);
                        }
                    }
                }
                Flow::Cancel
            }
            HitTarget::BomBack => {
                state.history.back();
                Flow::Cancel
            }
            HitTarget::BomResetResolutions => {
                if let Some(RecipeScreenState::Bom { resolutions, .. }) = state.history.current_mut() {
                    *resolutions = Default::default();
                }
                Flow::Cancel
            }
            HitTarget::BomBatchDelta(delta) => {
                let step = if shift { delta * 8 } else { delta };
                if let Some(cur) = state.history.current_mut() {
                    cur.step_bom_batches(step);
                }
                Flow::Cancel
            }
            HitTarget::BomIdealBatch => {
                if let Some(bom) = &layout.bom {
                    let ideal = bom.ideal_batch;
                    if let Some(cur) = state.history.current_mut() {
                        cur.set_bom_batches(ideal);
                    }
                }
                Flow::Cancel
            }
            HitTarget::BomTreeNode(idx) => {
                let node = layout.bom.as_ref().and_then(|b| b.tree_nodes.get(idx)).cloned();
                if let Some(node) = node {
                    if right_click {
                        if !node.is_root {
                            if let Some(RecipeScreenState::Bom { resolutions, .. }) =
                                state.history.current_mut()
                            {
                                if shift {
                                    resolutions.toggle_raw(node.key);
                                } else if node.recipe_id.is_some() || node.collapsed {
                                    resolutions.toggle_collapsed(node.key);
                                }
                            }
                        }
                    } else if node.alternative_count > 0 {
                        let candidates = if node.slot_alternatives.is_empty() {
                            vec![ItemEntry::with_components(node.key.id.clone(), 1, node.key.components.clone())]
                        } else {
                            node.slot_alternatives.clone()
                        };
                        state.open_resolve_picker(
                            &candidates,
                            ResolveTarget {
                                key: node.key,
                                slot_key: node.slot_key,
                                is_root: node.is_root,
                            },
                        );
                    }
                }
                Flow::Cancel
            }
            HitTarget::BomItem(entry) => {
                state.open_recipes(&entry, right_click);
                Flow::Cancel
            }
            HitTarget::DecorationTooltip(_) | HitTarget::PanelBody => Flow::Cancel,
            HitTarget::Outside => {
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
        if !is_supported_screen(event.screen.id) {
            return Flow::Continue;
        }
        let Ok(mut state) = self.0.try_lock() else {
            return Flow::Continue;
        };
        let [mx, my] = event.screen.mouse;
        let delta: isize = if event.scroll[1] > 0.0 {
            -1
        } else if event.scroll[1] < 0.0 {
            1
        } else {
            0
        };

        // Scroll wheel over left-hand Favourites Sidebar pages favourites.
        if let Some(fl) = state.current_favorites_layout() {
            if rect_contains(fl.panel, mx, my) {
                if delta != 0 && fl.page_count > 1 {
                    state.fav_page = wrap_index(fl.page as isize + delta, fl.page_count);
                }
                return Flow::Cancel;
            }
        }

        if !state.history.is_open() {
            return Flow::Continue;
        }
        let Some(layout) = state.current_layout(host) else {
            return Flow::Continue;
        };
        if !rect_contains(layout.outer, mx, my) {
            return Flow::Continue;
        }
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
        if !is_supported_screen(event.screen.id) {
            return Flow::Continue;
        }
        let Ok(mut state) = self.0.try_lock() else {
            return Flow::Continue;
        };
        let mods = event.modifiers;
        let [mx, my] = state.last_mouse;

        // Escape always closes the EMI Recipe Screen first (leaving the container screen open).
        if state.history.is_open() && event.key == "key.keyboard.escape" {
            state.history.close();
            state.search_focused = false;
            return Flow::Cancel;
        }

        // While typing in the right-side search box, pass all other keys through.
        if state.search_focused {
            return Flow::Continue;
        }

        let is_recipes = matches_keybind(host, KEY_RECIPES, DEFAULT_KEY_RECIPES, event.key, mods);
        let is_uses = matches_keybind(host, KEY_USES, DEFAULT_KEY_USES, event.key, mods);
        let is_fav = matches_keybind(host, KEY_FAVORITE, DEFAULT_KEY_FAVORITE, event.key, mods);
        let is_back = matches_keybind(host, KEY_BACK, DEFAULT_KEY_BACK, event.key, mods);

        // 1. Key press while hovering our Left-Hand Favourites Sidebar works in both Inventory & Creative.
        if (is_recipes || is_uses || is_fav)
            && let Some(fl) = state.current_favorites_layout()
            && let FavoritesHit::Slot(idx) = hit_test_favorites(&fl, mx, my)
            && let Some(key) = state.favorites.get(idx).cloned()
        {
            let entry = ItemEntry::with_components(key.id.clone(), 1, key.components.clone());
            if is_fav {
                state.toggle_favorite(key);
                state.pending.push(PendingAction::SaveFavorites);
                state.pending.push(PendingAction::RefreshItems);
            } else {
                state.open_recipes(&entry, is_uses);
            }
            return Flow::Cancel;
        }

        // 2. When Recipe Screen is NOT open: support Creative Inventory slot lookups via
        // `host.screen_hovered_item()` falling back to the last rendered tooltip item (since
        // Horizon's native_panel hides on Screen::Creative and creative tab slots don't report a
        // MenuRef hovered slot).
        if !state.history.is_open() {
            if event.screen.id == "creative" && (is_recipes || is_uses || is_fav) {
                let hovered = host.screen_hovered_item().or_else(|| {
                    state
                        .last_tooltip_item
                        .filter(|(_, ts)| ts.elapsed().as_millis() <= 250)
                        .map(|(k, _)| k)
                });
                if let Some(item_key) = hovered {
                    if let Some(id) = state.ids.get(&item_key).cloned() {
                        let entry = ItemEntry::plain(id);
                        if is_fav {
                            state.toggle_favorite(entry.identity());
                            state.pending.push(PendingAction::SaveFavorites);
                            state.pending.push(PendingAction::RefreshItems);
                        } else {
                            state.open_recipes(&entry, is_uses);
                        }
                        return Flow::Cancel;
                    }
                }
            }
            return Flow::Continue;
        }

        // 3. Recipe Screen / BoM keyboard navigation.
        if is_back {
            state.history.back();
            return Flow::Cancel;
        }
        if event.key == "key.keyboard.e" {
            state.history.close();
            return Flow::Cancel;
        }
        if event.key == "key.keyboard.left" {
            if let Some(cur) = state.history.current_mut() {
                if let RecipeScreenState::Recipes { tab, .. } = cur {
                    let next = *tab as isize - 1;
                    cur.set_tab(next);
                }
            }
            return Flow::Cancel;
        }
        if event.key == "key.keyboard.right" {
            if let Some(cur) = state.history.current_mut() {
                if let RecipeScreenState::Recipes { tab, .. } = cur {
                    let next = *tab as isize + 1;
                    cur.set_tab(next);
                }
            }
            return Flow::Cancel;
        }

        if is_recipes || is_uses || is_fav {
            // If hovering the right-side item panel, let Horizon's `native_panel_key` deliver
            // `PanelEvent::Key` for the item under the cursor.
            if let Some(rp) = state.last_right_panel_left {
                if mx >= rp {
                    return Flow::Continue;
                }
            }
            if let Some(layout) = state.current_layout(host) {
                let cycle = state.cycle_tick();
                let hovered_entry = match hit_test(&layout, mx, my) {
                    HitTarget::RecipeSlot { stacks, .. } => ui::cycling_stack(&stacks, cycle).cloned(),
                    HitTarget::BomTreeNode(idx) => layout
                        .bom
                        .as_ref()
                        .and_then(|b| b.tree_nodes.get(idx))
                        .map(|n| n.item.clone()),
                    HitTarget::BomItem(entry) => Some(entry),
                    HitTarget::Workstation(id) => Some(ItemEntry::plain(id)),
                    _ => None,
                };
                if let Some(entry) = hovered_entry {
                    if is_fav {
                        state.toggle_favorite(entry.identity());
                        state.pending.push(PendingAction::SaveFavorites);
                        state.pending.push(PendingAction::RefreshItems);
                    } else {
                        state.open_recipes(&entry, is_uses);
                    }
                }
            }
            return Flow::Cancel;
        }

        Flow::Continue
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut ScreenClosingEvent<'_>) {
        if let Ok(mut state) = self.0.try_lock() {
            state.history.close();
            state.search_focused = false;
            state.last_fav_panel = None;
            state.last_tooltip_item = None;
        }
    }
}
