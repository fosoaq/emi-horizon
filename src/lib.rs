//! EMI for Horizon: an item and recipe viewer on the mod API's item panel.
//!
//! The ported behaviour follows EMI (https://github.com/emilyploszaj/emi, MIT): a searchable item list,
//! left click for the recipes that make a stack, right click for the recipes that use it.

mod recipes;

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::prelude::*;
use mod_api::{ClientHost, ClientTickPostEvent, Hooks, Identifier, ItemKey, PanelEvent, PanelStyle, Stack};

const ID: &str = "emi";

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
        let words: Vec<String> = self.query.to_lowercase().split_whitespace().map(str::to_owned).collect();
        self.shown = self
            .all
            .iter()
            .zip(&self.haystack)
            .filter(|(_, hay)| words.iter().all(|word| hay.contains(word.as_str())))
            .map(|(stack, _)| stack.clone())
            .collect();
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
        if state.all.is_empty() {
            return;
        }
        state.refilter();
        host.panel_style(ID, PanelStyle::Viewer);
        host.panel_items(ID, state.shown.clone());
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
