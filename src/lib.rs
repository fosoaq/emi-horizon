//! EMI for Horizon: an item and recipe viewer on the mod API's item panel.

use std::sync::Mutex;

use mod_api::{ClientHost, ClientTickPostEvent, Hooks, PanelStyle, Stack};
use mod_api::prelude::*;

const ID: &str = "emi";

#[derive(Default)]
struct State {
    shown: bool,
}

#[derive(Default)]
struct Emi(Mutex<State>);

#[mod_api::horizon_mod]
impl Hooks for Emi {
    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        let mut state = self.0.lock().unwrap();
        if state.shown || host.local_player().is_none() {
            return;
        }
        let items: Vec<Stack> = host
            .item_keys()
            .into_iter()
            .map(|item| Stack { item, count: 1, components: String::new() })
            .collect();
        if items.is_empty() {
            return;
        }
        host.panel_style(ID, PanelStyle::Viewer);
        host.panel_items(ID, items);
        state.shown = true;
    }
}
