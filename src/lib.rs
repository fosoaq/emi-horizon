//! EMI for Horizon: an item and recipe viewer ported from EMI (https://github.com/emilyploszaj/emi, MIT).
//!
//! Built entirely on Horizon's public `mod_api` (no mixins, native & wasm compatible):
//! - Unified four-side EMI SidebarManager (`Left`, `Right`, `Top`, `Bottom`) across Survival,
//!   Container, Workstation, and Creative screens with 7 page types (`Index`, `Craftables`,
//!   `Favorites`, `LookupHistory`, `CraftHistory`, `Empty`, `Chess`), subpanels, 3 themes,
//!   exclusion-area avoidance, bottom-center/sidebar search bar, inventory search highlight,
//!   and bottom-left `Config` (`⚙`) & `Recipe Tree` (`T`) buttons.
//! - Full in-game EMI Config Screen (`config/emi-client.toml` live reload, search, tabs, presets,
//!   keybind capture, per-option reset) plus synced quick toggles in `Options > Mods > EMI`.
//! - Creative catalog item ordering via `built_creative_tabs()` / `creative_search_items()`,
//!   component-preserving `screen_hovered_stack()` and `give_stack()`.
//! - Complete VanillaPlugin recipe categories: Crafting (+ specials), Smelting, Blasting, Smoking,
//!   Campfire, Stonecutting, Smithing, Anvil Repairing & Enchanting, Grinding & Disenchanting,
//!   Brewing, World Interaction, Composting, Fuel, Block/Mob/Chest Loot, Info, Modded, and Tags.
//! - Recipe Screen with default recipe toggles (`defaults.txt`), cost-per-batch tooltips,
//!   configurable fluid units, workstation placement, `+` station transfer, and Back/Forward history.
//! - Interactive Recipe Tree (BoM) with pan/zoom, alternative resolution picker, Shift-click
//!   auto-resolve, fold/raw toggles, ideal batch snapping, and Craft-from-Tree mode (`BoM.craftingMode`).

mod config_ui;
mod net;
mod recipes;
mod reload;
mod ui;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use emi_core::bom::{
    BomReport, DefaultRecipes, NodeResolution, SyntheticFavorite, auto_resolve_node, compute_bom_with_defaults,
    compute_synthetic_favorites,
};
use emi_core::chess::{ChessBoard, Side as ChessSide};
use emi_core::config::{
    CheatMode, EffectLocation, EmiConfig, ItemOrder, KeyBind, RecipeBookAction, SidebarSide, SidebarType,
};
use emi_core::config_screen::{
    ConfigField, ConfigHit, ConfigMutation, ConfigScreenState, apply_enum_choice, build_enum_picker,
    compute_config_screen_layout, get_int_value, hit_test_config_screen, jump_scroll_offset, mutate_config_field,
};
use emi_core::data::EmiPackData;
use emi_core::history::History;
use emi_core::layout::{
    HitTarget, RecipeScreenOpts, RecipeScreenState, ResolveTarget, ScreenLayout, compute_layout_full, hit_test,
    rect_contains, wrap_index,
};
use emi_core::loot::{ParsedLootTable, parse_loot_table_json};
use emi_core::model::{ItemEntry, RecipeEntry, StackKey, format_give_command, format_mod_name};
use emi_core::net::{ChessAction, ChessPacket, EmiCommandKind};
use emi_core::recipes::RecipeIndex;
use emi_core::screenshot::{crop_and_scale_rgba, recipe_screenshot_filename};
use emi_core::search::{SearchHistory, SearchItem, SearchOptions, SearchQuery};
use emi_core::sidebar::{
    SidebarCounts, SidebarHit, SidebarManagerLayout, SidebarManagerState, compute_sidebar_manager_layout,
    hit_test_sidebar_manager, recipe_book_button_rect,
};
use emi_core::transfer::{StationMenu, recipe_fits_station};
use mod_api::{
    AddClientReloadListenersEvent, ClientHost, ClientTickPostEvent, CommandEvent, Config, ConfigKind,
    ConfigLoadingEvent, ConfigPath, ConfigReloadingEvent, DataLoadContext, Flow, Hooks, HostSide, ItemKey, ItemStack,
    KeyConflictContext, KeyRegistration, LootTableLoadEvent, PlayerLoggedInEvent, RegisterClientCommandsEvent,
    RegisterConfigsEvent, RenderFramePostEvent, ScreenCharTypedPreEvent, ScreenClosingEvent, ScreenExclusionAreasEvent,
    ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent,
    ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent, ScreenRenderForegroundEvent,
    ScreenRenderInventoryMobEffectsEvent, ScreenRenderPostEvent, ScreenRenderPreEvent, ScreenshotEvent,
    ScreenshotImage, ServerHost, SoundPlay,
};

pub(crate) const ID: &str = "emi";
const CONFIG_FILE: &str = "emi-client.toml";
const FAVORITES_FILE: &str = "favorites.txt";
const DEFAULTS_FILE: &str = "defaults.txt";
const HIDDEN_FILE: &str = "hidden.txt";
const LOOKUP_HISTORY_FILE: &str = "lookup_history.txt";

/// Setting keys synced with `Options > Mods > EMI`.
pub(crate) const CHEAT: &str = "cheat";
pub(crate) const MOD_NAME: &str = "mod_name";
pub(crate) const ORDER: &str = "order";

/// Primary rebindable key mapping ids (`Options > Controls > EMI`).
const KEY_RECIPES: &str = "view_recipes";
const KEY_USES: &str = "view_uses";
const KEY_FAVORITE: &str = "favorite";
const KEY_BACK: &str = "back";
const KEY_TOGGLE: &str = "toggle_visibility";

pub(crate) fn tr(host: &dyn ClientHost, key: &str, english: &str) -> String {
    host.translate(&format!("{ID}.{key}")).unwrap_or_else(|| english.to_owned())
}

pub(crate) fn name_of(host: &dyn ClientHost, id: &str) -> String {
    let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id));
    let path = path.replace('/', ".");
    ["item", "block"].iter().find_map(|kind| host.translate(&format!("{kind}.{namespace}.{path}"))).unwrap_or_default()
}

fn is_supported_screen(id: &str) -> bool {
    id == "inventory" || id == "creative"
}

fn rects_almost_equal(a: [f32; 4], b: [f32; 4]) -> bool {
    (a[0] - b[0]).abs() < 0.5 && (a[1] - b[1]).abs() < 0.5 && (a[2] - b[2]).abs() < 0.5 && (a[3] - b[3]).abs() < 0.5
}

/// Copy an item/recipe/fluid ID to the system clipboard (native builds) and play click feedback.
fn copy_id_to_clipboard(host: &dyn ClientHost, text: &str) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = host.set_clipboard_text(text);
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = text;
    }
    play_click_sound(host);
}

fn play_click_sound(host: &dyn ClientHost) {
    let _ = host.play_local_sound(&SoundPlay::ui("minecraft:ui.button.click"), 0);
}

fn is_bind_field(field: ConfigField) -> bool {
    matches!(
        field,
        ConfigField::BindToggleVisibility
            | ConfigField::BindFocusSearch
            | ConfigField::BindClearSearch
            | ConfigField::BindDisplayAllRecipes
            | ConfigField::BindViewRecipes
            | ConfigField::BindViewUses
            | ConfigField::BindFavorite
            | ConfigField::BindDefaultStack
            | ConfigField::BindViewStackTree
            | ConfigField::BindViewTree
            | ConfigField::BindBack
            | ConfigField::BindForward
            | ConfigField::BindCraftOne
            | ConfigField::BindCraftAll
            | ConfigField::BindCraftOneToInventory
            | ConfigField::BindCraftAllToInventory
            | ConfigField::BindCraftOneToCursor
            | ConfigField::BindShowCraft
            | ConfigField::BindCheatOneToInventory
            | ConfigField::BindCheatStackToInventory
            | ConfigField::BindCheatOneToCursor
            | ConfigField::BindCheatStackToCursor
            | ConfigField::BindDeleteCursorStack
            | ConfigField::BindCopyId
            | ConfigField::BindHideStack
            | ConfigField::BindHideStackById
    )
}

enum PendingAction {
    TransferRecipe { id: String, max: bool },
    TransferStation { station: StationMenu, recipe: RecipeEntry, max: bool, take_output: bool },
    Give { entry: ItemEntry, full: bool },
    TakeScreenshot,
    SendChess(ChessPacket),
    SaveConfig,
    SaveFavorites,
    SaveDefaults,
    SaveHidden,
    SaveLookupHistory,
    ReloadIndex,
    SyncLegacySettings,
}

#[derive(Clone, Debug)]
struct PendingRecipeScreenshot {
    rect: [f32; 4],
    recipe_id: String,
    screen_size: [f32; 2],
}

#[derive(Default)]
struct LootStore {
    tables: std::collections::BTreeMap<String, ParsedLootTable>,
    generation: u64,
}

struct State {
    config: EmiConfig,
    config_screen: Option<ConfigScreenState>,
    ids: HashMap<ItemKey, String>,
    id_to_key: HashMap<String, ItemKey>,
    stack_cache: HashMap<StackKey, ItemStack>,
    index: RecipeIndex,
    loaded_loot_gen: u64,
    loaded_pack_gen: u64,
    all: Vec<(ItemEntry, SearchItem)>,
    shown: Vec<ItemEntry>,
    matched_keys: HashSet<StackKey>,
    craftables: Vec<(ItemEntry, String)>,
    favorites: Vec<StackKey>,
    defaults: DefaultRecipes,
    hidden: HashSet<StackKey>,
    lookup_history: Vec<StackKey>,
    craft_history: Vec<StackKey>,
    synthetic_favorites: Vec<SyntheticFavorite>,
    crafting_mode_needs: HashSet<StackKey>,
    sidebar_state: SidebarManagerState,
    chess: ChessBoard,
    chess_opponent: Option<(String, ChessSide)>,
    server_has_emi: bool,
    server_cheat_allowed: bool,
    pending_screenshot: Option<PendingRecipeScreenshot>,
    screenshot_counter: u32,

    query: String,
    search_focused: bool,
    search_highlight: bool,
    search_history: SearchHistory,
    last_search_click_tick: u64,

    history: History<RecipeScreenState>,
    active_tree: Option<RecipeScreenState>,
    bom_crafting_mode: bool,
    bom_pan: [f32; 2],
    bom_zoom: i32,
    bom_dragging: bool,
    drag_fav_from: Option<usize>,
    locked_craftable: Option<(SidebarType, usize, ItemEntry, String)>,
    disabled_toast_start: Option<u64>,

    tick_counter: u64,
    last_craftables_tick: u64,
    last_mouse: [f32; 2],
    last_screen_size: [f32; 2],
    last_container_rect: [f32; 4],
    last_screen_id: String,
    last_own_exclusions: Vec<[f32; 4]>,
    last_exclusions: Vec<[f32; 4]>,
    last_left_panel_right: Option<f32>,
    last_right_panel_left: Option<f32>,
    pending: Vec<PendingAction>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            config: EmiConfig::default(),
            config_screen: None,
            ids: HashMap::new(),
            id_to_key: HashMap::new(),
            stack_cache: HashMap::new(),
            index: RecipeIndex::default(),
            loaded_loot_gen: 0,
            loaded_pack_gen: 0,
            all: Vec::new(),
            shown: Vec::new(),
            matched_keys: HashSet::new(),
            craftables: Vec::new(),
            favorites: Vec::new(),
            defaults: DefaultRecipes::default(),
            hidden: HashSet::new(),
            lookup_history: Vec::new(),
            craft_history: Vec::new(),
            synthetic_favorites: Vec::new(),
            crafting_mode_needs: HashSet::new(),
            sidebar_state: SidebarManagerState::default(),
            chess: ChessBoard::default(),
            chess_opponent: None,
            server_has_emi: false,
            server_cheat_allowed: false,
            pending_screenshot: None,
            screenshot_counter: 0,
            query: String::new(),
            search_focused: false,
            search_highlight: false,
            search_history: SearchHistory::default(),
            last_search_click_tick: 0,
            history: History::default(),
            active_tree: None,
            bom_crafting_mode: false,
            bom_pan: [0.0, 0.0],
            bom_zoom: 0,
            bom_dragging: false,
            drag_fav_from: None,
            locked_craftable: None,
            disabled_toast_start: None,
            tick_counter: 0,
            last_craftables_tick: 0,
            last_mouse: [0.0, 0.0],
            last_screen_size: [640.0, 360.0],
            last_container_rect: [232.0, 97.0, 176.0, 166.0],
            last_screen_id: String::new(),
            last_own_exclusions: Vec::new(),
            last_exclusions: Vec::new(),
            last_left_panel_right: None,
            last_right_panel_left: None,
            pending: Vec::new(),
        }
    }
}

#[derive(Default)]
struct Emi {
    state: Mutex<State>,
    loot: Mutex<LootStore>,
    pack_data: Arc<Mutex<reload::PackDataStore>>,
    net_inbox: Arc<Mutex<net::ClientNetInbox>>,
}

/// Gives the player `count` of `entry`: directly via `host.give_stack` in creative mode (preserving
/// all components without chat commands), else via `/give`.
fn give_entry(
    host: &mut dyn ClientHost,
    id_to_key: &HashMap<String, ItemKey>,
    cache: &HashMap<StackKey, ItemStack>,
    entry: &ItemEntry,
    full: bool,
) {
    let Some(&key) = id_to_key.get(&entry.id) else { return };
    let count = if full { host.max_stack_size(key).unwrap_or(64).max(1) } else { 1 };
    let creative = host.local_player().and_then(|player| player.is_creative(host)).unwrap_or(false);
    if creative {
        let desired = ItemEntry::with_components(&entry.id, count, &entry.components);
        if let Some(stack) = recipes::resolve_item_stack(host, id_to_key, cache, &desired) {
            if host.give_stack(&stack).is_ok() {
                return;
            }
        }
        if entry.components.is_empty() && host.give(key, count).is_ok() {
            return;
        }
    }
    let _ = host.send_chat(&format_give_command(entry, count));
}

fn is_modifier_key(key: &str) -> bool {
    matches!(
        key,
        "key.keyboard.left.shift"
            | "key.keyboard.right.shift"
            | "key.keyboard.left.control"
            | "key.keyboard.right.control"
            | "key.keyboard.left.alt"
            | "key.keyboard.right.alt"
            | "key.keyboard.left.super"
            | "key.keyboard.right.super"
    )
}

impl State {
    fn reset_world(&mut self) {
        self.ids.clear();
        self.id_to_key.clear();
        self.stack_cache.clear();
        self.index = RecipeIndex::default();
        self.loaded_loot_gen = 0;
        self.loaded_pack_gen = 0;
        self.server_has_emi = false;
        self.server_cheat_allowed = false;
        self.chess_opponent = None;
        self.pending_screenshot = None;
        self.all.clear();
        self.shown.clear();
        self.matched_keys.clear();
        self.craftables.clear();
        self.synthetic_favorites.clear();
        self.crafting_mode_needs.clear();
        self.history.close();
        self.config_screen = None;
        self.search_focused = false;
        self.bom_dragging = false;
        self.drag_fav_from = None;
        self.locked_craftable = None;
        self.disabled_toast_start = None;
        self.last_own_exclusions.clear();
        self.last_exclusions.clear();
        self.pending.clear();
    }

    fn load(
        &mut self,
        host: &mut dyn ClientHost,
        loot_tables: &[ParsedLootTable],
        loot_gen: u64,
        pack_data: &EmiPackData,
        pack_gen: u64,
    ) {
        let ids = host.registry_entries("minecraft:item").unwrap_or_default();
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

        self.index = recipes::build_index(host, &self.ids, &self.id_to_key, loot_tables);
        self.index.apply_pack_data(pack_data);
        pack_data.apply_to_defaults(&mut self.defaults, &self.index.recipes);
        self.loaded_loot_gen = loot_gen;
        self.loaded_pack_gen = pack_gen;

        let (mut items, cache) = recipes::build_item_index(
            host,
            &self.ids,
            &self.id_to_key,
            &self.index,
            self.config.index_source,
            self.config.item_order,
        );
        pack_data.apply_to_items(&mut items, &self.index.tags, &|k| host.translate(k).unwrap_or_else(|| k.to_owned()));
        self.all = items;
        self.stack_cache = cache;
        self.refilter();
    }

    fn search_options(&self) -> SearchOptions {
        SearchOptions {
            search_tooltip_by_default: self.config.search_tooltip_by_default,
            search_mod_name_by_default: self.config.search_mod_name_by_default,
            search_tags_by_default: self.config.search_tags_by_default,
        }
    }

    fn refilter(&mut self) {
        let parsed = SearchQuery::parse(&self.query);
        let opts = self.search_options();
        let mut shown = Vec::new();
        let mut matched = HashSet::new();
        for (entry, item) in &self.all {
            if !self.config.edit_mode && self.hidden.contains(&item.key) {
                continue;
            }
            let is_fav = self.favorites.contains(&item.key);
            if parsed.matches_with_options(item, is_fav, opts) {
                matched.insert(item.key.clone());
                shown.push(entry.clone());
            }
        }
        self.shown = shown;
        self.matched_keys = matched;

        // Auto-switch search sidebar focus when typing vs clearing query (`searchSidebarFocus`).
        let side = self.config.search_sidebar;
        if side != SidebarSide::None {
            let target = if self.query.trim().is_empty() {
                self.config.empty_search_sidebar_focus
            } else {
                self.config.search_sidebar_focus
            };
            let sb_cfg = self.config.sidebar(side).clone();
            self.sidebar_state.side_mut(side).focus_type(&sb_cfg, target);
        }
    }

    fn refresh_live_inventory_views(&mut self, host: &dyn ClientHost) {
        let inv = recipes::inventory_snapshot(host, &self.ids);
        let station = Self::open_station(host);
        self.craftables = self.index.craftable_recipes(&inv, station);
        self.synthetic_favorites.clear();
        self.crafting_mode_needs.clear();

        if self.bom_crafting_mode {
            if let Some(RecipeScreenState::Bom { recipe, batches, resolutions }) = &self.active_tree {
                if let Some(report) =
                    compute_bom_with_defaults(&self.index, recipe, *batches, &inv, resolutions, &self.defaults)
                {
                    let syn = compute_synthetic_favorites(&self.index, &report, &inv);
                    for s in &syn {
                        self.crafting_mode_needs.insert(s.item.identity());
                    }
                    self.synthetic_favorites = syn;
                }
            }
        }
    }

    fn load_persistent_data(&mut self, host: &dyn ClientHost) {
        if let Ok(path) = ConfigPath::new(FAVORITES_FILE) {
            if let Ok(bytes) = host.data_files().read(&path) {
                self.favorites = String::from_utf8_lossy(&bytes)
                    .lines()
                    .filter_map(StackKey::from_line)
                    .filter(|k| self.id_to_key.contains_key(&k.id))
                    .collect();
            }
        }
        if let Ok(path) = ConfigPath::new(DEFAULTS_FILE) {
            if let Ok(bytes) = host.data_files().read(&path) {
                self.defaults = DefaultRecipes::from_lines(&String::from_utf8_lossy(&bytes));
            }
        }
        if let Ok(path) = ConfigPath::new(HIDDEN_FILE) {
            if let Ok(bytes) = host.data_files().read(&path) {
                self.hidden = String::from_utf8_lossy(&bytes).lines().filter_map(StackKey::from_line).collect();
            }
        }
        if let Ok(path) = ConfigPath::new(LOOKUP_HISTORY_FILE) {
            if let Ok(bytes) = host.data_files().read(&path) {
                self.lookup_history = String::from_utf8_lossy(&bytes)
                    .lines()
                    .filter_map(StackKey::from_line)
                    .filter(|k| self.id_to_key.contains_key(&k.id))
                    .take(1024)
                    .collect();
            }
        }
        if let Ok(path) = ConfigPath::new(CONFIG_FILE) {
            if let Ok(bytes) = host.config_files().read(&path) {
                let text = String::from_utf8_lossy(&bytes);
                if !text.trim().is_empty() {
                    self.config = EmiConfig::from_text(&text);
                }
            }
        }
    }

    fn save_config(&self, host: &dyn ClientHost) {
        if let Ok(path) = ConfigPath::new(CONFIG_FILE) {
            let _ = host.config_files().write(&path, self.config.to_text().as_bytes());
        }
    }

    fn save_favorites(&self, host: &dyn ClientHost) {
        if let Ok(path) = ConfigPath::new(FAVORITES_FILE) {
            let lines: Vec<String> = self.favorites.iter().map(StackKey::to_line).collect();
            let _ = host.data_files().write(&path, lines.join("\n").as_bytes());
        }
    }

    fn save_defaults(&self, host: &dyn ClientHost) {
        if let Ok(path) = ConfigPath::new(DEFAULTS_FILE) {
            let _ = host.data_files().write(&path, self.defaults.to_lines().as_bytes());
        }
    }

    fn save_hidden(&self, host: &dyn ClientHost) {
        if let Ok(path) = ConfigPath::new(HIDDEN_FILE) {
            let mut lines: Vec<String> = self.hidden.iter().map(StackKey::to_line).collect();
            lines.sort();
            let _ = host.data_files().write(&path, lines.join("\n").as_bytes());
        }
    }

    fn save_lookup_history(&self, host: &dyn ClientHost) {
        if let Ok(path) = ConfigPath::new(LOOKUP_HISTORY_FILE) {
            let lines: Vec<String> = self.lookup_history.iter().map(StackKey::to_line).collect();
            let _ = host.data_files().write(&path, lines.join("\n").as_bytes());
        }
    }

    fn record_lookup(&mut self, key: StackKey) {
        self.lookup_history.retain(|k| *k != key);
        self.lookup_history.insert(0, key);
        self.lookup_history.truncate(1024);
        self.pending.push(PendingAction::SaveLookupHistory);
    }

    fn record_craft(&mut self, key: StackKey) {
        self.craft_history.retain(|k| *k != key);
        self.craft_history.insert(0, key);
        self.craft_history.truncate(256);
    }

    fn toggle_favorite(&mut self, key: StackKey) {
        match self.favorites.iter().position(|k| *k == key) {
            Some(at) => {
                self.favorites.remove(at);
            }
            None => self.favorites.push(key),
        }
        self.pending.push(PendingAction::SaveFavorites);
    }

    fn toggle_hidden(&mut self, key: StackKey, by_id: bool) {
        if by_id {
            let plain = StackKey::plain(&key.id);
            let any_hidden = self.hidden.iter().any(|k| k.id == key.id);
            if any_hidden {
                self.hidden.retain(|k| k.id != key.id);
            } else {
                for (entry, _) in &self.all {
                    if entry.id == key.id {
                        self.hidden.insert(entry.identity());
                    }
                }
                self.hidden.insert(plain);
            }
        } else if !self.hidden.remove(&key) {
            self.hidden.insert(key);
        }
        self.refilter();
        self.pending.push(PendingAction::SaveHidden);
    }

    fn is_emi_screen_open(&self) -> bool {
        self.config_screen.is_some() || self.history.is_open()
    }

    fn is_bom_open(&self) -> bool {
        self.config_screen.is_none() && self.history.current().is_some_and(RecipeScreenState::is_bom)
    }

    fn is_recipe_screen_open(&self) -> bool {
        self.config_screen.is_none() && self.history.current().is_some_and(|s| !s.is_bom())
    }

    fn active_tree_recipe_id(&self) -> Option<&str> {
        match &self.active_tree {
            Some(RecipeScreenState::Bom { recipe, .. }) if !recipe.id.is_empty() => Some(&recipe.id),
            _ => None,
        }
    }

    fn open_recipes(&mut self, entry: &ItemEntry, uses: bool) {
        let tabs = if uses { self.index.uses_for(entry) } else { self.index.recipes_for(entry) };
        if let Some(screen) = RecipeScreenState::recipes(tabs) {
            self.record_lookup(entry.identity());
            self.history.open(screen);
            self.search_focused = false;
        }
    }

    fn open_fluid_recipes(&mut self, fluid_id: &str, uses: bool) {
        let tabs = if uses { self.index.uses_for_fluid(fluid_id) } else { self.index.recipes_for_fluid(fluid_id) };
        if let Some(screen) = RecipeScreenState::recipes(tabs) {
            self.history.open(screen);
            self.search_focused = false;
        }
    }

    fn open_resolve_picker(&mut self, candidates: &[ItemEntry], target: ResolveTarget) {
        let tabs = self.index.recipes_for_candidates(candidates);
        if let Some(screen) = RecipeScreenState::resolve(tabs, target) {
            self.history.open(screen);
            self.search_focused = false;
        }
    }

    fn open_workstation(&mut self, workstation_id: &str) {
        let tabs = self.index.recipes_for_workstation(workstation_id);
        if let Some(screen) = RecipeScreenState::recipes(tabs) {
            self.history.open(screen);
            self.search_focused = false;
        }
    }

    fn open_all_recipes(&mut self) {
        let tabs = self.index.all_recipes();
        if let Some(screen) = RecipeScreenState::recipes(tabs) {
            self.history.open(screen);
            self.search_focused = false;
        }
    }

    fn open_bom(&mut self, recipe: RecipeEntry) {
        let bom_state = RecipeScreenState::bom(recipe);
        self.active_tree = Some(bom_state.clone());
        self.bom_pan = [0.0, 0.0];
        self.bom_zoom = 0;
        self.history.open(bom_state);
        self.search_focused = false;
    }

    fn open_active_tree(&mut self) {
        self.bom_pan = [0.0, 0.0];
        self.bom_zoom = 0;
        if let Some(tree) = self.active_tree.clone() {
            self.history.open(tree);
        } else {
            self.history.open(RecipeScreenState::bom_empty());
        }
        self.search_focused = false;
    }

    fn open_config_screen(&mut self) {
        self.config_screen = Some(ConfigScreenState::open(&self.config));
        self.search_focused = false;
    }

    fn sync_active_tree_from_history(&mut self) {
        if let Some(cur @ RecipeScreenState::Bom { .. }) = self.history.current() {
            self.active_tree = Some(cur.clone());
        }
    }

    fn open_station(host: &dyn ClientHost) -> Option<StationMenu> {
        let screen = host.current_screen()?;
        if screen.id != "inventory" {
            return None;
        }
        StationMenu::from_menu_id(screen.menu.as_deref())
    }

    fn sidebar_counts(&self) -> SidebarCounts {
        SidebarCounts {
            index: self.shown.len(),
            craftables: self.craftables.len(),
            favorites: self.favorites.len() + self.synthetic_favorites.len(),
            lookup_history: self.lookup_history.len(),
            craft_history: self.craft_history.len(),
        }
    }

    fn sidebar_data(&self, host: &dyn ClientHost) -> ui::SidebarData<'_> {
        let cursor_held = host.screen_menu().and_then(|m| m.carried(host)).flatten().is_some();
        ui::SidebarData {
            index: &self.shown,
            craftables: &self.craftables,
            favorites: &self.favorites,
            synthetic: &self.synthetic_favorites,
            lookup_history: &self.lookup_history,
            craft_history: &self.craft_history,
            hidden: &self.hidden,
            defaults: &self.defaults,
            chess: &self.chess,
            query: &self.query,
            search_focused: self.search_focused,
            search_highlight: self.search_highlight,
            drag_fav_from: self.drag_fav_from,
            locked_craftable: self.locked_craftable.as_ref().map(|(k, i, e, _)| (*k, *i, e.clone())),
            cursor_held,
            tick: self.tick_counter,
        }
    }

    fn filtered_exclusions(&self) -> Vec<[f32; 4]> {
        self.last_exclusions
            .iter()
            .copied()
            .filter(|r| !self.last_own_exclusions.iter().any(|own| rects_almost_equal(*r, *own)))
            .collect()
    }

    fn current_sidebar_layout_with_container(
        &self,
        container_rect: [f32; 4],
        ext: &[[f32; 4]],
    ) -> SidebarManagerLayout {
        compute_sidebar_manager_layout(
            &self.config,
            &self.sidebar_state,
            self.sidebar_counts(),
            self.active_tree.is_some(),
            self.last_screen_size[0],
            self.last_screen_size[1],
            container_rect,
            ext,
        )
    }

    fn current_sidebar_layout(&self) -> SidebarManagerLayout {
        let ext = self.filtered_exclusions();
        self.current_sidebar_layout_with_container(self.last_container_rect, &ext)
    }

    /// Compute coordinated `(RecipeScreen, SidebarManager)` layouts when `RecipeScreen` is open,
    /// using the Recipe Screen's outer bounds as the central exclusion box so EMI sidebars flank
    /// the centered Recipe Screen identically to upstream `RecipeScreen.java`.
    fn current_recipe_and_sidebars(&self, host: &dyn ClientHost) -> Option<(ScreenLayout, SidebarManagerLayout)> {
        let state = self.history.current()?;
        let bom = self.current_bom(host);
        let station = Self::open_station(host);
        let opts = RecipeScreenOpts::from_config(&self.config, self.bom_crafting_mode, self.bom_pan, self.bom_zoom);
        if state.is_bom() {
            let layout = compute_layout_full(
                state,
                self.last_screen_size[0],
                self.last_screen_size[1],
                None,
                bom.as_ref(),
                station,
                &self.defaults,
                opts,
            );
            let sb = self.current_sidebar_layout();
            return Some((layout, sb));
        }
        let initial = compute_layout_full(
            state,
            self.last_screen_size[0],
            self.last_screen_size[1],
            None,
            None,
            station,
            &self.defaults,
            opts,
        );
        let sb = self.current_sidebar_layout_with_container(initial.outer, &[]);
        let left_r = sb.panel(SidebarSide::Left).map(|p| p.panel[0] + p.panel[2]);
        let layout = compute_layout_full(
            state,
            self.last_screen_size[0],
            self.last_screen_size[1],
            sb.right_panel_left,
            None,
            station,
            &self.defaults,
            opts.with_left_panel_right(left_r),
        );
        Some((layout, sb))
    }

    fn current_bom(&self, host: &dyn ClientHost) -> Option<BomReport> {
        let RecipeScreenState::Bom { recipe, batches, resolutions } = self.history.current()? else {
            return None;
        };
        let inv = recipes::inventory_snapshot(host, &self.ids);
        compute_bom_with_defaults(&self.index, recipe, *batches, &inv, resolutions, &self.defaults)
    }

    fn current_layout(&self, host: &dyn ClientHost) -> Option<ScreenLayout> {
        self.current_recipe_and_sidebars(host).map(|(layout, _)| layout)
    }

    fn cycle_tick(&self) -> usize {
        (self.tick_counter / 20) as usize
    }

    fn matches_bind_or_control(
        &self,
        host: &dyn ClientHost,
        control_id: Option<&str>,
        bind: &KeyBind,
        event_key: &str,
        modifiers: u32,
    ) -> bool {
        if bind.matches(event_key, modifiers) {
            return true;
        }
        if let Some(cid) = control_id {
            if let Some((k, m)) = host.mod_key(ID, cid) {
                let b_mods = m.bits & 0x7;
                if k == event_key && (modifiers & 0x7) == b_mods {
                    return true;
                }
            }
        }
        false
    }

    fn trigger_fill_recipe(&mut self, host: &dyn ClientHost, recipe: &RecipeEntry, max: bool, take_output: bool) {
        if let Some(out) = recipe.primary_output() {
            self.record_craft(out.identity());
        }
        let open_station = Self::open_station(host);
        if let Some(station) = open_station {
            if recipe_fits_station(recipe, station) {
                self.pending.push(PendingAction::TransferStation { station, recipe: recipe.clone(), max, take_output });
                self.history.close();
                return;
            }
        }
        if !recipe.id.is_empty() {
            self.pending.push(PendingAction::TransferRecipe { id: recipe.id.clone(), max });
            self.history.close();
        }
    }

    fn drain_pending(
        &mut self,
        host: &mut dyn ClientHost,
        loot_tables: &[ParsedLootTable],
        loot_gen: u64,
        pack_data: &EmiPackData,
        pack_gen: u64,
    ) {
        let actions = std::mem::take(&mut self.pending);
        for action in actions {
            match action {
                PendingAction::TransferRecipe { id, max } => {
                    host.transfer_recipe_id(&id, max);
                    self.refresh_live_inventory_views(host);
                }
                PendingAction::TransferStation { station, recipe, max, take_output } => {
                    let ok = recipes::execute_station_transfer(
                        host,
                        &self.ids,
                        &self.index,
                        station,
                        &recipe,
                        max,
                        take_output,
                    );
                    if !ok && !recipe.id.is_empty() {
                        host.transfer_recipe_id(&recipe.id, max);
                    }
                    self.refresh_live_inventory_views(host);
                }
                PendingAction::Give { entry, full } => {
                    let creative = host.local_player().and_then(|p| p.is_creative(host)).unwrap_or(false);
                    let mut sent_via_net = false;
                    if !creative && self.server_has_emi && self.server_cheat_allowed {
                        if let Some(&key) = self.id_to_key.get(&entry.id) {
                            let count = if full { host.max_stack_size(key).unwrap_or(64).max(1) } else { 1 };
                            sent_via_net = net::try_send_create_item(host, &entry, count, full);
                        }
                    }
                    if !sent_via_net {
                        give_entry(host, &self.id_to_key, &self.stack_cache, &entry, full);
                    }
                }
                PendingAction::TakeScreenshot => {
                    let _ = host.request_screenshot();
                }
                PendingAction::SendChess(pkt) => {
                    let _ = net::send_chess_packet(host, &pkt);
                }
                PendingAction::SaveConfig => self.save_config(host),
                PendingAction::SaveFavorites => self.save_favorites(host),
                PendingAction::SaveDefaults => self.save_defaults(host),
                PendingAction::SaveHidden => self.save_hidden(host),
                PendingAction::SaveLookupHistory => self.save_lookup_history(host),
                PendingAction::ReloadIndex => {
                    self.load(host, loot_tables, loot_gen, pack_data, pack_gen);
                    self.refresh_live_inventory_views(host);
                }
                PendingAction::SyncLegacySettings => {
                    let cheat_val = if self.config.cheat_mode == CheatMode::True { "true" } else { "false" };
                    host.set_setting(ID, CHEAT, cheat_val);
                    host.set_setting(ID, MOD_NAME, if self.config.append_item_mod_id { "true" } else { "false" });
                    host.set_setting(ID, ORDER, &self.config.item_order.to_choice().to_string());
                }
            }
        }
    }
}

impl Emi {
    fn snapshot_loot(&self) -> (Vec<ParsedLootTable>, u64) {
        let Ok(store) = self.loot.lock() else {
            return (Vec::new(), 0);
        };
        (store.tables.values().cloned().collect(), store.generation)
    }

    fn snapshot_pack_data(&self) -> (EmiPackData, u64) {
        let Ok(store) = self.pack_data.lock() else {
            return (EmiPackData::default(), 0);
        };
        store.snapshot()
    }
}

#[mod_api::horizon_mod]
impl Hooks for Emi {
    fn register(&self, registrar: &mut dyn mod_api::Registrar, _: &mod_api::RegistrationContext) {
        let settings = [
            mod_api::SettingSpec::toggle(CHEAT, "emi.settings.cheat", false).tooltip("emi.settings.cheat.tooltip"),
            mod_api::SettingSpec::toggle(MOD_NAME, "emi.settings.mod_name", true)
                .tooltip("emi.settings.mod_name.tooltip"),
            mod_api::SettingSpec::choice(
                ORDER,
                "emi.settings.order",
                [
                    "emi.settings.order.creative",
                    "emi.settings.order.id",
                    "emi.settings.order.name",
                    "emi.settings.order.registry",
                ],
                0,
            ),
        ];
        for setting in settings {
            let _ = registrar.register_setting(setting);
        }

        let keys = [
            KeyRegistration::new(KEY_RECIPES, "key.keyboard.r")
                .label("emi.key.view_recipes")
                .category("emi.key.category")
                .context(KeyConflictContext::Gui),
            KeyRegistration::new(KEY_USES, "key.keyboard.u")
                .label("emi.key.view_uses")
                .category("emi.key.category")
                .context(KeyConflictContext::Gui),
            KeyRegistration::new(KEY_FAVORITE, "key.keyboard.a")
                .label("emi.key.favorite")
                .category("emi.key.category")
                .context(KeyConflictContext::Gui),
            KeyRegistration::new(KEY_BACK, "key.keyboard.backspace")
                .label("emi.key.back")
                .category("emi.key.category")
                .context(KeyConflictContext::Gui),
            KeyRegistration::new(KEY_TOGGLE, "key.keyboard.o")
                .label("emi.key.toggle_visibility")
                .category("emi.key.category")
                .context(KeyConflictContext::Gui),
        ];
        for mapping in keys {
            registrar.register_key_mapping(mapping);
        }
        net::register_payloads(registrar, Arc::clone(&self.net_inbox));
    }

    fn add_client_reload_listeners(&self, _host: &dyn ClientHost, event: &mut AddClientReloadListenersEvent<'_>) {
        reload::register_reload_listeners(event.listeners, Arc::clone(&self.pack_data));
    }

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        if let Some(player) = host.player(event.player) {
            net::send_ping_on_login(host, player);
        }
    }

    fn screenshot(&self, _host: &mut dyn ClientHost, event: &mut ScreenshotEvent<'_>) -> Flow {
        let req = {
            let Ok(mut state) = self.state.lock() else {
                return Flow::Continue;
            };
            state.pending_screenshot.take().map(|req| {
                let counter = state.screenshot_counter;
                state.screenshot_counter = state.screenshot_counter.wrapping_add(1);
                let scale = state.config.recipe_screenshot_scale as i32;
                (req, counter, scale)
            })
        };
        if let Some((req, counter, scale)) = req {
            if let Some((w, h, rgba)) = crop_and_scale_rgba(
                event.image.width,
                event.image.height,
                &event.image.rgba,
                req.rect,
                req.screen_size,
                scale,
            ) {
                *event.image = ScreenshotImage::new(w, h, rgba);
                *event.file_name = recipe_screenshot_filename(&req.recipe_id, counter);
            }
        }
        Flow::Continue
    }

    fn register_configs(&self, _: HostSide<'_>, event: &mut RegisterConfigsEvent<'_>) {
        event.configs.push(Config::new(ID, ConfigKind::Client, &EmiConfig::default().to_text()));
    }

    fn register_client_commands(&self, _: &mut dyn ClientHost, event: &mut RegisterClientCommandsEvent<'_>) {
        event.commands.push(mod_api::Command::new("emi view recipe <id:id>"));
        event.commands.push(mod_api::Command::new("emi view tree"));
        event.commands.push(mod_api::Command::new("emi tree goal <id:id>"));
        event.commands.push(mod_api::Command::new("emi tree resolution <id:id>"));
        event.commands.push(mod_api::Command::new("emi chess <player:word>"));
    }

    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        let parts: Vec<&str> = event.command.split_whitespace().collect();
        if parts.first().copied() != Some("emi") {
            return Flow::Continue;
        }
        let Ok(mut state) = self.state.lock() else {
            return Flow::Cancel;
        };
        match parts.as_slice() {
            ["emi", "view", "recipe", id] => {
                if let Some(rec) = state.index.get_by_id(id).cloned() {
                    let tabs =
                        vec![emi_core::model::CategoryTab { category: rec.category.clone(), recipes: vec![rec] }];
                    if let Some(screen) = RecipeScreenState::recipes(tabs) {
                        state.history.open(screen);
                        state.search_focused = false;
                        play_click_sound(host);
                    }
                }
            }
            ["emi", "view", "tree"] => {
                state.open_active_tree();
                play_click_sound(host);
            }
            ["emi", "tree", "goal", id] => {
                if let Some(rec) = state.index.get_by_id(id).cloned() {
                    state.open_bom(rec);
                    play_click_sound(host);
                }
            }
            ["emi", "tree", "resolution", id] => {
                if let Some(rec) = state.index.get_by_id(id).cloned() {
                    state.defaults.toggle(&rec);
                    state.pending.push(PendingAction::SaveDefaults);
                    play_click_sound(host);
                }
            }
            ["emi", "chess", "ai"] => {
                state.chess_opponent = None;
                state.chess.reset();
                play_click_sound(host);
            }
            ["emi", "chess", player] => {
                state.chess_opponent = Some(((*player).to_owned(), ChessSide::White));
                state.chess.reset();
                state.pending.push(PendingAction::SendChess(ChessPacket {
                    peer_name: (*player).to_owned(),
                    action: ChessAction::Invite,
                }));
                play_click_sound(host);
            }
            _ => {}
        }
        Flow::Cancel
    }

    fn config_loading(&self, _: HostSide<'_>, event: &mut ConfigLoadingEvent<'_>) {
        if event.config.mod_id != ID {
            return;
        }
        if let Ok(mut state) = self.state.lock() {
            state.config = EmiConfig::from_text(&event.config.text);
        }
    }

    fn config_reloading(&self, _: HostSide<'_>, event: &mut ConfigReloadingEvent<'_>) {
        if event.config.mod_id != ID {
            return;
        }
        if let Ok(mut state) = self.state.lock() {
            let old_src = state.config.index_source;
            let old_ord = state.config.item_order;
            state.config = EmiConfig::from_text(&event.config.text);
            if old_src != state.config.index_source || old_ord != state.config.item_order {
                state.pending.push(PendingAction::ReloadIndex);
            } else {
                state.refilter();
            }
        }
    }

    fn setting_changed(&self, host: &mut dyn ClientHost, event: &mut mod_api::SettingChangedEvent<'_>) {
        if event.mod_id != ID {
            return;
        }
        let (loot_tables, loot_gen) = self.snapshot_loot();
        let (pack_data, pack_gen) = self.snapshot_pack_data();
        let mut state = self.state.lock().unwrap();
        match event.key {
            CHEAT => {
                if let Some(on) = host.setting_bool(CHEAT) {
                    state.config.cheat_mode = if on { CheatMode::True } else { CheatMode::Creative };
                    state.save_config(host);
                }
            }
            MOD_NAME => {
                if let Some(on) = host.setting_bool(MOD_NAME) {
                    state.config.append_mod_id = on;
                    state.config.append_item_mod_id = on;
                    state.save_config(host);
                }
            }
            ORDER => {
                if let Some(choice) = host.setting_choice(ORDER) {
                    state.config.item_order = ItemOrder::from_choice(choice as usize);
                    state.save_config(host);
                    if !state.all.is_empty() {
                        state.load(host, &loot_tables, loot_gen, &pack_data, pack_gen);
                    }
                }
            }
            _ => {}
        }
    }

    fn loot_table_load(&self, _ctx: &dyn DataLoadContext, event: &mut LootTableLoadEvent<'_>) {
        let json_str = event.table.to_string();
        if let Some(parsed) = parse_loot_table_json(event.id, &json_str) {
            if let Ok(mut store) = self.loot.lock() {
                store.tables.insert(parsed.id.clone(), parsed);
                store.generation = store.generation.wrapping_add(1).max(1);
            }
        }
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        let (loot_tables, loot_gen) = self.snapshot_loot();
        let (pack_data, pack_gen) = self.snapshot_pack_data();
        let (net_ping, net_cmds, net_chess) = if let Ok(mut inbox) = self.net_inbox.lock() {
            (inbox.ping.take(), std::mem::take(&mut inbox.commands), std::mem::take(&mut inbox.chess))
        } else {
            (None, Vec::new(), Vec::new())
        };
        let mut state = self.state.lock().unwrap();
        state.tick_counter = state.tick_counter.wrapping_add(1);

        if host.local_player().is_none() {
            if !state.all.is_empty() {
                state.reset_world();
            }
            return;
        }

        if let Some(ping) = net_ping {
            state.server_has_emi = true;
            state.server_cheat_allowed = ping.cheat_allowed;
        }
        for cmd in net_cmds {
            match cmd.kind {
                EmiCommandKind::ViewRecipe => {
                    if let Some(rec) = state.index.get_by_id(&cmd.arg).cloned() {
                        let tabs =
                            vec![emi_core::model::CategoryTab { category: rec.category.clone(), recipes: vec![rec] }];
                        if let Some(screen) = RecipeScreenState::recipes(tabs) {
                            state.history.open(screen);
                            state.search_focused = false;
                        }
                    }
                }
                EmiCommandKind::ViewTree => state.open_active_tree(),
                EmiCommandKind::TreeGoal => {
                    if let Some(rec) = state.index.get_by_id(&cmd.arg).cloned() {
                        state.open_bom(rec);
                    }
                }
                EmiCommandKind::TreeResolution => {
                    if let Some(rec) = state.index.get_by_id(&cmd.arg).cloned() {
                        state.defaults.toggle(&rec);
                        state.pending.push(PendingAction::SaveDefaults);
                    }
                }
            }
        }
        for pkt in net_chess {
            match pkt.action {
                ChessAction::Invite => {
                    state.chess_opponent = Some((pkt.peer_name.clone(), ChessSide::Black));
                    state.chess.reset();
                    state.pending.push(PendingAction::SendChess(ChessPacket {
                        peer_name: pkt.peer_name,
                        action: ChessAction::Accept,
                    }));
                }
                ChessAction::Accept => {
                    if state.chess_opponent.as_ref().is_some_and(|(n, _)| n.eq_ignore_ascii_case(&pkt.peer_name)) {
                        state.chess.reset();
                    }
                }
                ChessAction::Move { from, to, .. } => {
                    if state.chess_opponent.as_ref().is_some_and(|(n, _)| n.eq_ignore_ascii_case(&pkt.peer_name)) {
                        state.chess.apply_remote_move(from as usize, to as usize);
                    }
                }
                ChessAction::Restart => {
                    if state.chess_opponent.as_ref().is_some_and(|(n, _)| n.eq_ignore_ascii_case(&pkt.peer_name)) {
                        state.chess.reset();
                    }
                }
            }
        }

        state.drain_pending(host, &loot_tables, loot_gen, &pack_data, pack_gen);

        let needs_reload = state.all.is_empty()
            || (loot_gen != 0 && state.loaded_loot_gen != loot_gen)
            || (pack_gen != 0 && state.loaded_pack_gen != pack_gen);
        if needs_reload {
            let first_load = state.all.is_empty();
            if first_load {
                state.load_persistent_data(host);
            }
            state.load(host, &loot_tables, loot_gen, &pack_data, pack_gen);
            if first_load {
                // Re-filter with loaded favorites/hidden now that `id_to_key` is populated.
                state.load_persistent_data(host);
                state.refilter();
            }
            if !state.all.is_empty() {
                // Ensure Horizon's built-in panel is cleared so EMI's unified SidebarManager owns the layout.
                host.panel_items(ID, Vec::new());
                state.refresh_live_inventory_views(host);
            }
            return;
        }

        // Refresh craftables & Craft-from-Tree progress every 4 ticks (200ms) while on an inventory screen.
        let screen_open = host.current_screen().is_some_and(|s| is_supported_screen(&s.id));
        if screen_open && state.tick_counter.saturating_sub(state.last_craftables_tick) >= 4 {
            state.last_craftables_tick = state.tick_counter;
            state.refresh_live_inventory_views(host);
        }
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, _: &mut RenderFramePostEvent) {
        let (loot_tables, loot_gen) = self.snapshot_loot();
        let (pack_data, pack_gen) = self.snapshot_pack_data();
        if let Ok(mut state) = self.state.try_lock() {
            if !state.pending.is_empty() {
                state.drain_pending(host, &loot_tables, loot_gen, &pack_data, pack_gen);
            }
        }
    }

    fn datapack_sync(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::DatapackSyncEvent<'_>) {
        *event.recipe_types = host.recipe_types().to_vec();
    }

    fn screen_exclusion_areas(&self, _host: &dyn ClientHost, event: &mut ScreenExclusionAreasEvent<'_>) {
        if !is_supported_screen(event.screen.id) {
            return;
        }
        let Ok(state) = self.state.try_lock() else { return };
        if !state.config.enabled {
            return;
        }
        event.areas.extend(state.last_own_exclusions.iter().copied());
    }

    fn item_tooltip(&self, _host: &dyn ClientHost, event: &mut mod_api::ItemTooltipEvent<'_>) {
        let Ok(state) = self.state.try_lock() else { return };
        let [mx, my] = state.last_mouse;
        if state.is_emi_screen_open() {
            event.lines.clear();
            return;
        }
        if state.config.enabled && state.last_own_exclusions.iter().any(|r| rect_contains(*r, mx, my)) {
            event.lines.clear();
            return;
        }
        if !state.config.append_item_mod_id {
            return;
        }
        let Some(id) = state.ids.get(&event.stack.item()) else { return };
        let namespace = id.split(':').next().unwrap_or("minecraft");
        let mut style = mod_api::text::TextStyle::default();
        style.color = Some("blue".into());
        style.italic = Some(true);
        event.lines.push((mod_api::Text::literal(format_mod_name(namespace)).with_style(style), u32::MAX));
    }

    fn screen_render_pre(&self, host: &dyn ClientHost, event: &mut ScreenRenderPreEvent<'_>) -> Flow {
        if !is_supported_screen(event.screen.id) {
            return Flow::Continue;
        }
        let Ok(mut state) = self.state.try_lock() else {
            return Flow::Continue;
        };
        state.last_screen_size = event.draw.size();
        state.last_mouse = event.screen.mouse;
        state.last_container_rect = event.screen.rect;
        state.last_screen_id = event.screen.id.to_owned();
        state.last_exclusions = host.screen_exclusion();

        // When EMI's own full-screen view (RecipeScreen, BoMScreen, or ConfigScreen) is open,
        // cancel the underlying inventory/container draw so ZERO inventory bleeds behind it!
        // `screen_render_post` still runs and draws EMI cleanly over the blurred live world.
        if state.is_emi_screen_open() { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_render_inventory_mob_effects(
        &self,
        _host: &dyn ClientHost,
        event: &mut ScreenRenderInventoryMobEffectsEvent<'_>,
    ) -> Flow {
        let Ok(state) = self.state.try_lock() else {
            return Flow::Continue;
        };
        if !state.config.enabled {
            return Flow::Continue;
        }
        if state.is_emi_screen_open() {
            return Flow::Cancel;
        }
        let container_w = event.screen.rect[2].round() as i32;
        match state.config.effect_location {
            EffectLocation::Top | EffectLocation::Hidden => Flow::Cancel,
            EffectLocation::Right => {
                event.compact = event.available_space < 120;
                event.horizontal_offset = 0;
                Flow::Continue
            }
            EffectLocation::RightCompressed => {
                event.compact = true;
                event.horizontal_offset = 0;
                Flow::Continue
            }
            EffectLocation::LeftCompressed => {
                event.compact = true;
                event.horizontal_offset = -(container_w + 4 + 32);
                Flow::Continue
            }
            EffectLocation::Left => {
                event.compact = false;
                event.horizontal_offset = -(container_w + 4 + 120);
                Flow::Continue
            }
        }
    }

    fn screen_render_foreground(&self, host: &dyn ClientHost, event: &mut ScreenRenderForegroundEvent<'_>) {
        if !is_supported_screen(event.screen.id) {
            return;
        }
        let Ok(mut state) = self.state.try_lock() else { return };
        if state.is_emi_screen_open() {
            return;
        }
        state.last_screen_size = event.draw.size();
        state.last_mouse = event.screen.mouse;
        state.last_container_rect = event.screen.rect;
        state.last_screen_id = event.screen.id.to_owned();
        state.last_exclusions = host.screen_exclusion();

        if !state.config.enabled {
            return;
        }

        // Inventory search highlight & Craft-from-Tree container overlays
        ui::draw_inventory_overlays(
            host,
            event.draw,
            &state.ids,
            state.search_highlight && !state.query.trim().is_empty(),
            state.config.inventory_search_highlight,
            &state.matched_keys,
            &state.crafting_mode_needs,
            event.screen.id,
        );

        let top_effects_rect = if state.config.effect_location == EffectLocation::Top {
            ui::draw_top_mob_effects(host, event.draw, event.screen.id, event.screen.rect)
        } else {
            None
        };

        let mut ext = state.filtered_exclusions();
        if let Some(r) = top_effects_rect {
            ext.push(r);
        }
        let sb_layout = state.current_sidebar_layout_with_container(state.last_container_rect, &ext);
        state.last_own_exclusions = sb_layout.exclusion_areas();
        if let Some(r) = top_effects_rect {
            state.last_own_exclusions.push(r);
        }
        state.last_left_panel_right = sb_layout.panel(SidebarSide::Left).map(|p| p.panel[0] + p.panel[2]);
        state.last_right_panel_left = sb_layout.right_panel_left;

        let data = state.sidebar_data(host);
        ui::draw_sidebar_manager(
            host,
            event.draw,
            &state.config,
            &sb_layout,
            &data,
            &state.id_to_key,
            &state.stack_cache,
            &ext,
            event.screen.mouse,
        );
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if !is_supported_screen(event.screen.id) {
            return;
        }
        let Ok(mut state) = self.state.try_lock() else { return };
        let screen_size = event.draw.size();

        // 1. Full-screen EMI Config Screen / ConfigEnumScreen / Presets Screen
        if state.config_screen.is_some() {
            let cs_snap = state.config_screen.clone().unwrap();
            let mut layout = compute_config_screen_layout(&state.config, &cs_snap, screen_size[0], screen_size[1]);
            if cs_snap.scrollbar_dragging {
                if let Some(cs_mut) = state.config_screen.as_mut() {
                    cs_mut.update_scrollbar_drag(&layout, event.screen.mouse[1]);
                }
                let cs_updated = state.config_screen.as_ref().unwrap();
                layout = compute_config_screen_layout(&state.config, cs_updated, screen_size[0], screen_size[1]);
            }
            let cs_ref = state.config_screen.as_ref().unwrap();
            config_ui::draw_config_screen(
                host,
                event.draw,
                &state.config,
                cs_ref,
                &layout,
                event.screen.mouse,
                state.tick_counter,
            );
            config_ui::draw_config_tooltip(host, event.draw, &layout, event.screen.mouse);
            return;
        }

        // Release miscraft prevention lock once cursor leaves the locked slot.
        if let Some((lock_kind, lock_idx, _, _)) = &state.locked_craftable {
            let sb_layout = state.current_sidebar_layout();
            let still_on_slot = matches!(
                hit_test_sidebar_manager(&sb_layout, event.screen.mouse[0], event.screen.mouse[1]),
                SidebarHit::Slot { kind, index, .. } if kind == *lock_kind && index == *lock_idx
            );
            if !still_on_slot {
                state.locked_craftable = None;
            }
        }

        // 2. Full-screen BoM Recipe Tree or centered Recipe Screen (+ flanking sidebars)
        if state.history.is_open() {
            if let (Some(screen_state), Some((layout, sb_layout))) =
                (state.history.current(), state.current_recipe_and_sidebars(host))
            {
                let bom_report = state.current_bom(host);
                let inventory = recipes::inventory_snapshot(host, &state.ids);
                let cycle = state.cycle_tick();
                let is_creative = host.local_player().and_then(|p| p.is_creative(host)).unwrap_or(false);
                ui::draw_recipe_screen(
                    host,
                    event.draw,
                    &state.config,
                    screen_state,
                    &layout,
                    &state.id_to_key,
                    &state.stack_cache,
                    &inventory,
                    event.screen.mouse,
                    cycle,
                    state.tick_counter,
                    state.active_tree_recipe_id(),
                );

                // Sidebars flank the Recipe Screen (not shown on full-screen BoMScreen).
                let mut sidebar_tooltip_shown = false;
                if !screen_state.is_bom() && state.config.enabled {
                    let data = state.sidebar_data(host);
                    ui::draw_sidebar_manager(
                        host,
                        event.draw,
                        &state.config,
                        &sb_layout,
                        &data,
                        &state.id_to_key,
                        &state.stack_cache,
                        &[],
                        event.screen.mouse,
                    );
                    sidebar_tooltip_shown = ui::draw_sidebar_tooltip(
                        host,
                        event.draw,
                        &state.config,
                        &sb_layout,
                        &data,
                        &state.id_to_key,
                        &state.stack_cache,
                        is_creative,
                        event.screen.mouse,
                    );
                }

                if !sidebar_tooltip_shown {
                    ui::draw_recipe_tooltip(
                        host,
                        event.draw,
                        &state.config,
                        &state.index,
                        &state.defaults,
                        screen_state,
                        &layout,
                        &state.id_to_key,
                        &state.stack_cache,
                        &inventory,
                        bom_report.as_ref(),
                        is_creative,
                        event.screen.mouse,
                        cycle,
                    );
                }
            }
            return;
        }

        // 3. Normal Inventory / Creative screen sidebar & top-effects tooltips
        if state.config.enabled {
            let mut drew_tooltip = false;
            if state.config.effect_location == EffectLocation::Top {
                drew_tooltip = ui::draw_top_mob_effects_tooltip(
                    host,
                    event.draw,
                    event.screen.id,
                    event.screen.rect,
                    event.screen.mouse,
                );
            }
            if !drew_tooltip {
                let sb_layout = state.current_sidebar_layout();
                let data = state.sidebar_data(host);
                let is_creative = host.local_player().and_then(|p| p.is_creative(host)).unwrap_or(false);
                ui::draw_sidebar_tooltip(
                    host,
                    event.draw,
                    &state.config,
                    &sb_layout,
                    &data,
                    &state.id_to_key,
                    &state.stack_cache,
                    is_creative,
                    event.screen.mouse,
                );
            }
        } else if let Some(start) = state.disabled_toast_start {
            let elapsed = state.tick_counter.saturating_sub(start);
            if elapsed < 160 {
                ui::draw_disabled_toast(host, event.draw, &state.config, elapsed);
            } else {
                state.disabled_toast_start = None;
            }
        }
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        let [mx, my] = event.screen.mouse;
        let right_click = event.button == 1;
        let shift = (event.modifiers & 1) != 0;
        let ctrl = (event.modifiers & 2) != 0 || (event.modifiers & 8) != 0;

        if !is_supported_screen(event.screen.id) {
            return Flow::Continue;
        }
        let Ok(mut state) = self.state.try_lock() else {
            return Flow::Continue;
        };
        state.last_mouse = [mx, my];

        // 0. EMI Config Screen / ConfigEnumScreen / Presets Screen overlay
        if let Some(cs) = state.config_screen.clone() {
            let layout =
                compute_config_screen_layout(&state.config, &cs, state.last_screen_size[0], state.last_screen_size[1]);
            let hit = hit_test_config_screen(&layout, mx, my);
            let mut commit_int: Option<(ConfigField, usize, i32)> = None;
            if let Some(cs_mut) = state.config_screen.as_mut() {
                cs_mut.search_focused = matches!(hit, ConfigHit::SearchBox);
                if !matches!(hit, ConfigHit::Primary(_)) {
                    cs_mut.listening_bind = None;
                }
                if !matches!(hit, ConfigHit::IntText(_, _)) {
                    if let Some((f, sub)) = cs_mut.focused_int.take() {
                        if let Ok(parsed) = cs_mut.focused_int_text.trim().parse::<i32>() {
                            commit_int = Some((f, sub, parsed));
                        }
                        cs_mut.focused_int_text.clear();
                    }
                }
            }
            if let Some((f, sub, value)) = commit_int {
                mutate_config_field(&mut state.config, f, ConfigMutation::SetInt { sub, value });
                state.pending.push(PendingAction::SaveConfig);
            }
            match hit {
                ConfigHit::EnumChoice(idx) => {
                    play_click_sound(host);
                    if let Some(picker) = state.config_screen.as_mut().and_then(|c| c.enum_picker.take()) {
                        if let Some(choice) = picker.choices.get(idx) {
                            let reload = apply_enum_choice(&mut state.config, picker.target, choice.value_key);
                            state.refilter();
                            state.pending.push(PendingAction::SaveConfig);
                            state.pending.push(PendingAction::SyncLegacySettings);
                            if reload {
                                state.pending.push(PendingAction::ReloadIndex);
                            }
                        }
                    }
                }
                ConfigHit::EnumDone => {
                    play_click_sound(host);
                    if let Some(cs_mut) = state.config_screen.as_mut() {
                        cs_mut.enum_picker = None;
                        cs_mut.scrollbar_dragging = false;
                    }
                }
                ConfigHit::ScrollbarThumb => {
                    if !right_click {
                        let thumb_y = layout
                            .enum_picker
                            .as_ref()
                            .and_then(|ep| ep.scrollbar_thumb)
                            .or(layout.scrollbar_thumb)
                            .map_or(my, |r| r[1]);
                        if let Some(cs_mut) = state.config_screen.as_mut() {
                            cs_mut.scrollbar_dragging = true;
                            cs_mut.scrollbar_drag_offset = my - thumb_y;
                        }
                    }
                }
                ConfigHit::ScrollbarTrack => {
                    if !right_click {
                        let thumb_h = layout
                            .enum_picker
                            .as_ref()
                            .and_then(|ep| ep.scrollbar_thumb)
                            .or(layout.scrollbar_thumb)
                            .map_or(32.0, |r| r[3]);
                        if let Some(cs_mut) = state.config_screen.as_mut() {
                            cs_mut.scrollbar_dragging = true;
                            cs_mut.scrollbar_drag_offset = thumb_h / 2.0;
                            cs_mut.update_scrollbar_drag(&layout, my);
                        }
                    }
                }
                ConfigHit::SearchBox => {
                    if right_click {
                        if let Some(cs_mut) = state.config_screen.as_mut() {
                            cs_mut.search.clear();
                            cs_mut.scroll = 0.0;
                        }
                    }
                }
                ConfigHit::Jump(id) => {
                    play_click_sound(host);
                    let target_scroll = jump_scroll_offset(&state.config, &cs, id).clamp(0.0, layout.max_scroll);
                    if let Some(cs_mut) = state.config_screen.as_mut() {
                        cs_mut.scroll = target_scroll;
                    }
                }
                ConfigHit::GroupToggle(id) => {
                    play_click_sound(host);
                    if let Some(cs_mut) = state.config_screen.as_mut() {
                        cs_mut.toggle_group(id);
                    }
                }
                ConfigHit::Presets => {
                    play_click_sound(host);
                    if let Some(cs_mut) = state.config_screen.as_mut() {
                        cs_mut.presets_open = true;
                        cs_mut.search_focused = false;
                        cs_mut.listening_bind = None;
                        cs_mut.presets_scroll = 0.0;
                    }
                }
                ConfigHit::GlobalToggle => {
                    play_click_sound(host);
                    state.pending.push(PendingAction::SaveConfig);
                }
                ConfigHit::OpenEnum(target) => {
                    play_click_sound(host);
                    let picker = build_enum_picker(&state.config, target);
                    if let Some(cs_mut) = state.config_screen.as_mut() {
                        cs_mut.enum_picker = Some(picker);
                        cs_mut.scrollbar_dragging = false;
                    }
                }
                ConfigHit::IntText(field, sub) => {
                    let cur_val = get_int_value(&state.config, field, sub).unwrap_or(0);
                    if let Some(cs_mut) = state.config_screen.as_mut() {
                        cs_mut.focused_int = Some((field, sub));
                        cs_mut.focused_int_text = cur_val.to_string();
                    }
                }
                ConfigHit::IntUp(field, sub) | ConfigHit::IntDown(field, sub) => {
                    play_click_sound(host);
                    let mag = if shift {
                        10
                    } else if ctrl {
                        5
                    } else {
                        1
                    };
                    let delta = if matches!(hit, ConfigHit::IntUp(_, _)) { mag } else { -mag };
                    mutate_config_field(&mut state.config, field, ConfigMutation::StepInt { sub, delta });
                    state.pending.push(PendingAction::SaveConfig);
                }
                ConfigHit::BindClear(field) => {
                    play_click_sound(host);
                    mutate_config_field(&mut state.config, field, ConfigMutation::ClearBind);
                    state.pending.push(PendingAction::SaveConfig);
                }
                ConfigHit::Primary(field) => {
                    play_click_sound(host);
                    if is_bind_field(field) {
                        if let Some(cs_mut) = state.config_screen.as_mut() {
                            if right_click {
                                cs_mut.listening_bind = None;
                                mutate_config_field(&mut state.config, field, ConfigMutation::ClearBind);
                                state.pending.push(PendingAction::SaveConfig);
                            } else {
                                cs_mut.listening_bind = Some(field);
                            }
                        }
                    } else {
                        let reload =
                            mutate_config_field(&mut state.config, field, ConfigMutation::Primary { right_click });
                        state.refilter();
                        state.pending.push(PendingAction::SaveConfig);
                        state.pending.push(PendingAction::SyncLegacySettings);
                        if reload {
                            state.pending.push(PendingAction::ReloadIndex);
                        }
                    }
                }
                ConfigHit::Revert => {
                    if layout.change_count > 0 {
                        play_click_sound(host);
                        if let Some(backup) = state.config_screen.as_ref().map(|c| c.backup.clone()) {
                            state.config = backup;
                            state.refilter();
                            state.pending.push(PendingAction::SaveConfig);
                            state.pending.push(PendingAction::SyncLegacySettings);
                            state.pending.push(PendingAction::ReloadIndex);
                        }
                    }
                }
                ConfigHit::Done => {
                    play_click_sound(host);
                    if cs.presets_open {
                        if let Some(cs_mut) = state.config_screen.as_mut() {
                            cs_mut.presets_open = false;
                            cs_mut.scrollbar_dragging = false;
                        }
                    } else {
                        state.config_screen = None;
                        state.pending.push(PendingAction::SaveConfig);
                    }
                }
                ConfigHit::Outside | ConfigHit::Row(_) => {}
            }
            return Flow::Cancel;
        }

        // 1. Unified SidebarManager clicks (active on Inventory/Creative & RecipeScreen, NOT on full-screen BoMScreen)
        if state.config.enabled && !state.is_bom_open() {
            let sb_layout = if state.is_recipe_screen_open() {
                state
                    .current_recipe_and_sidebars(host)
                    .map(|(_, sb)| sb)
                    .unwrap_or_else(|| state.current_sidebar_layout())
            } else {
                state.current_sidebar_layout()
            };
            match hit_test_sidebar_manager(&sb_layout, mx, my) {
                SidebarHit::ConfigButton => {
                    play_click_sound(host);
                    state.open_config_screen();
                    return Flow::Cancel;
                }
                SidebarHit::TreeButton => {
                    play_click_sound(host);
                    state.open_active_tree();
                    return Flow::Cancel;
                }
                SidebarHit::SearchBox => {
                    state.search_focused = true;
                    if right_click {
                        state.query.clear();
                        state.search_history.reset_cursor();
                        state.refilter();
                    } else if state.tick_counter.saturating_sub(state.last_search_click_tick) <= 8 {
                        state.search_highlight = !state.search_highlight;
                        state.last_search_click_tick = 0;
                    } else {
                        state.last_search_click_tick = state.tick_counter;
                    }
                    return Flow::Cancel;
                }
                SidebarHit::PrevPage(side) => {
                    if let Some(p) = sb_layout.panel(side) {
                        if p.page_count > 1 {
                            play_click_sound(host);
                            state.sidebar_state.side_mut(side).page = wrap_index(p.page as isize - 1, p.page_count);
                        }
                    }
                    state.search_focused = false;
                    return Flow::Cancel;
                }
                SidebarHit::NextPage(side) => {
                    if let Some(p) = sb_layout.panel(side) {
                        if p.page_count > 1 {
                            play_click_sound(host);
                            state.sidebar_state.side_mut(side).page = wrap_index(p.page as isize + 1, p.page_count);
                        }
                    }
                    state.search_focused = false;
                    return Flow::Cancel;
                }
                SidebarHit::CycleType(side) => {
                    play_click_sound(host);
                    let sb_cfg = state.config.sidebar(side).clone();
                    let delta = if shift || right_click { -1 } else { 1 };
                    state.sidebar_state.side_mut(side).cycle_type(&sb_cfg, delta);
                    state.search_focused = false;
                    return Flow::Cancel;
                }
                SidebarHit::Slot { kind, index, .. } => {
                    state.search_focused = false;
                    if kind == SidebarType::Chess {
                        play_click_sound(host);
                        if let Some((opponent, my_side)) = state.chess_opponent.clone() {
                            if right_click {
                                state.chess.reset();
                                state.pending.push(PendingAction::SendChess(ChessPacket {
                                    peer_name: opponent,
                                    action: ChessAction::Restart,
                                }));
                            } else if let Some((from, to)) = state.chess.click_square_multiplayer(index, my_side) {
                                state.pending.push(PendingAction::SendChess(ChessPacket {
                                    peer_name: opponent,
                                    action: ChessAction::Move { from: from as u8, to: to as u8, promo: 0 },
                                }));
                            }
                        } else if right_click {
                            state.chess.reset();
                        } else {
                            state.chess.click_square(index);
                        }
                        return Flow::Cancel;
                    }

                    // Drag-to-reorder user favorites
                    if kind == SidebarType::Favorites && !right_click && index < state.favorites.len() {
                        state.drag_fav_from = Some(index);
                    }

                    // Synthetic BoM crafting step click
                    if kind == SidebarType::Favorites && index >= state.favorites.len() {
                        let syn = state.synthetic_favorites.get(index - state.favorites.len()).cloned();
                        if let Some(s) = syn {
                            if !right_click {
                                if let Some(rec_id) = &s.recipe_id {
                                    if let Some(rec) = state.index.get_by_id(rec_id).cloned() {
                                        play_click_sound(host);
                                        state.trigger_fill_recipe(host, &rec, shift, ctrl);
                                        return Flow::Cancel;
                                    }
                                }
                            }
                            state.open_recipes(&s.item, right_click);
                        }
                        return Flow::Cancel;
                    }

                    // Craftables click fills/crafts on left click (with miscraft prevention!), opens recipes on right click
                    if kind == SidebarType::Craftables {
                        let target_pair = if state.config.miscraft_prevention {
                            state
                                .locked_craftable
                                .as_ref()
                                .filter(|(lk, li, _, _)| *lk == kind && *li == index)
                                .map(|(_, _, e, rid)| (e.clone(), rid.clone()))
                                .or_else(|| state.craftables.get(index).cloned())
                        } else {
                            state.craftables.get(index).cloned()
                        };
                        if let Some((entry, rec_id)) = target_pair {
                            if !right_click {
                                if let Some(rec) = state.index.get_by_id(&rec_id).cloned() {
                                    play_click_sound(host);
                                    if state.config.miscraft_prevention {
                                        state.locked_craftable = Some((kind, index, entry.clone(), rec_id.clone()));
                                    }
                                    state.trigger_fill_recipe(host, &rec, shift, ctrl);
                                    return Flow::Cancel;
                                }
                            }
                            state.open_recipes(&entry, false);
                        }
                        return Flow::Cancel;
                    }

                    let entry = state.sidebar_data(host).entry_at(kind, index);
                    if let Some(entry) = entry {
                        // Index edit mode: Ctrl+Click hides stack, Ctrl+Shift+Click hides all variants of item id.
                        if kind == SidebarType::Index && state.config.edit_mode && ctrl && !right_click {
                            play_click_sound(host);
                            state.toggle_hidden(entry.identity(), shift);
                            return Flow::Cancel;
                        }
                        let is_creative = host.local_player().and_then(|p| p.is_creative(host)).unwrap_or(false);
                        if state.config.cheat_mode.is_active(is_creative) {
                            play_click_sound(host);
                            state.pending.push(PendingAction::Give { entry, full: !right_click });
                        } else {
                            state.open_recipes(&entry, right_click);
                        }
                    }
                    return Flow::Cancel;
                }
                SidebarHit::PanelBody(_) => {
                    state.search_focused = false;
                    return Flow::Cancel;
                }
                SidebarHit::Outside => {
                    state.search_focused = false;
                }
            }
        }

        if !state.history.is_open() {
            // Intercept vanilla recipe book button click when `recipe_book_action` is configured.
            if !right_click && state.config.recipe_book_action != RecipeBookAction::Default {
                if let Some(btn_rect) = recipe_book_button_rect(
                    event.screen.id,
                    event.screen.menu,
                    event.screen.rect[0],
                    state.last_screen_size[1],
                ) {
                    if rect_contains(btn_rect, mx, my) {
                        play_click_sound(host);
                        match state.config.recipe_book_action {
                            RecipeBookAction::ToggleCraftables => {
                                let target_side =
                                    [SidebarSide::Right, SidebarSide::Left, SidebarSide::Top, SidebarSide::Bottom]
                                        .into_iter()
                                        .find(|&s| state.config.sidebar(s).pages.contains(&SidebarType::Craftables));
                                if let Some(side) = target_side {
                                    let sb_cfg = state.config.sidebar(side).clone();
                                    let active = state.sidebar_state.side(side).active_type(&sb_cfg);
                                    if active == Some(SidebarType::Craftables) {
                                        if sb_cfg.pages.contains(&SidebarType::Index) {
                                            state.sidebar_state.side_mut(side).focus_type(&sb_cfg, SidebarType::Index);
                                        } else {
                                            state.sidebar_state.side_mut(side).cycle_type(&sb_cfg, 1);
                                        }
                                    } else {
                                        state.sidebar_state.side_mut(side).focus_type(&sb_cfg, SidebarType::Craftables);
                                    }
                                    state.refresh_live_inventory_views(host);
                                }
                            }
                            RecipeBookAction::ToggleVisibility => {
                                state.config.enabled = !state.config.enabled;
                                state.search_focused = false;
                                state.disabled_toast_start =
                                    if state.config.enabled { None } else { Some(state.tick_counter) };
                                state.pending.push(PendingAction::SaveConfig);
                            }
                            RecipeBookAction::Default => {}
                        }
                        return Flow::Cancel;
                    }
                }
            }
            return Flow::Continue;
        }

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
                play_click_sound(host);
                if let Some(cur) = state.history.current_mut() {
                    cur.step_tab_page(-1);
                }
                Flow::Cancel
            }
            HitTarget::TabNext => {
                play_click_sound(host);
                if let Some(cur) = state.history.current_mut() {
                    cur.step_tab_page(1);
                }
                Flow::Cancel
            }
            HitTarget::Tab(idx) => {
                play_click_sound(host);
                if let Some(cur) = state.history.current_mut() {
                    cur.set_tab(idx as isize);
                }
                Flow::Cancel
            }
            HitTarget::CategoryPrev => {
                play_click_sound(host);
                if let Some(cur) = state.history.current_mut() {
                    if let RecipeScreenState::Recipes { tab, .. } = cur {
                        let next = *tab as isize - 1;
                        cur.set_tab(next);
                    }
                }
                Flow::Cancel
            }
            HitTarget::CategoryNext => {
                play_click_sound(host);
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
                    play_click_sound(host);
                    state.open_all_recipes();
                }
                Flow::Cancel
            }
            HitTarget::PagePrev => {
                play_click_sound(host);
                if let Some(cur) = state.history.current_mut() {
                    cur.step_page(-1, layout.page_count);
                }
                Flow::Cancel
            }
            HitTarget::PageNext => {
                play_click_sound(host);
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
            HitTarget::RecipeSlot { recipe_index, is_output, stacks, .. } => {
                // `default_stack` bind (default Ctrl+LeftClick on output slot): set/unset default recipe
                if is_output && ctrl && !right_click {
                    let recipe = state
                        .history
                        .current()
                        .and_then(|cur| cur.active_tab())
                        .and_then(|tab| tab.recipes.get(recipe_index))
                        .cloned();
                    if let Some(rec) = recipe {
                        if rec.supports_tree {
                            play_click_sound(host);
                            state.defaults.toggle(&rec);
                            state.pending.push(PendingAction::SaveDefaults);
                            return Flow::Cancel;
                        }
                    }
                }
                if let Some(entry) = ui::cycling_stack(&stacks, cycle).cloned() {
                    let is_creative = host.local_player().and_then(|p| p.is_creative(host)).unwrap_or(false);
                    if state.config.cheat_mode.is_active(is_creative) && shift {
                        play_click_sound(host);
                        state.pending.push(PendingAction::Give { entry, full: !right_click });
                    } else {
                        state.open_recipes(&entry, right_click);
                    }
                }
                Flow::Cancel
            }
            HitTarget::FluidSlot(fluid) => {
                state.open_fluid_recipes(&fluid.id, right_click);
                Flow::Cancel
            }
            HitTarget::FillButton { recipe_index, .. } => {
                if !right_click {
                    let chosen_recipe = state
                        .history
                        .current()
                        .and_then(|cur| cur.active_tab())
                        .and_then(|tab| tab.recipes.get(recipe_index))
                        .cloned();
                    if let Some(rec) = chosen_recipe {
                        play_click_sound(host);
                        state.trigger_fill_recipe(host, &rec, shift, ctrl);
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
                    play_click_sound(host);
                    state.open_bom(rec);
                }
                Flow::Cancel
            }
            HitTarget::DefaultButton { recipe_index, .. } => {
                let recipe = state
                    .history
                    .current()
                    .and_then(|cur| cur.active_tab())
                    .and_then(|tab| tab.recipes.get(recipe_index))
                    .cloned();
                if let Some(rec) = recipe {
                    play_click_sound(host);
                    state.defaults.toggle(&rec);
                    state.pending.push(PendingAction::SaveDefaults);
                }
                Flow::Cancel
            }
            HitTarget::ScreenshotButton { recipe_index, .. } => {
                play_click_sound(host);
                if let Some(block) = layout.recipes.iter().find(|b| b.recipe_index == recipe_index) {
                    state.pending_screenshot = Some(PendingRecipeScreenshot {
                        rect: block.background_rect,
                        recipe_id: block.recipe_id.clone(),
                        screen_size: state.last_screen_size,
                    });
                }
                state.pending.push(PendingAction::TakeScreenshot);
                Flow::Cancel
            }
            HitTarget::ResolveButton { recipe_index } => {
                play_click_sound(host);
                let (resolve_target, chosen) = match state.history.current() {
                    Some(RecipeScreenState::Recipes { tabs, tab, resolve_target, .. }) => {
                        (resolve_target.clone(), tabs.get(*tab).and_then(|t| t.recipes.get(recipe_index)).cloned())
                    }
                    _ => (None, None),
                };
                if let (Some(rt), Some(chosen_recipe)) = (resolve_target, chosen) {
                    if state.history.back() {
                        if let Some(RecipeScreenState::Bom { recipe, resolutions, .. }) = state.history.current_mut() {
                            if rt.is_root {
                                *recipe = chosen_recipe;
                            } else if let Some(out) = chosen_recipe.primary_output() {
                                resolutions.set_recipe(rt.slot_key, out.identity(), chosen_recipe.id);
                            }
                        }
                        state.sync_active_tree_from_history();
                    }
                }
                Flow::Cancel
            }
            HitTarget::ResolveRawButton => {
                play_click_sound(host);
                let resolve_target = match state.history.current() {
                    Some(RecipeScreenState::Recipes { resolve_target, .. }) => resolve_target.clone(),
                    _ => None,
                };
                if let Some(rt) = resolve_target {
                    if !rt.is_root && state.history.back() {
                        if let Some(RecipeScreenState::Bom { resolutions, .. }) = state.history.current_mut() {
                            resolutions.recipes.insert(rt.key, NodeResolution::Raw);
                        }
                        state.sync_active_tree_from_history();
                    }
                }
                Flow::Cancel
            }
            HitTarget::BomBack => {
                play_click_sound(host);
                state.history.back();
                Flow::Cancel
            }
            HitTarget::BomResetResolutions => {
                play_click_sound(host);
                if let Some(RecipeScreenState::Bom { resolutions, .. }) = state.history.current_mut() {
                    *resolutions = Default::default();
                }
                state.bom_pan = [0.0, 0.0];
                state.bom_zoom = 0;
                state.sync_active_tree_from_history();
                Flow::Cancel
            }
            HitTarget::BomCraftingMode => {
                play_click_sound(host);
                state.bom_crafting_mode = !state.bom_crafting_mode;
                state.sync_active_tree_from_history();
                state.refresh_live_inventory_views(host);
                Flow::Cancel
            }
            HitTarget::BomBatchDelta(delta) => {
                play_click_sound(host);
                if ctrl {
                    if let Some(RecipeScreenState::Bom { batches, .. }) = state.history.current_mut() {
                        *batches = if delta > 0 { (*batches * 2).min(64) } else { (*batches / 2).max(1) };
                    }
                } else {
                    let step = if shift { delta * 16 } else { delta };
                    if let Some(cur) = state.history.current_mut() {
                        cur.step_bom_batches(step);
                    }
                }
                state.sync_active_tree_from_history();
                Flow::Cancel
            }
            HitTarget::BomIdealBatch => {
                play_click_sound(host);
                if let Some(bom) = &layout.bom {
                    let ideal = bom.ideal_batch;
                    if let Some(cur) = state.history.current_mut() {
                        cur.set_bom_batches(ideal);
                    }
                }
                state.sync_active_tree_from_history();
                Flow::Cancel
            }
            HitTarget::BomTreeNode(idx) => {
                play_click_sound(host);
                let node = layout.bom.as_ref().and_then(|b| b.tree_nodes.get(idx)).cloned();
                if let Some(node) = node {
                    if right_click {
                        if !node.is_root {
                            if let Some(RecipeScreenState::Bom { resolutions, .. }) = state.history.current_mut() {
                                if shift {
                                    resolutions.toggle_raw(node.key);
                                } else if node.recipe_id.is_some() || node.collapsed {
                                    resolutions.toggle_collapsed(node.key);
                                }
                            }
                            state.sync_active_tree_from_history();
                        }
                    } else if shift && !node.is_root {
                        // Shift+Left-click auto-resolves using items in inventory!
                        let candidates = if node.slot_alternatives.is_empty() {
                            vec![ItemEntry::with_components(node.key.id.clone(), 1, node.key.components.clone())]
                        } else {
                            node.slot_alternatives.clone()
                        };
                        let inv = recipes::inventory_snapshot(host, &state.ids);
                        if let Some((out_key, rec_id)) = auto_resolve_node(&state.index, &candidates, &inv) {
                            if let Some(RecipeScreenState::Bom { resolutions, .. }) = state.history.current_mut() {
                                resolutions.set_recipe(node.slot_key, out_key, rec_id);
                            }
                            state.sync_active_tree_from_history();
                        }
                    } else if node.alternative_count > 0 {
                        let candidates = if node.slot_alternatives.is_empty() {
                            vec![ItemEntry::with_components(node.key.id.clone(), 1, node.key.components.clone())]
                        } else {
                            node.slot_alternatives.clone()
                        };
                        state.open_resolve_picker(
                            &candidates,
                            ResolveTarget { key: node.key, slot_key: node.slot_key, is_root: node.is_root },
                        );
                    }
                }
                Flow::Cancel
            }
            HitTarget::BomItem(entry) => {
                state.open_recipes(&entry, right_click);
                Flow::Cancel
            }
            HitTarget::PanelBody => {
                // Start BoM tree pan drag when clicking inside the tree viewport
                if layout.bom.as_ref().is_some_and(|b| rect_contains(b.tree_clip, mx, my)) {
                    state.bom_dragging = true;
                }
                Flow::Cancel
            }
            HitTarget::BomHelp => Flow::Cancel,
            HitTarget::DecorationTooltip(_) => Flow::Cancel,
            HitTarget::Outside => {
                if !state.is_bom_open() {
                    state.history.close();
                }
                Flow::Cancel
            }
        }
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        if !is_supported_screen(event.screen.id) {
            return Flow::Continue;
        }
        let Ok(mut state) = self.state.try_lock() else {
            return Flow::Continue;
        };
        state.last_mouse = event.screen.mouse;
        if let Some(cs_snap) = state.config_screen.clone() {
            if cs_snap.scrollbar_dragging {
                let layout = compute_config_screen_layout(
                    &state.config,
                    &cs_snap,
                    state.last_screen_size[0],
                    state.last_screen_size[1],
                );
                if let Some(cs_mut) = state.config_screen.as_mut() {
                    cs_mut.update_scrollbar_drag(&layout, event.screen.mouse[1]);
                }
                return Flow::Cancel;
            }
            return Flow::Cancel;
        }
        if state.bom_dragging && matches!(state.history.current(), Some(RecipeScreenState::Bom { .. })) {
            state.bom_pan[0] = (state.bom_pan[0] + event.delta[0] as f32).clamp(-240.0, 240.0);
            state.bom_pan[1] = (state.bom_pan[1] + event.delta[1] as f32).clamp(-160.0, 160.0);
            let _ = host;
            return Flow::Cancel;
        }
        if state.drag_fav_from.is_some() {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_mouse_button_released_pre(
        &self,
        _host: &dyn ClientHost,
        event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        if !is_supported_screen(event.screen.id) {
            return Flow::Continue;
        }
        let Ok(mut state) = self.state.try_lock() else {
            return Flow::Continue;
        };
        if let Some(cs_mut) = state.config_screen.as_mut() {
            if cs_mut.scrollbar_dragging {
                cs_mut.scrollbar_dragging = false;
                return Flow::Cancel;
            }
        }
        if state.bom_dragging {
            state.bom_dragging = false;
            return Flow::Cancel;
        }
        if let Some(from) = state.drag_fav_from.take() {
            let [mx, my] = event.screen.mouse;
            let sb_layout = state.current_sidebar_layout();
            if let SidebarHit::Slot { kind: SidebarType::Favorites, index: to, .. } =
                hit_test_sidebar_manager(&sb_layout, mx, my)
            {
                if from < state.favorites.len() && to < state.favorites.len() && from != to {
                    let item = state.favorites.remove(from);
                    state.favorites.insert(to, item);
                    state.pending.push(PendingAction::SaveFavorites);
                }
            }
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        let [mx, my] = event.screen.mouse;
        let delta: isize = if event.scroll[1] > 0.0 {
            -1
        } else if event.scroll[1] < 0.0 {
            1
        } else {
            0
        };

        if !is_supported_screen(event.screen.id) {
            return Flow::Continue;
        }
        let Ok(mut state) = self.state.try_lock() else {
            return Flow::Continue;
        };

        // Config screen / ConfigEnumScreen / Presets scrolling
        if let Some(cs) = state.config_screen.clone() {
            let layout =
                compute_config_screen_layout(&state.config, &cs, state.last_screen_size[0], state.last_screen_size[1]);
            let max_s = layout.enum_picker.as_ref().map_or(layout.max_scroll, |ep| ep.max_scroll);
            if let Some(cs_mut) = state.config_screen.as_mut() {
                let s = cs_mut.active_scroll_mut();
                *s = (*s + delta as f32 * 22.0).clamp(0.0, max_s);
            }
            return Flow::Cancel;
        }

        // Scroll wheel over any EMI sidebar pages that sidebar (or subpanel)
        if state.config.enabled && !state.is_bom_open() {
            let sb_layout = if state.is_recipe_screen_open() {
                state
                    .current_recipe_and_sidebars(host)
                    .map(|(_, sb)| sb)
                    .unwrap_or_else(|| state.current_sidebar_layout())
            } else {
                state.current_sidebar_layout()
            };
            for panel in &sb_layout.panels {
                if rect_contains(panel.panel, mx, my) {
                    if delta != 0 {
                        for sub in &panel.subpanels {
                            if rect_contains(sub.rect, mx, my) && sub.page_count > 1 {
                                let side_st = state.sidebar_state.side_mut(panel.side);
                                if side_st.subpanel_pages.len() <= sub.subpanel_index {
                                    side_st.subpanel_pages.resize(sub.subpanel_index + 1, 0);
                                }
                                side_st.subpanel_pages[sub.subpanel_index] =
                                    wrap_index(sub.page as isize + delta, sub.page_count);
                                return Flow::Cancel;
                            }
                        }
                        if panel.page_count > 1 {
                            state.sidebar_state.side_mut(panel.side).page =
                                wrap_index(panel.page as isize + delta, panel.page_count);
                        }
                    }
                    return Flow::Cancel;
                }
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
            let ctrl = (event.modifiers & 2) != 0 || (event.modifiers & 8) != 0;
            if let Some(bom) = &layout.bom {
                if rect_contains(bom.batch_label_rect, mx, my) {
                    if ctrl {
                        if let Some(RecipeScreenState::Bom { batches, .. }) = state.history.current_mut() {
                            *batches = if delta < 0 { (*batches * 2).min(64) } else { (*batches / 2).max(1) };
                        }
                    } else {
                        let step = if shift { -delta as i32 * 16 } else { -delta as i32 };
                        if let Some(cur) = state.history.current_mut() {
                            cur.step_bom_batches(step);
                        }
                    }
                    state.sync_active_tree_from_history();
                } else if rect_contains(bom.tree_clip, mx, my) {
                    state.bom_zoom = (state.bom_zoom - delta as i32).clamp(-3, 3);
                }
                return Flow::Cancel;
            }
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

    fn screen_char_typed_pre(&self, _host: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        if !is_supported_screen(event.screen.id) {
            return Flow::Continue;
        }
        let Ok(mut state) = self.state.try_lock() else {
            return Flow::Continue;
        };
        if state.config_screen.is_some() {
            let mut commit_int: Option<(ConfigField, usize, i32)> = None;
            if let Some(cs) = state.config_screen.as_mut() {
                if let Some((f, sub)) = cs.focused_int {
                    let ch = event.c;
                    if (ch.is_ascii_digit() || (ch == '-' && cs.focused_int_text.is_empty()))
                        && cs.focused_int_text.len() < 8
                    {
                        cs.focused_int_text.push(ch);
                        if let Ok(v) = cs.focused_int_text.parse::<i32>() {
                            commit_int = Some((f, sub, v));
                        }
                    }
                } else if cs.search_focused
                    && !cs.is_listening()
                    && !event.c.is_control()
                    && cs.search.chars().count() < 50
                {
                    cs.search.push(event.c);
                    cs.scroll = 0.0;
                }
            }
            if let Some((f, sub, value)) = commit_int {
                mutate_config_field(&mut state.config, f, ConfigMutation::SetInt { sub, value });
                state.pending.push(PendingAction::SaveConfig);
            }
            return Flow::Cancel;
        }
        if !state.search_focused || !state.config.enabled {
            return Flow::Continue;
        }
        if !event.c.is_control() && state.query.chars().count() < 80 {
            state.query.push(event.c);
            state.search_history.reset_cursor();
            state.refilter();
        }
        Flow::Cancel
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        let mods = event.modifiers;
        let shift = (mods & 1) != 0;
        let ctrl = (mods & 2) != 0 || (mods & 8) != 0;
        let alt = (mods & 4) != 0;

        if !is_supported_screen(event.screen.id) {
            return Flow::Continue;
        }
        let Ok(mut state) = self.state.try_lock() else {
            return Flow::Continue;
        };
        let [mx, my] = state.last_mouse;

        // 0. EMI Config Screen / ConfigEnumScreen / Presets Screen key handling
        if state.config_screen.is_some() {
            if let Some(listening_field) = state.config_screen.as_ref().and_then(|c| c.listening_bind) {
                if !is_modifier_key(event.key) {
                    let new_bind = if event.key == "key.keyboard.escape" {
                        KeyBind::unbound()
                    } else {
                        KeyBind { key: event.key.to_owned(), ctrl, shift, alt }
                    };
                    mutate_config_field(&mut state.config, listening_field, ConfigMutation::SetBind(new_bind));
                    if let Some(cs) = state.config_screen.as_mut() {
                        cs.listening_bind = None;
                    }
                    state.pending.push(PendingAction::SaveConfig);
                }
                return Flow::Cancel;
            }
            if let Some((f, sub)) = state.config_screen.as_ref().and_then(|c| c.focused_int) {
                match event.key {
                    "key.keyboard.escape" | "key.keyboard.enter" | "key.keyboard.kp.enter" => {
                        let parsed =
                            state.config_screen.as_ref().and_then(|c| c.focused_int_text.trim().parse::<i32>().ok());
                        if let Some(value) = parsed {
                            mutate_config_field(&mut state.config, f, ConfigMutation::SetInt { sub, value });
                            state.pending.push(PendingAction::SaveConfig);
                        }
                        if let Some(cs) = state.config_screen.as_mut() {
                            cs.focused_int = None;
                            cs.focused_int_text.clear();
                        }
                        return Flow::Cancel;
                    }
                    "key.keyboard.backspace" => {
                        let parsed = if let Some(cs) = state.config_screen.as_mut() {
                            cs.focused_int_text.pop();
                            if cs.focused_int_text.is_empty() {
                                Some(0)
                            } else {
                                cs.focused_int_text.parse::<i32>().ok()
                            }
                        } else {
                            None
                        };
                        if let Some(value) = parsed {
                            mutate_config_field(&mut state.config, f, ConfigMutation::SetInt { sub, value });
                            state.pending.push(PendingAction::SaveConfig);
                        }
                        return Flow::Cancel;
                    }
                    _ => return Flow::Cancel,
                }
            }
            if state.config_screen.as_ref().is_some_and(|c| c.search_focused) {
                match event.key {
                    "key.keyboard.escape" | "key.keyboard.enter" | "key.keyboard.kp.enter" => {
                        if let Some(cs) = state.config_screen.as_mut() {
                            cs.search_focused = false;
                        }
                        return Flow::Cancel;
                    }
                    "key.keyboard.backspace" => {
                        if let Some(cs) = state.config_screen.as_mut() {
                            cs.search.pop();
                            cs.scroll = 0.0;
                        }
                        return Flow::Cancel;
                    }
                    _ => return Flow::Cancel,
                }
            }
            if event.key == "key.keyboard.escape" || event.key == "key.keyboard.e" {
                let in_enum = state.config_screen.as_ref().is_some_and(|c| c.enum_picker.is_some());
                let in_presets = state.config_screen.as_ref().is_some_and(|c| c.presets_open);
                if in_enum {
                    if let Some(cs) = state.config_screen.as_mut() {
                        cs.enum_picker = None;
                        cs.scrollbar_dragging = false;
                    }
                } else if in_presets {
                    if let Some(cs) = state.config_screen.as_mut() {
                        cs.presets_open = false;
                        cs.scrollbar_dragging = false;
                    }
                } else {
                    state.config_screen = None;
                    state.pending.push(PendingAction::SaveConfig);
                }
                return Flow::Cancel;
            }
            return Flow::Cancel;
        }

        // Global EMI toggle visibility (`Ctrl+O`) works even when EMI is currently hidden!
        if state.config.binds.toggle_visibility.matches(event.key, mods) {
            state.config.enabled = !state.config.enabled;
            state.search_focused = false;
            if !state.config.enabled {
                state.disabled_toast_start = Some(state.tick_counter);
            } else {
                state.disabled_toast_start = None;
            }
            state.pending.push(PendingAction::SaveConfig);
            return Flow::Cancel;
        }

        // Unified Search Box keyboard editing
        if state.search_focused && state.config.enabled {
            match event.key {
                "key.keyboard.escape" | "key.keyboard.enter" | "key.keyboard.kp.enter" => {
                    let q = state.query.clone();
                    state.search_history.push(&q);
                    state.search_focused = false;
                    return Flow::Cancel;
                }
                "key.keyboard.backspace" => {
                    if ctrl {
                        state.query.clear();
                    } else {
                        state.query.pop();
                    }
                    state.search_history.reset_cursor();
                    state.refilter();
                    return Flow::Cancel;
                }
                "key.keyboard.up" => {
                    let cur = state.query.clone();
                    if let Some(prev) = state.search_history.up(&cur) {
                        state.query = prev;
                        state.refilter();
                    }
                    return Flow::Cancel;
                }
                "key.keyboard.down" => {
                    if let Some(next) = state.search_history.down() {
                        state.query = next;
                        state.refilter();
                    }
                    return Flow::Cancel;
                }
                _ => return Flow::Cancel,
            }
        }

        // Escape always closes EMI Recipe Screen / BoM first (leaving container screen open).
        if state.history.is_open() && event.key == "key.keyboard.escape" {
            state.history.close();
            return Flow::Cancel;
        }

        // Global EMI binds (focus search, clear search, display all recipes, open Recipe Tree)
        if state.config.enabled {
            if state.config.binds.focus_search.matches(event.key, mods) {
                state.search_focused = true;
                return Flow::Cancel;
            }
            if state.config.binds.clear_search.matches(event.key, mods) {
                state.query.clear();
                state.refilter();
                return Flow::Cancel;
            }
            if state.config.binds.display_all_recipes.matches(event.key, mods) {
                state.open_all_recipes();
                return Flow::Cancel;
            }
            if state.config.binds.view_tree.matches(event.key, mods) {
                state.open_active_tree();
                return Flow::Cancel;
            }
        }

        // BoM shortcuts: Ctrl+R random recipe tree (works on both Bom and BomEmpty!), Ctrl+C clear active tree
        if state.is_bom_open() && ctrl {
            if event.key == "key.keyboard.r" {
                let all_trees = state.index.tree_recipes_all();
                if !all_trees.is_empty() {
                    let pick = (state.tick_counter as usize) % all_trees.len();
                    let rec = all_trees[pick].clone();
                    state.open_bom(rec);
                }
                return Flow::Cancel;
            }
            if event.key == "key.keyboard.c" {
                state.active_tree = None;
                state.bom_crafting_mode = false;
                state.synthetic_favorites.clear();
                state.crafting_mode_needs.clear();
                state.history.open(RecipeScreenState::bom_empty());
                return Flow::Cancel;
            }
        }

        let is_recipes =
            state.matches_bind_or_control(host, Some(KEY_RECIPES), &state.config.binds.view_recipes, event.key, mods);
        let is_uses =
            state.matches_bind_or_control(host, Some(KEY_USES), &state.config.binds.view_uses, event.key, mods);
        let is_fav =
            state.matches_bind_or_control(host, Some(KEY_FAVORITE), &state.config.binds.favorite, event.key, mods);
        let is_back = state.matches_bind_or_control(host, Some(KEY_BACK), &state.config.binds.back, event.key, mods);
        let is_forward = state.config.binds.forward.matches(event.key, mods);
        let is_stack_tree = state.config.binds.view_stack_tree.matches(event.key, mods);
        let is_copy_id = state.config.binds.copy_id.matches(event.key, mods);
        let is_default_stack = state.config.binds.default_stack.matches(event.key, mods);
        let is_hide = state.config.edit_mode && state.config.binds.hide_stack.matches(event.key, mods);
        let is_hide_id = state.config.edit_mode && state.config.binds.hide_stack_by_id.matches(event.key, mods);

        // 1. Keybinds while hovering any EMI sidebar slot
        if state.config.enabled
            && !state.is_bom_open()
            && (is_recipes || is_uses || is_fav || is_stack_tree || is_copy_id || is_hide || is_hide_id)
        {
            let sb_layout = if state.is_recipe_screen_open() {
                state
                    .current_recipe_and_sidebars(host)
                    .map(|(_, sb)| sb)
                    .unwrap_or_else(|| state.current_sidebar_layout())
            } else {
                state.current_sidebar_layout()
            };
            if let SidebarHit::Slot { kind, index, .. } = hit_test_sidebar_manager(&sb_layout, mx, my) {
                if let Some(entry) = state.sidebar_data(host).entry_at(kind, index) {
                    if is_copy_id {
                        copy_id_to_clipboard(host, &entry.id);
                    } else if is_hide || is_hide_id {
                        state.toggle_hidden(entry.identity(), is_hide_id);
                    } else if is_fav {
                        state.toggle_favorite(entry.identity());
                    } else if is_stack_tree {
                        if let Some(rec) = state.index.tree_recipes_producing(&entry).first().copied().cloned() {
                            state.open_bom(rec);
                        }
                    } else {
                        state.open_recipes(&entry, is_uses);
                    }
                    return Flow::Cancel;
                }
            }
        }

        // 2. When Recipe Screen is NOT open: full component-aware hovered item lookup via `host.screen_hovered_stack()`!
        if !state.history.is_open() {
            if is_recipes || is_uses || is_fav || is_stack_tree || is_copy_id {
                let hovered_entry = host
                    .screen_hovered_stack()
                    .and_then(|stack| recipes::stack_to_item_entry(host, &state.ids, &stack))
                    .or_else(|| {
                        host.screen_hovered_item().and_then(|k| state.ids.get(&k).cloned()).map(ItemEntry::plain)
                    });
                if let Some(entry) = hovered_entry {
                    if is_copy_id {
                        copy_id_to_clipboard(host, &entry.id);
                    } else if is_fav {
                        state.toggle_favorite(entry.identity());
                    } else if is_stack_tree {
                        if let Some(rec) = state.index.tree_recipes_producing(&entry).first().copied().cloned() {
                            state.open_bom(rec);
                        }
                    } else {
                        state.open_recipes(&entry, is_uses);
                    }
                    return Flow::Cancel;
                }
            }
            return Flow::Continue;
        }

        // 3. Recipe Screen / BoM keyboard navigation
        if is_back {
            state.history.back();
            return Flow::Cancel;
        }
        if is_forward {
            state.history.forward();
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

        if is_recipes || is_uses || is_fav || is_stack_tree || is_copy_id || is_default_stack {
            if let Some(layout) = state.current_layout(host) {
                let cycle = state.cycle_tick();
                match hit_test(&layout, mx, my) {
                    HitTarget::FluidSlot(fluid) if !is_fav => {
                        if is_copy_id {
                            copy_id_to_clipboard(host, &fluid.id);
                        } else {
                            state.open_fluid_recipes(&fluid.id, is_uses);
                        }
                    }
                    HitTarget::RecipeSlot { recipe_index, is_output, stacks, .. } if is_copy_id || is_default_stack => {
                        let rec = state
                            .history
                            .current()
                            .and_then(|cur| cur.active_tab())
                            .and_then(|tab| tab.recipes.get(recipe_index))
                            .cloned();
                        if is_copy_id {
                            if let Some(r) = rec.filter(|r| !r.id.is_empty()) {
                                copy_id_to_clipboard(host, &r.id);
                            } else if let Some(entry) = ui::cycling_stack(&stacks, cycle) {
                                copy_id_to_clipboard(host, &entry.id);
                            }
                        } else if is_default_stack && is_output {
                            if let Some(r) = rec.filter(|r| r.supports_tree) {
                                play_click_sound(host);
                                state.defaults.toggle(&r);
                                state.pending.push(PendingAction::SaveDefaults);
                            }
                        }
                    }
                    other => {
                        let hovered_entry = match other {
                            HitTarget::RecipeSlot { stacks, .. } => ui::cycling_stack(&stacks, cycle).cloned(),
                            HitTarget::BomTreeNode(idx) => {
                                layout.bom.as_ref().and_then(|b| b.tree_nodes.get(idx)).map(|n| n.item.clone())
                            }
                            HitTarget::BomItem(entry) => Some(entry),
                            HitTarget::Workstation(id) => Some(ItemEntry::plain(id)),
                            _ => None,
                        };
                        if let Some(entry) = hovered_entry {
                            if is_copy_id {
                                copy_id_to_clipboard(host, &entry.id);
                            } else if is_fav {
                                state.toggle_favorite(entry.identity());
                            } else if is_stack_tree {
                                if let Some(rec) = state.index.tree_recipes_producing(&entry).first().copied().cloned()
                                {
                                    state.open_bom(rec);
                                }
                            } else {
                                state.open_recipes(&entry, is_uses);
                            }
                        }
                    }
                }
            }
            return Flow::Cancel;
        }

        Flow::Continue
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut ScreenClosingEvent<'_>) {
        if let Ok(mut state) = self.state.try_lock() {
            state.config_screen = None;
            state.history.close();
            state.search_focused = false;
            state.bom_dragging = false;
            state.drag_fav_from = None;
            state.locked_craftable = None;
            state.last_own_exclusions.clear();
        }
    }
}
