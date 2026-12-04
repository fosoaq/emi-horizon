//! EMI for Horizon: an item and recipe viewer on the mod API's item panel.
//!
//! The ported behaviour follows EMI (https://github.com/emilyploszaj/emi, MIT): a searchable item list,
//! left click for the recipes that make a stack, right click for the recipes that use it, `A` over a stack
//! to favourite it (favourites lead the list; a search starting with `*` lists only them).

mod recipes;

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::prelude::*;
use mod_api::{ClientHost, ConfigPath, ClientTickPostEvent, Hooks, Identifier, ItemKey, PanelEvent, PanelStyle, Stack};

const ID: &str = "emi";
const FAVORITES: &str = "favorites.txt";

#[derive(Default)]
struct State {
    /// Every item's id by key (the API gives no way back from a key to its name).
    ids: HashMap<ItemKey, String>,
    /// Every item, as the panel lists them; set once the world has them.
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

impl State {
    fn load(&mut self, host: &dyn ClientHost) {
        let mut ids = host.registry_entries("minecraft:item").unwrap_or_default();
        ids.sort_by_key(|id| id.to_string());
        self.ids.clear();
        self.all.clear();
        self.haystack.clear();
        for id in ids {
            let text = id.to_string();
            let Some(item) = host.item_key(&id) else { continue };
            self.haystack.push(format!("{} {}", text, name_of(host, &text)).to_lowercase());
            self.all.push(Stack { item, count: 1, components: String::new() });
            self.ids.insert(item, text);
        }
    }

    fn refilter(&mut self) {
        let only_favorites = self.query.starts_with('*');
        let text = self.query.trim_start_matches('*').to_lowercase();
        let words: Vec<&str> = text.split_whitespace().collect();
        let matches: Vec<(bool, &Stack)> = self
            .all
            .iter()
            .zip(&self.haystack)
            .filter(|(_, hay)| words.iter().all(|word| hay.contains(word)))
            .map(|(stack, _)| (self.favorites.contains(&stack.item), stack))
            .filter(|(favorite, _)| *favorite || !only_favorites)
            .collect();
        // Favourites first, each group in registry order.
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
}

#[mod_api::horizon_mod]
impl Hooks for Emi {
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
        state.refilter();
        host.panel_style(ID, PanelStyle::Viewer);
        host.panel_items(ID, state.shown.clone());
    }

    /// Ask the server to send this player every recipe type, so modded machines' recipes can be shown too
    /// (a client otherwise sees only vanilla's and the content mods' recipes).
    fn datapack_sync(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::DatapackSyncEvent<'_>) {
        *event.recipe_types = host.recipe_types().to_vec();
    }

    fn panel_event(&self, host: &mut dyn ClientHost, event: &mut mod_api::PanelEventEvent) {
        if event.mod_id != ID {
            return;
        }
        let mut state = self.0.lock().unwrap();
        match event.event.clone() {
            PanelEvent::Search(text) => {
                state.query = text;
                state.refilter();
                state.page = None;
                host.panel_recipes(ID, "", Vec::new(), 0, Vec::new());
                host.panel_items(ID, state.shown.clone());
            }
            PanelEvent::Clicked { index, right } => {
                if let Some(stack) = state.shown.get(index as usize).cloned() {
                    let state = &mut *state;
                    recipes::open(&mut state.page, &state.ids, host, &stack, right);
                }
            }
            PanelEvent::SlotClicked { stack, right, .. } => {
                let state = &mut *state;
                recipes::open(&mut state.page, &state.ids, host, &stack, right)
            }
            PanelEvent::Key { key, stack } if key == "key.keyboard.a" => {
                state.toggle_favorite(stack.item);
                state.save_favorites(host);
                if state.page.is_none() {
                    state.refilter();
                    host.panel_items(ID, state.shown.clone());
                }
            }
            PanelEvent::Tab(tab) => recipes::tab(&mut state.page, host, tab),
            PanelEvent::Action(index) => recipes::transfer(&state.page, host, index),
            PanelEvent::Back => {
                state.page = None;
                host.panel_recipes(ID, "", Vec::new(), 0, Vec::new());
            }
            _ => {}
        }
    }
}
