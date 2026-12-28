//! Client resource-pack reload listeners for EMI's 7 JSON plugin directories (`EmiData.java`,
//! `RecipeDefaultLoader.java`, `EmiTagExclusionsLoader.java`).

use std::sync::{Arc, Mutex};

use emi_core::data::EmiPackData;
use mod_api::{
    ClientReloadContext, ClientReloadListener, ClientReloadListeners, FileToIdConverter, Identifier, ReloadApply,
    ReloadResourceError,
};

#[derive(Default)]
pub struct PackDataStore {
    pub data: EmiPackData,
    pub generation: u64,
}

impl PackDataStore {
    pub fn snapshot(&self) -> (EmiPackData, u64) {
        (self.data.clone(), self.generation)
    }

    fn bump(&mut self) {
        self.generation = self.generation.wrapping_add(1).max(1);
    }
}

#[derive(Clone, Copy)]
enum PackKind {
    Aliases,
    IndexStacks,
    RecipeDefaults,
    TagExclusions,
    CategoryProperties,
    RecipeFilters,
    RecipeAdditions,
}

struct EmiJsonReloadListener {
    kind: PackKind,
    store: Arc<Mutex<PackDataStore>>,
}

impl ClientReloadListener for EmiJsonReloadListener {
    fn prepare(&self, context: &ClientReloadContext) -> Result<Box<dyn ReloadApply>, ReloadResourceError> {
        let mut parsed = EmiPackData::default();
        for id in context.list() {
            let Some(bytes) = context.read(id) else {
                continue;
            };
            let Ok(text) = std::str::from_utf8(bytes) else {
                continue;
            };
            let id_str = id.to_string();
            match self.kind {
                PackKind::Aliases => parsed.parse_aliases_json(text),
                PackKind::IndexStacks => parsed.parse_index_stacks_json(text),
                PackKind::RecipeDefaults => parsed.parse_recipe_defaults_json(text),
                PackKind::TagExclusions => parsed.parse_tag_exclusions_json(text),
                PackKind::CategoryProperties => parsed.parse_category_properties_json(text),
                PackKind::RecipeFilters => parsed.parse_recipe_filters_json(text),
                PackKind::RecipeAdditions => parsed.parse_recipe_addition_json(&id_str, text),
            }
        }
        let kind = self.kind;
        let store = Arc::clone(&self.store);
        Ok(<dyn ReloadApply>::new(move || {
            if let Ok(mut guard) = store.lock() {
                match kind {
                    PackKind::Aliases => guard.data.aliases = parsed.aliases,
                    PackKind::IndexStacks => guard.data.index_stacks = parsed.index_stacks,
                    PackKind::RecipeDefaults => guard.data.defaults = parsed.defaults,
                    PackKind::TagExclusions => guard.data.tag_exclusions = parsed.tag_exclusions,
                    PackKind::CategoryProperties => guard.data.category_properties = parsed.category_properties,
                    PackKind::RecipeFilters => guard.data.recipe_filters = parsed.recipe_filters,
                    PackKind::RecipeAdditions => guard.data.recipe_additions = parsed.recipe_additions,
                }
                guard.bump();
            }
        }))
    }
}

/// Register all 7 EMI JSON reload listeners on Horizon's client resource-pack reload pipeline.
pub fn register_reload_listeners(listeners: &mut dyn ClientReloadListeners, store: Arc<Mutex<PackDataStore>>) {
    let entries: &[(&str, &str, PackKind)] = &[
        ("emi:aliases", "emi/aliases", PackKind::Aliases),
        ("emi:index_stacks", "emi/index/stacks", PackKind::IndexStacks),
        ("emi:recipe_defaults", "emi/recipe/defaults", PackKind::RecipeDefaults),
        ("emi:tag_exclusions", "emi/tag/exclusions", PackKind::TagExclusions),
        ("emi:category_properties", "emi/category/properties", PackKind::CategoryProperties),
        ("emi:recipe_filters", "emi/recipe/filters", PackKind::RecipeFilters),
        ("emi:recipe_additions", "emi/recipe/additions", PackKind::RecipeAdditions),
    ];
    for &(id_str, folder, kind) in entries {
        if let (Ok(id), Ok(converter)) = (Identifier::parse(id_str), FileToIdConverter::json(folder)) {
            let listener: Arc<dyn ClientReloadListener> =
                Arc::new(EmiJsonReloadListener { kind, store: Arc::clone(&store) });
            let _ = listeners.add_listener(id, converter, listener);
        }
    }
}
