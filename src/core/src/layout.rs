//! Centered EMI Recipe Screen & BoM layout engine + hit testing.
//!
//! Ported directly from `RecipeScreen.java` and `RecipeTab.java`
//! (https://github.com/emilyploszaj/emi, MIT).

use crate::bom::BomReport;
use crate::model::{CategoryTab, ItemEntry, RecipeEntry, RecipeKind};

pub const MIN_WIDTH: f32 = 176.0;
pub const MAX_HEIGHT: f32 = 256.0;
pub const TAB_W: f32 = 24.0;
pub const TAB_H: f32 = 24.0;
pub const TAB_SELECTED_LIFT: f32 = 2.0;
pub const TAB_PAGE_SIZE: usize = 6; // (176 - 32) / 24
pub const RECIPE_PADDING: f32 = 10.0;
pub const SLOT_SIZE: f32 = 18.0;
pub const LARGE_SLOT_SIZE: f32 = 26.0;
pub const ACTION_BTN_SIZE: f32 = 12.0;

pub fn rect_contains(rect: [f32; 4], mx: f32, my: f32) -> bool {
    mx >= rect[0] && my >= rect[1] && mx < rect[0] + rect[2] && my < rect[1] + rect[3]
}

pub fn wrap_index(value: isize, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    value.rem_euclid(len as isize) as usize
}

/// Active view inside the centered EMI screen.
#[derive(Clone, Debug, PartialEq)]
pub enum RecipeScreenState {
    /// Standard EMI Recipe Screen (category tabs, paged recipes, workstations).
    Recipes {
        tabs: Vec<CategoryTab>,
        tab: usize,
        tab_page: usize,
        page: usize,
    },
    /// EMI Recipe Tree / Bill of Materials view for a specific recipe.
    Bom {
        recipe: RecipeEntry,
        batches: u32,
    },
}

impl RecipeScreenState {
    pub fn recipes(tabs: Vec<CategoryTab>) -> Option<Self> {
        if tabs.is_empty() {
            return None;
        }
        Some(Self::Recipes { tabs, tab: 0, tab_page: 0, page: 0 })
    }

    pub fn bom(recipe: RecipeEntry) -> Self {
        Self::Bom { recipe, batches: 1 }
    }

    /// Switch tab with wrapping (matching `RecipeScreen.setPage`), snapping `tab_page` when tab moves.
    pub fn set_tab(&mut self, next_tab: isize) {
        if let Self::Recipes { tabs, tab, tab_page, page } = self {
            if tabs.is_empty() {
                return;
            }
            *tab = wrap_index(next_tab, tabs.len());
            *tab_page = *tab / TAB_PAGE_SIZE;
            *page = 0;
        }
    }

    /// Switch tab page with wrapping.
    pub fn step_tab_page(&mut self, delta: isize) {
        if let Self::Recipes { tabs, tab_page, .. } = self {
            let pages = tabs.len().div_ceil(TAB_PAGE_SIZE).max(1);
            *tab_page = wrap_index(*tab_page as isize + delta, pages);
        }
    }

    /// Switch recipe page with wrapping (needs `page_count` for the current viewport height).
    pub fn step_page(&mut self, delta: isize, page_count: usize) {
        if let Self::Recipes { page, .. } = self {
            let count = page_count.max(1);
            *page = wrap_index(*page as isize + delta, count);
        }
    }

    /// Adjust BoM batch multiplier (`1..=64`).
    pub fn step_bom_batches(&mut self, delta: i32) {
        if let Self::Bom { batches, .. } = self {
            let next = (*batches as i32 + delta).clamp(1, 64) as u32;
            *batches = next;
        }
    }

    pub fn active_tab(&self) -> Option<&CategoryTab> {
        match self {
            Self::Recipes { tabs, tab, .. } => tabs.get(*tab),
            Self::Bom { .. } => None,
        }
    }
}

/// One visual tab along the top edge of the Recipe Screen.
#[derive(Clone, Debug, PartialEq)]
pub struct TabLayout {
    pub index: usize,
    pub rect: [f32; 4],
    pub icon_pos: [f32; 2],
    pub icon_id: String,
    pub selected: bool,
    pub title_key: String,
    pub title_fallback: String,
}

/// One slot inside a laid-out recipe.
#[derive(Clone, Debug, PartialEq)]
pub struct SlotLayout {
    pub rect: [f32; 4],
    pub item_pos: [f32; 2],
    pub is_output: bool,
    pub is_large: bool,
    /// Index into `recipe.input_slots()` if `!is_output` and non-empty.
    pub input_index: Option<usize>,
    pub stacks: Vec<ItemEntry>,
}

/// Arrow/flame/shapeless decorative widget inside a recipe block.
#[derive(Clone, Debug, PartialEq)]
pub enum DecorationLayout {
    Arrow { rect: [f32; 4], tooltip: Option<String> },
    Flame { rect: [f32; 4], infini_burn: bool },
    Shapeless { rect: [f32; 4] },
    BrewingArrow { rect: [f32; 4] },
    Text { pos: [f32; 2], text: String, color: u32 },
}

/// One recipe row laid out on the current page.
#[derive(Clone, Debug, PartialEq)]
pub struct RecipeBlockLayout {
    pub recipe_index: usize,
    pub recipe_id: String,
    pub rect: [f32; 4],
    pub slots: Vec<SlotLayout>,
    pub decorations: Vec<DecorationLayout>,
    pub fill_button: Option<[f32; 4]>,
    pub tree_button: Option<[f32; 4]>,
}

/// One workstation slot in the bottom workstation strip.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkstationLayout {
    pub rect: [f32; 4],
    pub item_pos: [f32; 2],
    pub item_id: String,
}

/// Laid-out BoM / Recipe Tree screen contents.
#[derive(Clone, Debug, PartialEq)]
pub struct BomLayout {
    pub back_button: [f32; 4],
    pub batch_minus: [f32; 4],
    pub batch_plus: [f32; 4],
    pub batch_label_pos: [f32; 2],
    pub batch_text: String,
    pub root_slot: [f32; 4],
    pub root_item: ItemEntry,
    pub raw_header_pos: [f32; 2],
    pub raw_slots: Vec<([f32; 4], ItemEntry)>,
    pub missing_header_pos: [f32; 2],
    pub missing_slots: Vec<([f32; 4], ItemEntry)>,
    pub missing_complete_pos: Option<[f32; 2]>,
    pub leftover_header_pos: Option<[f32; 2]>,
    pub leftover_slots: Vec<([f32; 4], ItemEntry)>,
}

/// Complete computed geometry for one frame of the centered EMI window.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenLayout {
    /// Main nine-slice panel body `[x, y, bg_width, bg_height]`.
    pub panel: [f32; 4],
    /// Outer bounding box including top tabs (for click hit-testing).
    pub outer: [f32; 4],
    /// Top category tabs (empty in BoM mode).
    pub tabs: Vec<TabLayout>,
    pub tab_prev: Option<[f32; 4]>,
    pub tab_next: Option<[f32; 4]>,
    /// Category title bar and prev/next category arrows.
    pub category_bar: [f32; 4],
    pub category_prev: Option<[f32; 4]>,
    pub category_next: Option<[f32; 4]>,
    pub category_title_key: String,
    pub category_title_fallback: String,
    /// Page bar and prev/next page arrows.
    pub page_bar: Option<[f32; 4]>,
    pub page_prev: Option<[f32; 4]>,
    pub page_next: Option<[f32; 4]>,
    pub page_index: usize,
    pub page_count: usize,
    /// Workstation strip along the bottom edge (matching EMI's default `BOTTOM` location).
    pub workstation_strip: Option<[f32; 4]>,
    pub workstations: Vec<WorkstationLayout>,
    /// Recipe blocks visible on the current page.
    pub recipes: Vec<RecipeBlockLayout>,
    /// BoM / Recipe Tree layout when in `Bom` mode.
    pub bom: Option<BomLayout>,
}

/// Bake recipe indices into pages that fit vertically in `recipe_space` (exact port of `RecipeTab.bakePages`).
pub fn bake_pages(recipes: &[RecipeEntry], recipe_space: f32) -> Vec<Vec<usize>> {
    let mut pages: Vec<Vec<usize>> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    let mut used = 0.0_f32;

    for (i, recipe) in recipes.iter().enumerate() {
        let rh = recipe.display_height();
        if !current.is_empty() && used + rh > recipe_space {
            pages.push(std::mem::take(&mut current));
            used = 0.0;
        }
        used += rh + RECIPE_PADDING;
        current.push(i);
    }
    if !current.is_empty() {
        pages.push(current);
    }
    pages
}

/// Compute the centered near-top window rectangle `[x, y, bg_width, bg_height]`.
///
/// Mirrors EMI's `RecipeScreen.init` / `setRecipePageWidth`:
/// - `bg_height = min(MAX_HEIGHT, screen_h - 52)`
/// - `bg_width = max(MIN_WIDTH, content_width)` rounded up to an even integer
/// - Horizontally centered on screen (never overlapping `right_panel_left` if provided)
/// - Vertically centered near the top so top tabs (`y - 24`) always sit cleanly inside the viewport
pub fn compute_window_rect(
    screen_w: f32,
    screen_h: f32,
    content_width: f32,
    right_panel_left: Option<f32>,
) -> [f32; 4] {
    let mut bg_w = MIN_WIDTH.max(content_width).ceil();
    if (bg_w as i32) & 1 == 1 {
        bg_w += 1.0;
    }
    let max_avail_w = right_panel_left.map_or(screen_w - 8.0, |rp| (rp - 8.0).max(MIN_WIDTH));
    bg_w = bg_w.min(max_avail_w.max(MIN_WIDTH));

    let bg_h = MAX_HEIGHT.min((screen_h - 52.0).max(120.0)).floor();

    let mut x = ((screen_w - bg_w) / 2.0).floor();
    if let Some(rp) = right_panel_left {
        if x + bg_w > rp - 4.0 {
            x = (rp - 4.0 - bg_w).max(4.0).floor();
        }
    }
    x = x.max(4.0);

    // Centered near the top: matches EMI's `(height - bg_h) / 2 + 1` at standard GUI scales
    // (270..360px) and stays cleanly near the top on taller viewports, always keeping y >= 28
    // so top tabs at `y - 24` have at least 4px headroom.
    let centered_y = ((screen_h - bg_h) / 2.0).floor() + 1.0;
    let top_cap = (screen_h * 0.16).floor().max(28.0);
    let y = centered_y.min(top_cap).max(28.0);

    [x, y, bg_w, bg_h]
}

/// Compute the full frame layout for `state`.
pub fn compute_layout(
    state: &RecipeScreenState,
    screen_w: f32,
    screen_h: f32,
    right_panel_left: Option<f32>,
    bom_report: Option<&BomReport>,
) -> ScreenLayout {
    match state {
        RecipeScreenState::Recipes { tabs, tab, tab_page, page } => {
            compute_recipes_layout(tabs, *tab, *tab_page, *page, screen_w, screen_h, right_panel_left)
        }
        RecipeScreenState::Bom { recipe, batches } => {
            compute_bom_layout(recipe, *batches, bom_report, screen_w, screen_h, right_panel_left)
        }
    }
}

fn compute_recipes_layout(
    tabs: &[CategoryTab],
    active_tab: usize,
    tab_page: usize,
    active_page: usize,
    screen_w: f32,
    screen_h: f32,
    right_panel_left: Option<f32>,
) -> ScreenLayout {
    let tab_idx = active_tab.min(tabs.len().saturating_sub(1));
    let current_tab = &tabs[tab_idx];

    // Extra 18px on the right for the `+` / `T` action column when recipes have buttons.
    let max_recipe_w = current_tab
        .recipes
        .iter()
        .map(|r| {
            let extra = if r.transferable || r.supports_tree { 18.0 } else { 0.0 };
            r.display_width() + extra
        })
        .fold(0.0_f32, f32::max);

    let panel = compute_window_rect(screen_w, screen_h, max_recipe_w + 16.0, right_panel_left);
    let [x, y, bg_w, bg_h] = panel;

    let button_off = ((bg_w - MIN_WIDTH) / 2.0).floor();
    let tab_extra = (((MIN_WIDTH - 32.0) as i32 % (TAB_W as i32)) / 2) as f32;
    let tab_off = button_off + tab_extra;

    // Top tabs (matching `RecipeScreen.java:171-179`).
    let tab_pages = tabs.len().div_ceil(TAB_PAGE_SIZE).max(1);
    let tp = tab_page.min(tab_pages - 1) * TAB_PAGE_SIZE;
    let mut tab_layouts = Vec::new();
    for (off, i) in (tp..tabs.len().min(tp + TAB_PAGE_SIZE)).enumerate() {
        let selected = i == tab_idx;
        let lift = if selected { TAB_SELECTED_LIFT } else { 0.0 };
        let tx = x + tab_off + off as f32 * TAB_W + 16.0;
        let ty = y - TAB_H - lift;
        let (title_key, title_fallback) = tabs[i].category.title_key_and_fallback();
        tab_layouts.push(TabLayout {
            index: i,
            rect: [tx, ty, TAB_W, 27.0 + lift],
            icon_pos: [tx + 4.0, ty + 4.0],
            icon_id: tabs[i].category.icon_id().to_owned(),
            selected,
            title_key: title_key.to_owned(),
            title_fallback,
        });
    }

    let (tab_prev, tab_next) = if tabs.len() > TAB_PAGE_SIZE {
        (
            Some([x + 2.0 + tab_off, y - 18.0, 12.0, 12.0]),
            Some([x + MIN_WIDTH - 14.0 + button_off - tab_extra, y - 18.0, 12.0, 12.0]),
        )
    } else {
        (None, None)
    };

    // Category header bar (`y + 5`) and page bar (`y + 19`).
    let category_bar = [x + 19.0 + button_off, y + 5.0, MIN_WIDTH - 38.0, 12.0];
    let (category_prev, category_next) = if tabs.len() > 1 {
        (
            Some([x + 5.0 + button_off, y + 5.0, 12.0, 12.0]),
            Some([x + MIN_WIDTH - 17.0 + button_off, y + 5.0, 12.0, 12.0]),
        )
    } else {
        (None, None)
    };

    let page_bar = [x + 19.0 + button_off, y + 19.0, MIN_WIDTH - 38.0, 12.0];

    // Workstations along the bottom edge (matching `EmiConfig.workstationLocation = BOTTOM`).
    let ws_ids = current_tab.category.workstations();
    let max_ws = ((bg_w - 18.0) / SLOT_SIZE).floor().max(0.0) as usize;
    let ws_count = ws_ids.len().min(max_ws);
    let mut workstations = Vec::new();
    let workstation_strip = if ws_count > 0 {
        let strip_y = y + bg_h - 23.0;
        for (k, id) in ws_ids.into_iter().take(ws_count).enumerate() {
            let wx = x + 5.0 + k as f32 * SLOT_SIZE;
            workstations.push(WorkstationLayout {
                rect: [wx, strip_y, SLOT_SIZE, SLOT_SIZE],
                item_pos: [wx + 1.0, strip_y + 1.0],
                item_id: id,
            });
        }
        Some([x + 4.0, strip_y - 1.0, ws_count as f32 * SLOT_SIZE + 2.0, SLOT_SIZE + 2.0])
    } else {
        None
    };

    // Bake pages inside vertical recipe space (`RecipeTab.getVerticalRecipeSpace`).
    let mut recipe_space = bg_h - 46.0;
    if workstation_strip.is_some() {
        recipe_space -= 23.0;
    }
    recipe_space = recipe_space.max(54.0);

    let pages = bake_pages(&current_tab.recipes, recipe_space);
    let page_count = pages.len().max(1);
    let page_index = active_page.min(page_count - 1);

    let (page_prev, page_next) = if page_count > 1 {
        (
            Some([x + 5.0 + button_off, y + 19.0, 12.0, 12.0]),
            Some([x + MIN_WIDTH - 17.0 + button_off, y + 19.0, 12.0, 12.0]),
        )
    } else {
        (None, None)
    };

    // Lay out recipes on the active page.
    let mut recipe_blocks = Vec::new();
    let inner_w = bg_w - 16.0;
    let mut ry = y + 37.0;
    if let Some(indices) = pages.get(page_index) {
        for &recipe_idx in indices {
            let recipe = &current_tab.recipes[recipe_idx];
            let block = layout_recipe_block(recipe_idx, recipe, x + 8.0, ry, inner_w);
            ry += recipe.display_height() + RECIPE_PADDING;
            recipe_blocks.push(block);
        }
    }

    let (title_key, title_fallback) = current_tab.category.title_key_and_fallback();
    let outer = [x, y - TAB_H - TAB_SELECTED_LIFT, bg_w, bg_h + TAB_H + TAB_SELECTED_LIFT];

    ScreenLayout {
        panel,
        outer,
        tabs: tab_layouts,
        tab_prev,
        tab_next,
        category_bar,
        category_prev,
        category_next,
        category_title_key: title_key.to_owned(),
        category_title_fallback: title_fallback,
        page_bar: Some(page_bar),
        page_prev,
        page_next,
        page_index,
        page_count,
        workstation_strip,
        workstations,
        recipes: recipe_blocks,
        bom: None,
    }
}

fn layout_recipe_block(
    recipe_index: usize,
    recipe: &RecipeEntry,
    area_x: f32,
    area_y: f32,
    inner_w: f32,
) -> RecipeBlockLayout {
    let has_actions = recipe.transferable || recipe.supports_tree;
    let content_w = recipe.display_width() + if has_actions { 16.0 } else { 0.0 };
    let ox = area_x + ((inner_w - content_w) / 2.0).floor().max(0.0);
    let oy = area_y;
    let rh = recipe.display_height();

    let mut slots = Vec::new();
    let mut decorations = Vec::new();
    let mut action_x = ox + recipe.display_width() + 4.0;
    let mut action_y = oy + ((rh - 26.0) / 2.0).floor().max(0.0);

    match &recipe.kind {
        RecipeKind::Crafting { slots: grid, output, shapeless, note } => {
            // Exact `EmiCraftingRecipe` geometry: 3x3 slots (0..54), arrow (60, 18), large output (92, 14).
            let mut input_counter = 0usize;
            for i in 0..9 {
                let sx = ox + (i % 3) as f32 * SLOT_SIZE;
                let sy = oy + (i / 3) as f32 * SLOT_SIZE;
                let has_items = !grid[i].is_empty();
                let input_index = if has_items {
                    let idx = input_counter;
                    input_counter += 1;
                    Some(idx)
                } else {
                    None
                };
                slots.push(SlotLayout {
                    rect: [sx, sy, SLOT_SIZE, SLOT_SIZE],
                    item_pos: [sx + 1.0, sy + 1.0],
                    is_output: false,
                    is_large: false,
                    input_index,
                    stacks: grid[i].clone(),
                });
            }
            decorations.push(DecorationLayout::Arrow {
                rect: [ox + 60.0, oy + 19.0, 24.0, 16.0],
                tooltip: None,
            });
            if *shapeless {
                decorations.push(DecorationLayout::Shapeless {
                    rect: [ox + 96.0, oy + 1.0, 10.0, 9.0],
                });
            }
            slots.push(SlotLayout {
                rect: [ox + 92.0, oy + 14.0, LARGE_SLOT_SIZE, LARGE_SLOT_SIZE],
                item_pos: [ox + 97.0, oy + 19.0],
                is_output: true,
                is_large: true,
                input_index: None,
                stacks: vec![output.clone()],
            });
            if !note.is_empty() {
                decorations.push(DecorationLayout::Text {
                    pos: [ox, oy + 56.0],
                    text: note.clone(),
                    color: 0xFF404040,
                });
            }
            action_x = ox + 122.0;
            action_y = oy + 14.0;
        }
        RecipeKind::Cooking { input, output, ticks, experience, infini_burn } => {
            // Exact `EmiCookingRecipe` geometry: input (0, 4), flame (2, 24), arrow (24, 5), XP (26, 28), output (56, 0).
            slots.push(SlotLayout {
                rect: [ox, oy + 4.0, SLOT_SIZE, SLOT_SIZE],
                item_pos: [ox + 1.0, oy + 5.0],
                is_output: false,
                is_large: false,
                input_index: Some(0),
                stacks: input.clone(),
            });
            decorations.push(DecorationLayout::Flame {
                rect: [ox + 2.0, oy + 24.0, 14.0, 14.0],
                infini_burn: *infini_burn,
            });
            let time_tip = ticks.map(|t| format!("{:.1}s", t as f32 / 20.0));
            decorations.push(DecorationLayout::Arrow {
                rect: [ox + 24.0, oy + 5.0, 24.0, 16.0],
                tooltip: time_tip,
            });
            if let Some(xp) = experience.filter(|v| *v > 0.0) {
                let xp_str = if (xp - xp.round()).abs() < 0.005 {
                    format!("{} XP", xp.round() as i32)
                } else {
                    format!("{xp:.2} XP")
                };
                decorations.push(DecorationLayout::Text {
                    pos: [ox + 24.0, oy + 28.0],
                    text: xp_str,
                    color: 0xFF404040,
                });
            }
            slots.push(SlotLayout {
                rect: [ox + 56.0, oy, LARGE_SLOT_SIZE, LARGE_SLOT_SIZE],
                item_pos: [ox + 61.0, oy + 5.0],
                is_output: true,
                is_large: true,
                input_index: None,
                stacks: vec![output.clone()],
            });
            action_x = ox + 86.0;
            action_y = oy + 6.0;
        }
        RecipeKind::Stonecutting { input, output } => {
            // Exact `EmiStonecuttingRecipe` geometry: input (0, 0), arrow (26, 1), output (58, 0).
            slots.push(SlotLayout {
                rect: [ox, oy, SLOT_SIZE, SLOT_SIZE],
                item_pos: [ox + 1.0, oy + 1.0],
                is_output: false,
                is_large: false,
                input_index: Some(0),
                stacks: input.clone(),
            });
            decorations.push(DecorationLayout::Arrow {
                rect: [ox + 26.0, oy + 1.0, 24.0, 16.0],
                tooltip: None,
            });
            slots.push(SlotLayout {
                rect: [ox + 58.0, oy, SLOT_SIZE, SLOT_SIZE],
                item_pos: [ox + 59.0, oy + 1.0],
                is_output: true,
                is_large: false,
                input_index: None,
                stacks: vec![output.clone()],
            });
            action_x = ox + 80.0;
            action_y = oy + 3.0;
        }
        RecipeKind::Smithing { template, base, addition, output, note } => {
            // Exact `EmiSmithingRecipe` geometry: 3 slots (0, 18, 36), arrow (62, 1), output (94, 0).
            let mut input_counter = 0usize;
            for (k, slot_stacks) in [template, base, addition].into_iter().enumerate() {
                let sx = ox + k as f32 * SLOT_SIZE;
                let input_index = if !slot_stacks.is_empty() {
                    let idx = input_counter;
                    input_counter += 1;
                    Some(idx)
                } else {
                    None
                };
                slots.push(SlotLayout {
                    rect: [sx, oy, SLOT_SIZE, SLOT_SIZE],
                    item_pos: [sx + 1.0, oy + 1.0],
                    is_output: false,
                    is_large: false,
                    input_index,
                    stacks: slot_stacks.clone(),
                });
            }
            decorations.push(DecorationLayout::Arrow {
                rect: [ox + 62.0, oy + 1.0, 24.0, 16.0],
                tooltip: None,
            });
            slots.push(SlotLayout {
                rect: [ox + 94.0, oy, SLOT_SIZE, SLOT_SIZE],
                item_pos: [ox + 95.0, oy + 1.0],
                is_output: true,
                is_large: false,
                input_index: None,
                stacks: vec![output.clone()],
            });
            if !note.is_empty() {
                decorations.push(DecorationLayout::Text {
                    pos: [ox, oy + 20.0],
                    text: note.clone(),
                    color: 0xFF404040,
                });
            }
            action_x = ox + 116.0;
            action_y = oy + 3.0;
        }
        RecipeKind::Brewing { bottle, reagent, output } => {
            // Bottle + Reagent -> Arrow -> Output potion.
            slots.push(SlotLayout {
                rect: [ox, oy + 9.0, SLOT_SIZE, SLOT_SIZE],
                item_pos: [ox + 1.0, oy + 10.0],
                is_output: false,
                is_large: false,
                input_index: Some(0),
                stacks: bottle.clone(),
            });
            slots.push(SlotLayout {
                rect: [ox + 22.0, oy + 9.0, SLOT_SIZE, SLOT_SIZE],
                item_pos: [ox + 23.0, oy + 10.0],
                is_output: false,
                is_large: false,
                input_index: Some(1),
                stacks: reagent.clone(),
            });
            decorations.push(DecorationLayout::BrewingArrow {
                rect: [ox + 44.0, oy + 10.0, 24.0, 16.0],
            });
            slots.push(SlotLayout {
                rect: [ox + 72.0, oy + 5.0, LARGE_SLOT_SIZE, LARGE_SLOT_SIZE],
                item_pos: [ox + 77.0, oy + 10.0],
                is_output: true,
                is_large: true,
                input_index: None,
                stacks: vec![output.clone()],
            });
            action_x = ox + 100.0;
            action_y = oy + 12.0;
        }
        RecipeKind::Generic { width, height, inputs, outputs, note } => {
            let w = (*width).clamp(1, 3);
            let h = (*height).clamp(1, 3);
            let mut input_counter = 0usize;
            for (i, slot_stacks) in inputs.iter().take(w * h).enumerate() {
                let sx = ox + (i % w) as f32 * SLOT_SIZE;
                let sy = oy + (i / w) as f32 * SLOT_SIZE;
                let input_index = if !slot_stacks.is_empty() {
                    let idx = input_counter;
                    input_counter += 1;
                    Some(idx)
                } else {
                    None
                };
                slots.push(SlotLayout {
                    rect: [sx, sy, SLOT_SIZE, SLOT_SIZE],
                    item_pos: [sx + 1.0, sy + 1.0],
                    is_output: false,
                    is_large: false,
                    input_index,
                    stacks: slot_stacks.clone(),
                });
            }
            let grid_w = w as f32 * SLOT_SIZE;
            let mid_y = oy + ((h as f32 * SLOT_SIZE - 16.0) / 2.0).floor().max(0.0);
            decorations.push(DecorationLayout::Arrow {
                rect: [ox + grid_w + 3.0, mid_y, 24.0, 16.0],
                tooltip: None,
            });
            let out_x = ox + grid_w + 30.0;
            let out_y = oy + ((h as f32 * SLOT_SIZE - SLOT_SIZE) / 2.0).floor().max(0.0);
            for (j, out) in outputs.iter().take(4).enumerate() {
                let sx = out_x + j as f32 * SLOT_SIZE;
                slots.push(SlotLayout {
                    rect: [sx, out_y, SLOT_SIZE, SLOT_SIZE],
                    item_pos: [sx + 1.0, out_y + 1.0],
                    is_output: true,
                    is_large: false,
                    input_index: None,
                    stacks: vec![out.clone()],
                });
            }
            if !note.is_empty() {
                decorations.push(DecorationLayout::Text {
                    pos: [ox, oy + h as f32 * SLOT_SIZE + 2.0],
                    text: note.clone(),
                    color: 0xFF404040,
                });
            }
        }
        RecipeKind::Tag { tag_name, members } => {
            decorations.push(DecorationLayout::Text {
                pos: [ox, oy + 1.0],
                text: format!("#{tag_name}"),
                color: 0xFF404040,
            });
            for (i, item) in members.iter().take(32).enumerate() {
                let sx = ox + (i % 8) as f32 * SLOT_SIZE;
                let sy = oy + 12.0 + (i / 8) as f32 * SLOT_SIZE;
                slots.push(SlotLayout {
                    rect: [sx, sy, SLOT_SIZE, SLOT_SIZE],
                    item_pos: [sx + 1.0, sy + 1.0],
                    is_output: false,
                    is_large: false,
                    input_index: None,
                    stacks: vec![item.clone()],
                });
            }
        }
    }

    let (fill_button, tree_button) = match (recipe.transferable, recipe.supports_tree) {
        (true, true) => (
            Some([action_x, action_y, ACTION_BTN_SIZE, ACTION_BTN_SIZE]),
            Some([action_x, action_y + ACTION_BTN_SIZE + 2.0, ACTION_BTN_SIZE, ACTION_BTN_SIZE]),
        ),
        (true, false) => (Some([action_x, action_y, ACTION_BTN_SIZE, ACTION_BTN_SIZE]), None),
        (false, true) => (None, Some([action_x, action_y, ACTION_BTN_SIZE, ACTION_BTN_SIZE])),
        (false, false) => (None, None),
    };

    RecipeBlockLayout {
        recipe_index,
        recipe_id: recipe.id.clone(),
        rect: [area_x, area_y, inner_w, rh],
        slots,
        decorations,
        fill_button,
        tree_button,
    }
}

fn compute_bom_layout(
    recipe: &RecipeEntry,
    batches: u32,
    bom_report: Option<&BomReport>,
    screen_w: f32,
    screen_h: f32,
    right_panel_left: Option<f32>,
) -> ScreenLayout {
    let panel = compute_window_rect(screen_w, screen_h, 196.0, right_panel_left);
    let [x, y, bg_w, bg_h] = panel;
    let inner_x = x + 8.0;
    let inner_w = bg_w - 16.0;
    let cols = ((inner_w / SLOT_SIZE).floor() as usize).max(1);

    let back_button = [x + 5.0, y + 5.0, 12.0, 12.0];
    let category_bar = [x + 19.0, y + 5.0, bg_w - 24.0, 12.0];

    let root_item = bom_report
        .map(|r| r.root.clone())
        .or_else(|| recipe.primary_output().cloned())
        .unwrap_or_else(|| ItemEntry::plain("minecraft:barrier"));
    let root_slot = [inner_x, y + 22.0, LARGE_SLOT_SIZE, LARGE_SLOT_SIZE];
    let batch_minus = [inner_x + 32.0, y + 29.0, 12.0, 12.0];
    let batch_plus = [inner_x + 74.0, y + 29.0, 12.0, 12.0];
    let batch_label_pos = [inner_x + 48.0, y + 31.0];
    let batch_text = format!("x{batches}");

    let mut cur_y = y + 54.0;
    let raw_header_pos = [inner_x, cur_y];
    cur_y += 11.0;

    let mut raw_slots = Vec::new();
    if let Some(report) = bom_report {
        for (i, (item, _)) in report.raw_costs.iter().take(cols * 3).enumerate() {
            let sx = inner_x + (i % cols) as f32 * SLOT_SIZE;
            let sy = cur_y + (i / cols) as f32 * SLOT_SIZE;
            raw_slots.push(([sx, sy, SLOT_SIZE, SLOT_SIZE], item.clone()));
        }
        let rows = report.raw_costs.len().min(cols * 3).div_ceil(cols).max(1);
        cur_y += rows as f32 * SLOT_SIZE + 8.0;
    } else {
        cur_y += SLOT_SIZE + 8.0;
    }

    let missing_header_pos = [inner_x, cur_y];
    cur_y += 11.0;

    let mut missing_slots = Vec::new();
    let mut missing_complete_pos = None;
    if let Some(report) = bom_report {
        if report.missing_costs.is_empty() {
            missing_complete_pos = Some([inner_x, cur_y + 2.0]);
            cur_y += 16.0;
        } else {
            for (i, (item, _)) in report.missing_costs.iter().take(cols * 3).enumerate() {
                let sx = inner_x + (i % cols) as f32 * SLOT_SIZE;
                let sy = cur_y + (i / cols) as f32 * SLOT_SIZE;
                missing_slots.push(([sx, sy, SLOT_SIZE, SLOT_SIZE], item.clone()));
            }
            let rows = report.missing_costs.len().min(cols * 3).div_ceil(cols).max(1);
            cur_y += rows as f32 * SLOT_SIZE + 8.0;
        }
    }

    let mut leftover_header_pos = None;
    let mut leftover_slots = Vec::new();
    if let Some(report) = bom_report {
        if !report.leftovers.is_empty() && cur_y + 29.0 <= y + bg_h - 4.0 {
            leftover_header_pos = Some([inner_x, cur_y]);
            cur_y += 11.0;
            for (i, (item, _)) in report.leftovers.iter().take(cols).enumerate() {
                let sx = inner_x + (i % cols) as f32 * SLOT_SIZE;
                leftover_slots.push(([sx, cur_y, SLOT_SIZE, SLOT_SIZE], item.clone()));
            }
        }
    }

    ScreenLayout {
        panel,
        outer: panel,
        tabs: Vec::new(),
        tab_prev: None,
        tab_next: None,
        category_bar,
        category_prev: None,
        category_next: None,
        category_title_key: "emi.bom.title".into(),
        category_title_fallback: "Recipe Tree".into(),
        page_bar: None,
        page_prev: None,
        page_next: None,
        page_index: 0,
        page_count: 1,
        workstation_strip: None,
        workstations: Vec::new(),
        recipes: Vec::new(),
        bom: Some(BomLayout {
            back_button,
            batch_minus,
            batch_plus,
            batch_label_pos,
            batch_text,
            root_slot,
            root_item,
            raw_header_pos,
            raw_slots,
            missing_header_pos,
            missing_slots,
            missing_complete_pos,
            leftover_header_pos,
            leftover_slots,
        }),
    }
}

/// Interactive target under the mouse pointer inside `ScreenLayout`.
#[derive(Clone, Debug, PartialEq)]
pub enum HitTarget {
    TabPrev,
    TabNext,
    Tab(usize),
    CategoryPrev,
    CategoryNext,
    CategoryHeader,
    PagePrev,
    PageNext,
    Workstation(String),
    RecipeSlot {
        recipe_index: usize,
        slot_index: usize,
        is_output: bool,
        stacks: Vec<ItemEntry>,
    },
    FillButton {
        recipe_index: usize,
        recipe_id: String,
    },
    TreeButton {
        recipe_index: usize,
    },
    DecorationTooltip(String),
    BomBack,
    BomBatchDelta(i32),
    BomItem(ItemEntry),
    /// Inside the panel frame, but not on a specific interactive widget (swallows click).
    PanelBody,
    /// Outside the entire EMI Recipe Screen (including its top tabs).
    Outside,
}

/// Hit-test `(mx, my)` against a computed `ScreenLayout`.
pub fn hit_test(layout: &ScreenLayout, mx: f32, my: f32) -> HitTarget {
    if let Some(r) = layout.tab_prev.filter(|r| rect_contains(*r, mx, my)) {
        let _ = r;
        return HitTarget::TabPrev;
    }
    if let Some(r) = layout.tab_next.filter(|r| rect_contains(*r, mx, my)) {
        let _ = r;
        return HitTarget::TabNext;
    }
    for tab in &layout.tabs {
        if rect_contains(tab.rect, mx, my) {
            return HitTarget::Tab(tab.index);
        }
    }

    if let Some(bom) = &layout.bom {
        if rect_contains(bom.back_button, mx, my) {
            return HitTarget::BomBack;
        }
        if rect_contains(bom.batch_minus, mx, my) {
            return HitTarget::BomBatchDelta(-1);
        }
        if rect_contains(bom.batch_plus, mx, my) {
            return HitTarget::BomBatchDelta(1);
        }
        if rect_contains(bom.root_slot, mx, my) {
            return HitTarget::BomItem(bom.root_item.clone());
        }
        for (rect, item) in bom.raw_slots.iter().chain(&bom.missing_slots).chain(&bom.leftover_slots) {
            if rect_contains(*rect, mx, my) {
                return HitTarget::BomItem(item.clone());
            }
        }
        return if rect_contains(layout.panel, mx, my) {
            HitTarget::PanelBody
        } else {
            HitTarget::Outside
        };
    }

    if layout.category_prev.is_some_and(|r| rect_contains(r, mx, my)) {
        return HitTarget::CategoryPrev;
    }
    if layout.category_next.is_some_and(|r| rect_contains(r, mx, my)) {
        return HitTarget::CategoryNext;
    }
    if rect_contains(layout.category_bar, mx, my) {
        return HitTarget::CategoryHeader;
    }
    if layout.page_prev.is_some_and(|r| rect_contains(r, mx, my)) {
        return HitTarget::PagePrev;
    }
    if layout.page_next.is_some_and(|r| rect_contains(r, mx, my)) {
        return HitTarget::PageNext;
    }
    for ws in &layout.workstations {
        if rect_contains(ws.rect, mx, my) {
            return HitTarget::Workstation(ws.item_id.clone());
        }
    }
    for block in &layout.recipes {
        if let Some(r) = block.fill_button.filter(|r| rect_contains(*r, mx, my)) {
            let _ = r;
            return HitTarget::FillButton {
                recipe_index: block.recipe_index,
                recipe_id: block.recipe_id.clone(),
            };
        }
        if let Some(r) = block.tree_button.filter(|r| rect_contains(*r, mx, my)) {
            let _ = r;
            return HitTarget::TreeButton { recipe_index: block.recipe_index };
        }
        for (slot_index, slot) in block.slots.iter().enumerate() {
            if !slot.stacks.is_empty() && rect_contains(slot.rect, mx, my) {
                return HitTarget::RecipeSlot {
                    recipe_index: block.recipe_index,
                    slot_index,
                    is_output: slot.is_output,
                    stacks: slot.stacks.clone(),
                };
            }
        }
        for dec in &block.decorations {
            if let DecorationLayout::Arrow { rect, tooltip: Some(tip) } = dec {
                if rect_contains(*rect, mx, my) {
                    return HitTarget::DecorationTooltip(tip.clone());
                }
            }
        }
    }

    if rect_contains(layout.panel, mx, my) {
        HitTarget::PanelBody
    } else {
        HitTarget::Outside
    }
}
