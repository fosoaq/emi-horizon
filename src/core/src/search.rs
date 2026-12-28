//! EMI-parity search query parser, matcher, regex engine, and search history
//! (ported from `EmiSearch.java` and `EmiSearchWidget.java`, https://github.com/emilyploszaj/emi, MIT).
//!
//! Supported syntax:
//! - `word1 word2` — matches name/id (plus tooltip/mod/tag when enabled in `SearchOptions`)
//! - `@mod` — matches namespace or formatted mod name (`@minecraft`, `@create`)
//! - `#tag` — matches items belonging to a tag whose name contains `tag` (`#planks`, `#logs`)
//! - `$tooltip` — matches tooltip lines, enchantments, or potion effects (`$sharpness`, `$swiftness`)
//! - `/regex/` — case-insensitive regex match on any field (`/^diamond_.*$/`, `@/^mine/`, `#/planks|logs/`)
//! - `-term` — negates any term (`pickaxe -wooden`, `-@minecraft`, `-$curse`)
//! - `a | b` — logical OR between AND-clauses (`diamond | emerald`)
//! - `"quoted phrase"` — matches an exact phrase containing spaces
//! - `*query` — filters to favorited items only

use crate::model::{StackKey, format_mod_name};

/// Default-search inclusion flags from `EmiConfig`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchOptions {
    pub search_tooltip_by_default: bool,
    pub search_mod_name_by_default: bool,
    pub search_tags_by_default: bool,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self { search_tooltip_by_default: true, search_mod_name_by_default: false, search_tags_by_default: false }
    }
}

/// Searchable metadata for one item in the index.
#[derive(Clone, Debug)]
pub struct SearchItem {
    pub key: StackKey,
    pub id_lower: String,
    pub path_lower: String,
    pub namespace_lower: String,
    pub mod_name_lower: String,
    pub name_lower: String,
    pub tooltip_lower: String,
    pub tags_lower: Vec<String>,
}

impl SearchItem {
    pub fn new(key: StackKey, display_name: &str, tags: &[String]) -> Self {
        Self::with_tooltip(key, display_name, "", tags)
    }

    pub fn with_tooltip(key: StackKey, display_name: &str, tooltip: &str, tags: &[String]) -> Self {
        let id_lower = key.id.to_lowercase();
        let path_lower = key.id.split_once(':').map_or(id_lower.as_str(), |(_, p)| p).to_lowercase();
        let namespace_lower = key.id.split(':').next().unwrap_or("minecraft").to_lowercase();
        let mod_name_lower = format_mod_name(&namespace_lower).to_lowercase();
        let effect = key
            .components
            .split("potion:\"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .unwrap_or_default()
            .to_lowercase();
        let name_lower = if effect.is_empty() {
            display_name.to_lowercase()
        } else {
            format!("{} {}", display_name.to_lowercase(), effect)
        };
        let mut tip = tooltip.to_lowercase();
        if !effect.is_empty() && !tip.contains(&effect) {
            if !tip.is_empty() {
                tip.push(' ');
            }
            tip.push_str(&effect);
        }
        if !key.components.is_empty() {
            let comps_lower = key.components.to_lowercase();
            if !tip.is_empty() {
                tip.push(' ');
            }
            tip.push_str(&comps_lower);
        }
        let tags_lower = tags.iter().map(|t| t.to_lowercase()).collect();
        Self { key, id_lower, path_lower, namespace_lower, mod_name_lower, name_lower, tooltip_lower: tip, tags_lower }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum TermKind {
    Default,
    Mod,
    Tag,
    Tooltip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Pattern {
    Substring(String),
    Regex(String),
}

impl Pattern {
    fn is_empty(&self) -> bool {
        match self {
            Self::Substring(s) | Self::Regex(s) => s.is_empty(),
        }
    }

    fn matches(&self, haystack: &str) -> bool {
        match self {
            Self::Substring(needle) => haystack.contains(needle.as_str()),
            Self::Regex(pat) => regex_search(pat, haystack),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Term {
    kind: TermKind,
    negated: bool,
    pattern: Pattern,
}

impl Term {
    fn matches(&self, item: &SearchItem, opts: SearchOptions) -> bool {
        let hit = if self.pattern.is_empty() {
            true
        } else {
            match self.kind {
                TermKind::Default => {
                    self.pattern.matches(&item.id_lower)
                        || self.pattern.matches(&item.path_lower)
                        || self.pattern.matches(&item.name_lower)
                        || (opts.search_tooltip_by_default && self.pattern.matches(&item.tooltip_lower))
                        || (opts.search_mod_name_by_default
                            && (self.pattern.matches(&item.namespace_lower)
                                || self.pattern.matches(&item.mod_name_lower)))
                        || (opts.search_tags_by_default && item.tags_lower.iter().any(|t| self.pattern.matches(t)))
                }
                TermKind::Mod => {
                    self.pattern.matches(&item.namespace_lower) || self.pattern.matches(&item.mod_name_lower)
                }
                TermKind::Tag => item.tags_lower.iter().any(|t| self.pattern.matches(t)),
                TermKind::Tooltip => self.pattern.matches(&item.tooltip_lower),
            }
        };
        if self.negated { !hit } else { hit }
    }
}

/// A compiled EMI search query: optional `*` favorites flag + OR of AND-clauses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchQuery {
    pub only_favorites: bool,
    clauses: Vec<Vec<Term>>,
}

impl SearchQuery {
    pub fn parse(raw: &str) -> Self {
        let trimmed = raw.trim();
        let (only_favorites, rest) = match trimmed.strip_prefix('*') {
            Some(after) => (true, after),
            None => (false, trimmed),
        };

        let tokens = tokenize(rest);
        let mut clauses: Vec<Vec<Term>> = Vec::new();
        let mut current: Vec<Term> = Vec::new();

        for tok in tokens {
            if tok == "|" {
                if !current.is_empty() {
                    clauses.push(std::mem::take(&mut current));
                }
                continue;
            }
            if tok == "&" {
                continue;
            }
            let (negated, after_neg) = match tok.strip_prefix('-') {
                Some(s) => (true, s),
                None => (false, tok.as_str()),
            };
            if after_neg.is_empty() {
                continue;
            }
            let (kind, body) = if let Some(s) = after_neg.strip_prefix('@') {
                (TermKind::Mod, s)
            } else if let Some(s) = after_neg.strip_prefix('#') {
                (TermKind::Tag, s)
            } else if let Some(s) = after_neg.strip_prefix('$') {
                (TermKind::Tooltip, s)
            } else {
                (TermKind::Default, after_neg)
            };

            let pattern = if let Some(inner) = body.strip_prefix('/').and_then(|s| s.strip_suffix('/')) {
                Pattern::Regex(inner.to_lowercase())
            } else {
                Pattern::Substring(strip_quotes(body).to_lowercase())
            };
            if pattern.is_empty() {
                continue;
            }
            current.push(Term { kind, negated, pattern });
        }
        if !current.is_empty() {
            clauses.push(current);
        }

        Self { only_favorites, clauses }
    }

    pub fn is_empty(&self) -> bool {
        !self.only_favorites && self.clauses.is_empty()
    }

    pub fn matches(&self, item: &SearchItem, is_favorite: bool) -> bool {
        self.matches_with_options(item, is_favorite, SearchOptions::default())
    }

    pub fn matches_with_options(&self, item: &SearchItem, is_favorite: bool, opts: SearchOptions) -> bool {
        if self.only_favorites && !is_favorite {
            return false;
        }
        if self.clauses.is_empty() {
            return true;
        }
        self.clauses.iter().any(|clause| clause.iter().all(|term| term.matches(item, opts)))
    }
}

/// Up/Down search query history matching `EmiSearchWidget` (up to 36 entries).
#[derive(Clone, Debug, Default)]
pub struct SearchHistory {
    entries: Vec<String>,
    cursor: Option<usize>,
    draft: String,
}

impl SearchHistory {
    const MAX_ENTRIES: usize = 36;

    pub fn push(&mut self, query: &str) {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            self.cursor = None;
            return;
        }
        if self.entries.last().is_some_and(|last| last == trimmed) {
            self.cursor = None;
            return;
        }
        self.entries.push(trimmed.to_owned());
        if self.entries.len() > Self::MAX_ENTRIES {
            self.entries.remove(0);
        }
        self.cursor = None;
    }

    /// Navigate older (`Up` arrow).
    pub fn up(&mut self, current: &str) -> Option<String> {
        if self.entries.is_empty() {
            return None;
        }
        let next = match self.cursor {
            None => {
                self.draft = current.to_owned();
                self.entries.len() - 1
            }
            Some(0) => 0,
            Some(i) => i - 1,
        };
        self.cursor = Some(next);
        self.entries.get(next).cloned()
    }

    /// Navigate newer (`Down` arrow).
    pub fn down(&mut self) -> Option<String> {
        let cur = self.cursor?;
        if cur + 1 >= self.entries.len() {
            self.cursor = None;
            Some(std::mem::take(&mut self.draft))
        } else {
            let next = cur + 1;
            self.cursor = Some(next);
            self.entries.get(next).cloned()
        }
    }

    pub fn reset_cursor(&mut self) {
        self.cursor = None;
    }
}

fn strip_quotes(s: &str) -> &str {
    s.strip_prefix('"').and_then(|inner| inner.strip_suffix('"')).unwrap_or(s)
}

fn tokenize(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut in_regex = false;
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        if in_quotes {
            cur.push(c);
            if c == '"' && (i == 0 || chars[i - 1] != '\\') {
                in_quotes = false;
            }
            i += 1;
            continue;
        }
        if in_regex {
            cur.push(c);
            if c == '/' && (i == 0 || chars[i - 1] != '\\') {
                in_regex = false;
            }
            i += 1;
            continue;
        }
        match c {
            '"' => {
                cur.push(c);
                in_quotes = true;
            }
            '/' => {
                cur.push(c);
                // Start regex mode if this '/' opens a regex token (alone or right after prefix).
                let is_open = cur == "/" || matches!(cur.as_str(), "-/" | "@/" | "#/" | "$/" | "-@/" | "-#/" | "-$/");
                if is_open {
                    in_regex = true;
                }
            }
            '|' | '&' => {
                if !cur.is_empty() {
                    tokens.push(std::mem::take(&mut cur));
                }
                tokens.push(c.to_string());
            }
            c if c.is_whitespace() => {
                if !cur.is_empty() {
                    tokens.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
        i += 1;
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

// ---- Zero-dependency lightweight regex matcher (supports ^, $, ., *, +, ?, [...], \d/\w/\s, |) ----

pub fn regex_search(pattern: &str, text: &str) -> bool {
    let text_chars: Vec<char> = text.chars().collect();
    for branch in split_top_level_alternation(pattern) {
        let (anchored_start, body) = match branch.strip_prefix('^') {
            Some(rest) => (true, rest),
            None => (false, branch),
        };
        let atoms = compile_atoms(body);
        let max_start = if anchored_start { 0 } else { text_chars.len() };
        for start in 0..=max_start {
            let mut budget = 4096usize;
            if match_atoms(&atoms, 0, &text_chars, start, &mut budget) {
                return true;
            }
        }
    }
    false
}

fn split_top_level_alternation(pat: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut last = 0usize;
    let mut in_class = false;
    let mut escaped = false;
    for (idx, c) in pat.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '\\' => escaped = true,
            '[' => in_class = true,
            ']' => in_class = false,
            '|' if !in_class => {
                parts.push(&pat[last..idx]);
                last = idx + 1;
            }
            _ => {}
        }
    }
    parts.push(&pat[last..]);
    parts
}

#[derive(Clone, Debug)]
enum AtomKind {
    Any,
    Literal(char),
    Digit,
    Word,
    Space,
    Class { negated: bool, ranges: Vec<(char, char)> },
    EndAnchor,
}

#[derive(Clone, Copy, Debug)]
enum Quant {
    One,
    ZeroOrOne,
    ZeroOrMore,
    OneOrMore,
}

#[derive(Clone, Debug)]
struct Atom {
    kind: AtomKind,
    quant: Quant,
}

fn compile_atoms(pat: &str) -> Vec<Atom> {
    let chars: Vec<char> = pat.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let kind = match chars[i] {
            '.' => {
                i += 1;
                AtomKind::Any
            }
            '$' => {
                i += 1;
                AtomKind::EndAnchor
            }
            '\\' => {
                i += 1;
                if i < chars.len() {
                    let c = chars[i];
                    i += 1;
                    match c {
                        'd' => AtomKind::Digit,
                        'w' => AtomKind::Word,
                        's' => AtomKind::Space,
                        other => AtomKind::Literal(other),
                    }
                } else {
                    AtomKind::Literal('\\')
                }
            }
            '[' => {
                i += 1;
                let negated = i < chars.len() && chars[i] == '^';
                if negated {
                    i += 1;
                }
                let mut ranges = Vec::new();
                while i < chars.len() && chars[i] != ']' {
                    let start = chars[i];
                    i += 1;
                    if i + 1 < chars.len() && chars[i] == '-' && chars[i + 1] != ']' {
                        let end = chars[i + 1];
                        i += 2;
                        ranges.push((start, end));
                    } else {
                        ranges.push((start, start));
                    }
                }
                if i < chars.len() && chars[i] == ']' {
                    i += 1;
                }
                AtomKind::Class { negated, ranges }
            }
            c => {
                i += 1;
                AtomKind::Literal(c)
            }
        };
        let quant = if !matches!(kind, AtomKind::EndAnchor) && i < chars.len() {
            match chars[i] {
                '*' => {
                    i += 1;
                    Quant::ZeroOrMore
                }
                '+' => {
                    i += 1;
                    Quant::OneOrMore
                }
                '?' => {
                    i += 1;
                    Quant::ZeroOrOne
                }
                _ => Quant::One,
            }
        } else {
            Quant::One
        };
        out.push(Atom { kind, quant });
    }
    out
}

fn atom_matches_char(kind: &AtomKind, c: char) -> bool {
    match kind {
        AtomKind::Any => true,
        AtomKind::Literal(expected) => c == *expected,
        AtomKind::Digit => c.is_ascii_digit(),
        AtomKind::Word => c.is_alphanumeric() || c == '_',
        AtomKind::Space => c.is_whitespace(),
        AtomKind::Class { negated, ranges } => {
            let hit = ranges.iter().any(|&(a, b)| c >= a && c <= b);
            if *negated { !hit } else { hit }
        }
        AtomKind::EndAnchor => false,
    }
}

fn match_atoms(atoms: &[Atom], ai: usize, text: &[char], ti: usize, budget: &mut usize) -> bool {
    if *budget == 0 {
        return false;
    }
    *budget -= 1;

    if ai >= atoms.len() {
        return true;
    }
    let atom = &atoms[ai];
    if matches!(atom.kind, AtomKind::EndAnchor) {
        return ti == text.len() && match_atoms(atoms, ai + 1, text, ti, budget);
    }
    match atom.quant {
        Quant::One => {
            ti < text.len()
                && atom_matches_char(&atom.kind, text[ti])
                && match_atoms(atoms, ai + 1, text, ti + 1, budget)
        }
        Quant::ZeroOrOne => {
            (ti < text.len()
                && atom_matches_char(&atom.kind, text[ti])
                && match_atoms(atoms, ai + 1, text, ti + 1, budget))
                || match_atoms(atoms, ai + 1, text, ti, budget)
        }
        Quant::ZeroOrMore => {
            let mut end = ti;
            while end < text.len() && atom_matches_char(&atom.kind, text[end]) {
                end += 1;
            }
            for pos in (ti..=end).rev() {
                if match_atoms(atoms, ai + 1, text, pos, budget) {
                    return true;
                }
            }
            false
        }
        Quant::OneOrMore => {
            if ti >= text.len() || !atom_matches_char(&atom.kind, text[ti]) {
                return false;
            }
            let mut end = ti + 1;
            while end < text.len() && atom_matches_char(&atom.kind, text[end]) {
                end += 1;
            }
            for pos in ((ti + 1)..=end).rev() {
                if match_atoms(atoms, ai + 1, text, pos, budget) {
                    return true;
                }
            }
            false
        }
    }
}
