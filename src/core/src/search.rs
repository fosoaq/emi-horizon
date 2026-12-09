//! EMI-parity search query parser and matcher (ported from `EmiSearch.java`, MIT).
//!
//! Supported syntax:
//! - `word1 word2` — matches items containing all words in id or display name (case-insensitive)
//! - `@mod` — matches namespace or formatted mod name (`@minecraft`, `@create`)
//! - `#tag` — matches items belonging to a tag whose name contains `tag` (`#planks`, `#logs`)
//! - `-term` — negates any term (`pickaxe -wooden`, `-@minecraft`)
//! - `a | b` — logical OR between clauses (`diamond | emerald`)
//! - `"quoted phrase"` — matches an exact phrase containing spaces
//! - `*query` — filters to favorited items only

use crate::model::{format_mod_name, StackKey};

/// Searchable metadata for one item in the index.
#[derive(Clone, Debug)]
pub struct SearchItem {
    pub key: StackKey,
    pub id_lower: String,
    pub namespace_lower: String,
    pub mod_name_lower: String,
    pub name_lower: String,
    pub tags_lower: Vec<String>,
}

impl SearchItem {
    pub fn new(key: StackKey, display_name: &str, tags: &[String]) -> Self {
        let id_lower = key.id.to_lowercase();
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
        let tags_lower = tags.iter().map(|t| t.to_lowercase()).collect();
        Self { key, id_lower, namespace_lower, mod_name_lower, name_lower, tags_lower }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum TermKind {
    Default,
    Mod,
    Tag,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Term {
    kind: TermKind,
    negated: bool,
    text: String,
}

impl Term {
    fn matches(&self, item: &SearchItem) -> bool {
        let hit = if self.text.is_empty() {
            true
        } else {
            match self.kind {
                TermKind::Default => item.id_lower.contains(&self.text) || item.name_lower.contains(&self.text),
                TermKind::Mod => {
                    item.namespace_lower.contains(&self.text) || item.mod_name_lower.contains(&self.text)
                }
                TermKind::Tag => item.tags_lower.iter().any(|t| t.contains(&self.text)),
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
            } else {
                (TermKind::Default, after_neg)
            };
            let unquoted = strip_quotes(body).to_lowercase();
            if unquoted.is_empty() {
                continue;
            }
            current.push(Term { kind, negated, text: unquoted });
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
        if self.only_favorites && !is_favorite {
            return false;
        }
        if self.clauses.is_empty() {
            return true;
        }
        self.clauses.iter().any(|clause| clause.iter().all(|term| term.matches(item)))
    }
}

fn strip_quotes(s: &str) -> &str {
    s.strip_prefix('"').and_then(|inner| inner.strip_suffix('"')).unwrap_or(s)
}

fn tokenize(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        if in_quotes {
            cur.push(c);
            if c == '"' {
                in_quotes = false;
            }
            i += 1;
            continue;
        }
        match c {
            '"' => {
                cur.push(c);
                in_quotes = true;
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
