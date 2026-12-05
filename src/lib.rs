//! EMI for Horizon: an item and recipe viewer on the mod API's item panel.
//!
//! The ported behaviour follows EMI (https://github.com/emilyploszaj/emi, MIT): a searchable item list,
//! left click (or `R`) for the recipes that make a stack, right click (or `U`) for the recipes that use it,
//! `A` over a stack to favourite it (favourites lead the list; a search starting with `*` lists only them),
//! and a cheat mode in which a click gives the item instead.

mod recipes;

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{ClientHost, ClientTickPostEvent, ConfigPath, Hooks, ItemKey, PanelEvent, PanelStyle, Stack};

const ID: &str = "emi";
const FAVORITES: &str = "favorites.txt";

/// Setting keys (Options > Mods > EMI).
const CHEAT: &str = "cheat";
const MOD_NAME: &str = "mod_name";
const ORDER: &str = "order";

/// The selected language's text for `emi.<key>`, else the English one.
pub(crate) fn tr(host: &dyn ClientHost, key: &str, english: &str) -> String {
    host.translate(&format!("{ID}.{key}")).unwrap_or_else(|| english.to_owned())
}

#[derive(Default)]
struct State {
    /// Every item's id by key (the API gives no way back from a key to its name).
    ids: HashMap<ItemKey, String>,
    /// Every item, as the panel lists them (in the order the setting picks); set once the world has them.
    all: Vec<Stack>,
    /// Lowercased search text per item of `all`: its id and its translated name.
    haystack: Vec<String>,
    /// The items the panel shows now (`all` filtered by `query`), by the index the panel reports.
    shown: Vec<Stack>,
    query: String,
    /// Favourite items in the order they were added; they lead the list.
    favorites: Vec<ItemKey>,
    /// The recipe page open, if any.
    page: Option<recipes::Page>,
}

#[derive(Default)]
struct Emi(Mutex<State>);

fn name_of(host: &dyn ClientHost, id: &str) -> String {
    let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id));
    let path = path.replace('/', ".");
    ["item", "block"]
        .iter()
        .find_map(|kind| host.translate(&format!("{kind}.{namespace}.{path}")))
        .unwrap_or_default()
}

/// The name of the mod an id's namespace belongs to, as EMI's tooltips show it: "Minecraft" for vanilla,
/// else the namespace in words (the API names no mods, so `create_deco` reads "Create Deco").
fn mod_name(namespace: &str) -> String {
    if namespace == "minecraft" {
        return "Minecraft".into();
    }
    namespace
        .split(['_', '-'])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map(|c| c.to_uppercase().chain(chars).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Gives the player `count` of `stack`'s item: as the creative inventory does in creative mode, else by `/give`
/// (which the server allows to operators only, and answers in chat).
fn give(host: &mut dyn ClientHost, ids: &HashMap<ItemKey, String>, stack: &Stack, full: bool) {
    let Some(id) = ids.get(&stack.item) else { return };
    let count = if full { host.max_stack_size(stack.item).unwrap_or(64).max(1) } else { 1 };
    let creative = host.local_player().and_then(|player| player.is_creative(host)).unwrap_or(false);
    if creative && host.give(stack.item, count).is_ok() {
        return;
    }
    let _ = host.send_chat(&format!("/give @s {id} {count}"));
}

impl State {
    fn load(&mut self, host: &dyn ClientHost) {
        let mut ids = host.registry_entries("minecraft:item").unwrap_or_default();
        ids.sort_by_key(|id| id.to_string());
        self.ids.clear();
        let potions = recipes::potions(host);
        let mut items: Vec<(Stack, String, String)> = Vec::new();
        for id in ids {
            let text = id.to_string();
            let Some(item) = host.item_key(&id) else { continue };
            if text == "minecraft:air" {
                continue;
            }
            let name = name_of(host, &text);
            items.push((Stack { item, count: 1, components: String::new() }, format!("{text} {name}").to_lowercase(), name.clone()));
            // Each potion brewing makes, after its bottle, as EMI lists them.
            for variant in potions.iter().filter(|stack| stack.item == item) {
                let effect = variant.components.split("potion:\"").nth(1).and_then(|rest| rest.split('"').next()).unwrap_or_default();
                let name = recipes::display_name(host, &text, variant);
                items.push((variant.clone(), format!("{text} {effect} {name}").to_lowercase(), name));
            }
            self.ids.insert(item, text);
        }
        // Order 1: by translated name (A to Z); else by id, which keeps each mod's items together.
        if host.setting_choice(ORDER) == Some(1) {
            items.sort_by(|a, b| a.2.to_lowercase().cmp(&b.2.to_lowercase()));
        }
        (self.all, self.haystack) = items.into_iter().map(|(stack, hay, _)| (stack, hay)).unzip();
    }

    fn refilter(&mut self) {
        let only_favorites = self.query.starts_with('*');
        let text = self.query.trim_start_matches('*').to_lowercase();
        // `@mod` matches the namespace, as EMI's `@` search does; other words match the id or the name.
        let words: Vec<&str> = text.split_whitespace().collect();
        let matches: Vec<(bool, &Stack)> = self
            .all
            .iter()
            .zip(&self.haystack)
            .filter(|(_, hay)| {
                words.iter().all(|word| match word.strip_prefix('@') {
                    Some(namespace) => hay.split(':').next().is_some_and(|ns| ns.contains(namespace)),
                    None => hay.contains(word),
                })
            })
            .map(|(stack, _)| (self.favorites.contains(&stack.item), stack))
            .filter(|(favorite, _)| *favorite || !only_favorites)
            .collect();
        // Favourites first, each group in list order.
        self.shown = matches.iter().filter(|(f, _)| *f).chain(matches.iter().filter(|(f, _)| !*f)).map(|(_, stack)| (*stack).clone()).collect();
    }

    fn load_favorites(&mut self, host: &dyn ClientHost) {
        let Ok(path) = ConfigPath::new(FAVORITES) else { return };
        let Ok(bytes) = host.data_files().read(&path) else { return };
        let by_id: HashMap<&str, ItemKey> = self.ids.iter().map(|(key, id)| (id.as_str(), *key)).collect();
        self.favorites = String::from_utf8_lossy(&bytes).lines().filter_map(|id| by_id.get(id.trim()).copied()).collect();
    }

    fn save_favorites(&self, host: &dyn ClientHost) {
        let Ok(path) = ConfigPath::new(FAVORITES) else { return };
        let text: Vec<&str> = self.favorites.iter().filter_map(|key| self.ids.get(key).map(String::as_str)).collect();
        let _ = host.data_files().write(&path, text.join("\n").as_bytes());
    }

    fn toggle_favorite(&mut self, item: ItemKey) {
        match self.favorites.iter().position(|key| *key == item) {
            Some(at) => {
                self.favorites.remove(at);
            }
            None => self.favorites.push(item),
        }
    }

    /// Shows the item list again (after a search, a favourite or a setting changed).
    fn show_items(&mut self, host: &mut dyn ClientHost) {
        self.refilter();
        if self.page.is_none() {
            // An empty list takes the panel away, search box and all, and the player could not change the search
            // back: a search that matches nothing shows a barrier instead (its click finds no item, so does nothing).
            let items = match (self.shown.is_empty(), self.all.iter().find(|s| self.ids.get(&s.item).is_some_and(|id| id == "minecraft:barrier"))) {
                (true, Some(barrier)) => vec![barrier.clone()],
                _ => self.shown.clone(),
            };
            host.panel_items(ID, items);
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for Emi {
    fn register(&self, registrar: &mut dyn mod_api::Registrar, _: &mod_api::RegistrationContext) {
        let settings = [
            mod_api::SettingSpec::toggle(CHEAT, "emi.settings.cheat", false).tooltip("emi.settings.cheat.tooltip"),
            mod_api::SettingSpec::toggle(MOD_NAME, "emi.settings.mod_name", true).tooltip("emi.settings.mod_name.tooltip"),
            mod_api::SettingSpec::choice(ORDER, "emi.settings.order", ["emi.settings.order.id", "emi.settings.order.name"], 0),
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
        state.show_items(host);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        let mut state = self.0.lock().unwrap();
        if !state.all.is_empty() || host.local_player().is_none() {
            return;
        }
        state.load(host);
        state.load_favorites(host);
        if state.all.is_empty() {
            return;
        }
        host.panel_style(ID, PanelStyle::Viewer);
        state.show_items(host);
    }

    /// Ask the server to send this player every recipe type, so modded machines' recipes can be shown too
    /// (a client otherwise sees only vanilla's and the content mods' recipes).
    fn datapack_sync(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::DatapackSyncEvent<'_>) {
        *event.recipe_types = host.recipe_types().to_vec();
    }

    /// The mod an item comes from, under its tooltip, as EMI adds it.
    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut mod_api::ItemTooltipEvent<'_>) {
        if host.setting_bool(MOD_NAME) == Some(false) {
            return;
        }
        let Ok(state) = self.0.try_lock() else { return };
        let Some(id) = state.ids.get(&event.stack.item()) else { return };
        let namespace = id.split(':').next().unwrap_or("minecraft");
        let mut style = mod_api::text::TextStyle::default();
        style.color = Some("blue".into());
        style.italic = Some(true);
        event.lines.push((mod_api::Text::literal(mod_name(namespace)).with_style(style), u32::MAX));
    }

    fn panel_event(&self, host: &mut dyn ClientHost, event: &mut mod_api::PanelEventEvent) {
        if event.mod_id != ID {
            return;
        }
        let mut state = self.0.lock().unwrap();
        let state = &mut *state;
        match event.event.clone() {
            PanelEvent::Search(text) => {
                state.query = text;
                state.page = None;
                host.panel_recipes(ID, "", Vec::new(), 0, Vec::new());
                state.show_items(host);
            }
            PanelEvent::Clicked { index, right } => {
                let Some(stack) = state.shown.get(index as usize).cloned() else { return };
                if host.setting_bool(CHEAT) == Some(true) {
                    // Cheat mode, as EMI's: left click gives a stack, right click one item.
                    give(host, &state.ids, &stack, !right);
                } else {
                    recipes::open(&mut state.page, &state.ids, host, &stack, right);
                }
            }
            PanelEvent::SlotClicked { stack, right, .. } => recipes::open(&mut state.page, &state.ids, host, &stack, right),
            PanelEvent::Key { key, stack } => match key.as_str() {
                "key.keyboard.a" => {
                    state.toggle_favorite(stack.item);
                    state.save_favorites(host);
                    state.show_items(host);
                }
                "key.keyboard.r" => recipes::open(&mut state.page, &state.ids, host, &stack, false),
                "key.keyboard.u" => recipes::open(&mut state.page, &state.ids, host, &stack, true),
                _ => {}
            },
            PanelEvent::Tab(tab) => recipes::tab(&mut state.page, host, tab),
            PanelEvent::Action(index) => recipes::transfer(&state.page, host, index),
            PanelEvent::Back => {
                state.page = None;
                host.panel_recipes(ID, "", Vec::new(), 0, Vec::new());
                state.show_items(host);
            }
            _ => {}
        }
    }
}
