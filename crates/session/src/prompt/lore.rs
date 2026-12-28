use super::{
    ConservativeCounter, Role, TokenCounter,
    macros::{Context, draw},
};
use fancy_regex::{Regex, RegexBuilder};
use serde_json::Value;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone)]
pub struct LoreEntry {
    pub id: String,
    pub content: String,
    pub position: String,
    pub depth: Option<usize>,
    pub role: Role,
    pub order: i64,
    pub source_index: usize,
    pub ignore_budget: bool,
    pub outlet: Option<String>,
}

fn setting<'a>(entry: &'a Value, key: &str) -> &'a Value {
    let ext = &entry["extensions"];
    if let Some(v) = entry
        .get(key)
        .or_else(|| ext.get(key))
        .filter(|v| !v.is_null())
    {
        return v;
    }
    let mut parts = key.split('_');
    let mut camel = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            camel.push(first.to_ascii_uppercase());
        }
        camel.push_str(chars.as_str());
    }
    entry.get(&camel).unwrap_or(&ext[camel])
}

// The runtime keeps the original World Info archive intact.
pub(super) fn portable(book: &Value) -> std::borrow::Cow<'_, Value> {
    use std::borrow::Cow;
    let Some(map) = book["entries"].as_object() else {
        return Cow::Borrowed(book);
    };
    let mut data = book.clone();
    if data.get("includeNames").is_none() && data.get("include_names").is_none() {
        data["includeNames"] = Value::Bool(true);
    }
    let mut rows = map.iter().collect::<Vec<_>>();
    rows.sort_by_key(|(id, _)| id.parse::<u64>().unwrap_or(u64::MAX));
    data["entries"] = Value::Array(
        rows.into_iter()
            .map(|(id, e)| {
                let mut row = e.clone();
                if !row["extensions"].is_object() {
                    row["extensions"] = serde_json::json!({})
                }
                row["id"] = e
                    .get("uid")
                    .filter(|v| !v.is_null())
                    .cloned()
                    .unwrap_or_else(|| Value::String(id.clone()));
                row["keys"] = e["key"].clone();
                row["secondary_keys"] = e["keysecondary"].clone();
                row["insertion_order"] = e["order"].clone();
                row["enabled"] = Value::Bool(e["disable"] != true);
                row["extensions"]["position"] = e["position"].clone();
                row
            })
            .collect(),
    );
    Cow::Owned(data)
}

// JavaScript treats a second opening bracket as text without the v flag.
fn pattern_text(text: String) -> String {
    if !text.contains('[') {
        return text;
    }
    let mut chars = text.chars();
    let mut class = false;
    let mut out = String::with_capacity(text.len());
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                out.push(c);
                if let Some(c) = chars.next() {
                    out.push(c);
                }
                continue;
            }
            '[' if class => out.push('\\'),
            '[' => class = true,
            ']' => class = false,
            _ => {}
        }
        out.push(c);
    }
    out
}

// The reader applies card decorators to a working copy only.
fn decorated<'a>(book: &'a Value, ctx: &Context<'_>, count: usize) -> std::borrow::Cow<'a, Value> {
    use std::borrow::Cow;
    let Some(entries) = book["entries"].as_array() else {
        return Cow::Borrowed(book);
    };
    if !entries
        .iter()
        .any(|e| e["content"].as_str().is_some_and(|s| s.starts_with("@@")))
    {
        return Cow::Borrowed(book);
    }
    let mut result = book.clone();
    for (i, entry) in entries.iter().enumerate() {
        let mut text = entry["content"].as_str().unwrap_or_default();
        let row = &mut result["entries"][i];
        let mut force = false;
        let mut skip = false;
        while let Some(line) = text.strip_prefix("@@") {
            let (line, rest) = line.split_once('\n').unwrap_or((line, ""));
            let (name, arg) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
            let arg = arg.trim();
            let number = arg.parse::<usize>().ok();
            match name {
                "activate" => force = true,
                "dont_activate" => skip = true,
                "scan_depth" => row["scan_depth"] = serde_json::json!(number),
                "depth" | "reverse_depth" => {
                    if let Some(n) = number {
                        if !row["extensions"].is_object() {
                            row["extensions"] = serde_json::json!({});
                        }
                        row["extensions"]["position"] = 4.into();
                        row["depth"] = if name == "depth" {
                            n
                        } else {
                            count.saturating_sub(n)
                        }
                        .into();
                    }
                }
                "role" => {
                    row["role"] = match arg {
                        "assistant" => 2,
                        "user" => 1,
                        _ => 0,
                    }
                    .into()
                }
                "position" => row["position"] = arg.into(),
                "activate_only_after" => row["delay"] = serde_json::json!(number),
                "activate_only_every" => {
                    if let Some(n) = number.filter(|n| *n > 0) {
                        skip |= !ctx
                            .history
                            .iter()
                            .filter(|m| m.role == Role::Assistant)
                            .count()
                            .is_multiple_of(n);
                    }
                }
                "keep_activate_after_match" => row["sticky"] = u64::MAX.into(),
                "dont_activate_after_match" => row["cooldown"] = u64::MAX.into(),
                "additional_keys" | "exclude_keys" => {
                    let list = arg
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>();
                    let field = if name == "additional_keys" {
                        "required_keys"
                    } else {
                        "excluded_keys"
                    };
                    if !row[field].is_array() {
                        row[field] = Value::Array(vec![]);
                    }
                    row[field]
                        .as_array_mut()
                        .unwrap()
                        .push(serde_json::json!(list));
                }
                "is_greeting" => {
                    if let (Some(card), Some(first), Some(n)) =
                        (ctx.card, ctx.history.first(), number)
                    {
                        let greeting = if n == 0 {
                            card.text("first_mes")
                        } else {
                            card.data()["alternate_greetings"][n - 1]
                                .as_str()
                                .unwrap_or_default()
                        };
                        skip |= ctx.render(greeting, None) != first.text;
                    }
                }
                "ignore_on_max_context" => row["priority"] = i64::MIN.into(),
                "instruct_depth" | "reverse_instruct_depth" | "instruct_scan_depth" => {}
                _ => break,
            }
            text = rest;
        }
        if force {
            row["constant"] = true.into();
        } else if skip {
            row["enabled"] = false.into();
        }
        row["content"] = text.trim_start_matches(['\r', '\n']).into();
    }
    Cow::Owned(result)
}

fn keys(
    book: &Value,
    entry: &Value,
    field: &Value,
    ctx: &Context<'_>,
    native: bool,
) -> Option<Vec<Regex>> {
    let sensitive = setting(entry, "case_sensitive")
        .as_bool()
        .unwrap_or_else(|| setting(book, "case_sensitive") == true);
    let whole = setting(entry, "match_whole_words")
        .as_bool()
        .or_else(|| setting(book, "match_whole_words").as_bool())
        .unwrap_or(native);
    let regex = setting(entry, "use_regex") == true;
    let mut result = Vec::new();
    for key in field
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        if key.len() > 16_384 || result.len() >= 512 {
            return None;
        }
        let slash = key
            .strip_prefix('/')
            .and_then(|s| s.rsplit_once('/'))
            .filter(|(_, flags)| flags.chars().all(|c| c.is_ascii_alphabetic()));
        let (pattern, flags) = if let Some((pattern, flags)) = slash {
            if pattern.is_empty()
                || flags.len() > 8
                || flags.contains('u') && flags.contains('v')
                || flags
                    .char_indices()
                    .any(|(i, c)| !"dgimsuvy".contains(c) || flags[..i].contains(c))
            {
                return None;
            }
            (ctx.render(pattern, None), Some(flags))
        } else {
            let text = ctx.render(key, None);
            let pattern = if regex {
                text
            } else {
                let escaped = fancy_regex::escape(&text);
                if whole && !text.contains(char::is_whitespace) {
                    format!(r"(?<!\w){escaped}(?!\w)")
                } else {
                    escaped.into_owned()
                }
            };
            (pattern, None)
        };
        if pattern.is_empty() || pattern.len() > 16_384 {
            return None;
        }
        let pattern = if (regex || flags.is_some()) && !flags.is_some_and(|s| s.contains('v')) {
            pattern_text(pattern)
        } else {
            pattern
        };
        let pattern = if flags.is_some_and(|s| s.contains('y')) {
            format!(r"\A(?:{pattern})")
        } else {
            pattern
        };
        let mut builder = RegexBuilder::new(&pattern);
        builder
            .case_insensitive(flags.map_or(!sensitive, |f| f.contains('i')))
            .multi_line(flags.is_some_and(|f| f.contains('m')))
            .dot_matches_new_line(flags.is_some_and(|f| f.contains('s')))
            .backtrack_limit(50_000)
            .delegate_size_limit(512 * 1024)
            .delegate_dfa_size_limit(128 * 1024);
        result.push(builder.build().ok()?);
    }
    Some(result)
}

fn strings(value: &Value) -> impl Iterator<Item = &str> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}

fn allowed(e: &Value, ctx: &Context<'_>, trigger: &str) -> bool {
    let triggers = setting(e, "triggers");
    if strings(triggers).next().is_some()
        && !strings(triggers).any(|s| s.eq_ignore_ascii_case(trigger))
    {
        return false;
    }
    let filter = setting(e, "character_filter");
    let list = |key: &str, alt: &str| filter.get(key).unwrap_or_else(|| setting(e, alt));
    let names = list("names", "character_filter_names");
    let tags = list("tags", "character_filter_tags");
    let personas = &filter["personas"];
    let character = |n: &str| {
        n.trim_end_matches(".png").eq_ignore_ascii_case(ctx.name)
            || ctx
                .card
                .is_some_and(|c| c.name().eq_ignore_ascii_case(n) || c.id == n)
    };
    let tag = |t: &str| {
        ctx.card
            .is_some_and(|c| strings(&c.data()["tags"]).any(|s| s.eq_ignore_ascii_case(t)))
    };
    let person = |p: &str| p.eq_ignore_ascii_case(ctx.user);
    if filter["isExclude"] == true || setting(e, "character_filter_exclude") == true {
        return !strings(names).any(character)
            && !strings(tags).any(tag)
            && !strings(personas).any(person);
    }
    (strings(names).next().is_none() || strings(names).any(character))
        && strings(tags).all(tag)
        && (strings(personas).next().is_none() || strings(personas).any(person))
}

// Local word vectors keep prompt inspection and replay independent of a provider.
fn terms(text: &str) -> BTreeMap<String, f64> {
    let mut counts = BTreeMap::new();
    for word in text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .take(4096)
    {
        *counts.entry(word.to_lowercase()).or_insert(0.0_f64) += 1.0;
    }
    let norm = counts.values().map(|v| v * v).sum::<f64>().sqrt();
    for count in counts.values_mut() {
        *count /= norm;
    }
    counts
}

struct Rule<'a> {
    entry: &'a Value,
    index: usize,
    primary: Vec<Regex>,
    vector: BTreeMap<String, f64>,
    secondary: Vec<Regex>,
    conditions: Vec<(bool, Vec<Regex>)>,
    depth: usize,
    extra: String,
    level: usize,
    groups: Vec<&'a str>,
    order: i64,
    active_until: usize,
    blocked_until: usize,
}
impl Rule<'_> {
    fn score(&self, scan: &str, query: &BTreeMap<String, f64>) -> Option<usize> {
        let count = |keys: &[Regex]| {
            keys.iter()
                .try_fold(0, |n, k| {
                    k.is_match(scan).map(|matched| n + usize::from(matched))
                })
                .ok()
        };
        for (required, keys) in &self.conditions {
            if (count(keys)? > 0) != *required {
                return None;
            }
        }
        if self.entry["constant"] == true {
            return Some(0);
        }
        let mut n = count(&self.primary)?;
        if n == 0 {
            if self.vector.is_empty() {
                return None;
            }
            let score = self
                .vector
                .iter()
                .map(|(term, weight)| weight * query.get(term).copied().unwrap_or_default())
                .sum::<f64>();
            if score < 0.35 {
                return None;
            }
            n = 1;
        }
        if self.secondary.is_empty() {
            return Some(n);
        }
        let other = count(&self.secondary)?;
        let ok = match setting(self.entry, "selective_logic").as_u64().unwrap_or(0) {
            0 => other > 0,
            1 => other == 0,
            2 => other < self.secondary.len(),
            3 => other == self.secondary.len(),
            _ => false,
        };
        ok.then_some(n + other)
    }
    fn number(&self, key: &str, default: usize) -> usize {
        setting(self.entry, key)
            .as_u64()
            .map_or(default, |v| v as usize)
    }
    fn roll(&self, seed: &str) -> f64 {
        (draw(seed, self.index) as f64 + 1.0) / (u64::MAX as f64 + 1.0)
    }
    fn matched(
        &self,
        messages: &[String],
        recursion: &str,
        step: usize,
        seed: &str,
        wider: usize,
        query: &BTreeMap<String, f64>,
    ) -> Option<usize> {
        let e = self.entry;
        let turn = messages.len();
        if turn < self.number("delay", 0)
            || step < self.level
            || step > 0 && setting(e, "exclude_recursion") == true
        {
            return None;
        }
        if turn < self.active_until {
            return Some(usize::MAX);
        }
        if turn < self.blocked_until {
            return None;
        }
        let score = if e["constant"] == true && self.conditions.is_empty() {
            0
        } else {
            let mut scan = messages[turn.saturating_sub(self.depth.max(wider))..].join("\n");
            scan.push_str(&self.extra);
            scan.push_str(recursion);
            if scan.is_empty() && self.vector.is_empty() {
                return None;
            }
            self.score(&scan, query)?
        };
        if setting(e, "use_probability") != false
            && let Some(chance) = setting(e, "probability").as_f64()
            && self.roll(seed) * 100.0 > chance
        {
            return None;
        }
        Some(score)
    }
    fn output(&self, ctx: &Context<'_>) -> LoreEntry {
        let e = self.entry;
        let position = e["extensions"]["position"]
            .as_u64()
            .or_else(|| e["position"].as_u64());
        let name = match position {
            Some(0) => "before_char",
            Some(1) => "after_char",
            Some(2) => "before_note",
            Some(3) => "after_note",
            Some(5) => "before_examples",
            Some(6) => "after_examples",
            Some(7) => "outlet",
            _ => e["position"].as_str().unwrap_or("before_char"),
        };
        LoreEntry {
            id: match &e["id"] {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => self.index.to_string(),
            },
            content: ctx.render(e["content"].as_str().unwrap_or_default(), None),
            position: name.into(),
            depth: (position == Some(4)).then(|| self.number("depth", 4)),
            role: match setting(e, "role").as_u64() {
                Some(1) => Role::User,
                Some(2) => Role::Assistant,
                _ => Role::System,
            },
            order: self.order,
            source_index: self.index,
            ignore_budget: setting(e, "ignore_budget") == true,
            outlet: (position == Some(7)).then(|| {
                setting(e, "outlet_name")
                    .as_str()
                    .unwrap_or_default()
                    .trim()
                    .to_owned()
            }),
        }
    }
}

pub fn matching_lore(
    book: &Value,
    messages: &[String],
    character: &str,
    user: &str,
) -> Vec<LoreEntry> {
    let ctx = Context {
        name: character,
        user,
        ..Default::default()
    };
    scan(
        &portable(book),
        messages,
        &ctx,
        "normal",
        &ConservativeCounter,
        &mut Vec::new(),
    )
}

pub(super) fn scan(
    book: &Value,
    messages: &[String],
    ctx: &Context<'_>,
    trigger: &str,
    counter: &dyn TokenCounter,
    warnings: &mut Vec<String>,
) -> Vec<LoreEntry> {
    let decorated = decorated(book, ctx, messages.len());
    let book = decorated.as_ref();
    let raw_messages = messages;
    let named;
    let messages = if setting(book, "include_names") == true
        || book["entries"].as_array().is_some_and(|entries| {
            entries
                .iter()
                .any(|e| strings(&e["keys"]).any(|s| s.contains(r"\x01")))
        }) {
        named = messages
            .iter()
            .enumerate()
            .map(|(i, text)| {
                let name = match ctx.history.get(i).map(|m| &m.role) {
                    Some(Role::Assistant) => ctx.name,
                    Some(Role::System) => "System",
                    _ => ctx.user,
                };
                format!("\x01{name}: {text}")
            })
            .collect::<Vec<_>>();
        &named[..]
    } else {
        messages
    };
    let mut rules = Vec::new();
    let mut timed = false;
    let mut recursive = setting(book, "recursive_scanning") == true;
    let mut levels = BTreeSet::new();
    let mut compiled = 0usize;
    let mut extra_bytes = 0usize;
    'entries: for (index, e) in book["entries"].as_array().into_iter().flatten().enumerate() {
        if e["enabled"] == false
            || e["disable"] == true
            || e["content"].as_str().is_none_or(str::is_empty)
            || !allowed(e, ctx, trigger)
        {
            continue;
        }
        let native = e.get("key").is_some();
        let constant = e["constant"] == true;
        let primary = if constant {
            Some(vec![])
        } else {
            keys(book, e, &e["keys"], ctx, native)
        };
        let secondary =
            if constant || e["selective"] == false || (!native && e["selective"] != true) {
                Some(vec![])
            } else {
                keys(book, e, &e["secondary_keys"], ctx, native)
            };
        let (Some(primary), Some(secondary)) = (primary, secondary) else {
            warnings.push(format!("invalid_lore_regex:entries.{index}"));
            continue;
        };
        let mut conditions = Vec::new();
        for (key, required) in [("required_keys", true), ("excluded_keys", false)] {
            for list in e[key].as_array().into_iter().flatten() {
                let Some(group) = keys(book, e, list, ctx, native) else {
                    warnings.push(format!("invalid_lore_regex:entries.{index}"));
                    continue 'entries;
                };
                compiled += group.len();
                conditions.push((required, group));
            }
        }
        compiled += primary.len() + secondary.len();
        if compiled > 16_384 {
            warnings.push("lore_key_limit".into());
            break;
        }
        let mut extra = String::new();
        for (flag, field) in [
            ("match_persona_description", "persona"),
            ("match_character_description", "description"),
            ("match_character_personality", "personality"),
            ("match_character_depth_prompt", "chardepthprompt"),
            ("match_scenario", "scenario"),
            ("match_creator_notes", "creatornotes"),
        ] {
            if setting(e, flag) == true {
                extra.push('\n');
                extra.push_str(&ctx.render(&ctx.render(&format!("{{{{{field}}}}}"), None), None));
            }
        }
        extra_bytes += extra.len();
        if extra_bytes > rustytavern_core::card::MAX_INPUT_BYTES {
            warnings.push("lore_source_limit".into());
            break;
        }
        let delay = setting(e, "delay_until_recursion");
        let level = delay
            .as_u64()
            .map_or(usize::from(delay == true), |n| n as usize);
        if level > 0 {
            levels.insert(level);
        }
        recursive |= setting(e, "recursive") == true;
        timed |= ["sticky", "cooldown"]
            .iter()
            .any(|key| setting(e, key).as_u64().unwrap_or(0) > 0);
        rules.push(Rule {
            entry: e,
            index,
            primary,
            vector: if setting(e, "vectorized") == true {
                terms(e["content"].as_str().unwrap_or_default())
            } else {
                BTreeMap::new()
            },
            secondary,
            conditions,
            depth: setting(e, "scan_depth")
                .as_u64()
                .or_else(|| setting(book, "scan_depth").as_u64())
                .unwrap_or(10) as usize,
            extra,
            level,
            groups: setting(e, "group")
                .as_str()
                .unwrap_or_default()
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect(),
            order: e["insertion_order"].as_i64().unwrap_or(index as i64),
            active_until: 0,
            blocked_until: 0,
        });
    }
    if rules.is_empty() {
        return Vec::new();
    }
    let limit = setting(book, "max_recursion_steps")
        .as_u64()
        .filter(|v| *v > 0)
        .unwrap_or(64)
        .min(64) as usize;
    let first = if timed {
        1.min(messages.len())
    } else {
        messages.len()
    };
    let vectorized = rules.iter().any(|r| !r.vector.is_empty());
    let mut result = Vec::new();
    for turn in first..=messages.len() {
        let branch = &messages[..turn];
        let query = if vectorized {
            terms(&raw_messages[turn.saturating_sub(2)..turn].join(" "))
        } else {
            BTreeMap::new()
        };
        let seed = rustytavern_core::digest(
            format!("{turn}:{}", branch.last().map_or("", String::as_str)).as_bytes(),
        );
        let mut active = BTreeSet::new();
        let mut occupied = BTreeSet::new();
        let mut recursion = String::new();
        let mut level = 0;
        let mut wider = 0;
        let min = setting(book, "min_activations").as_u64().unwrap_or(0) as usize;
        let max = setting(book, "min_activations_depth_max")
            .as_u64()
            .filter(|n| *n > 0)
            .map_or(turn, |n| turn.min(n as usize));
        let mut output_bytes = 0usize;
        let mut budget = setting(book, "token_budget").as_u64().unwrap_or(u64::MAX) as usize;
        for _ in 0..limit {
            let mut matches = Vec::new();
            let mut scores = BTreeMap::new();
            for (i, rule) in rules.iter().enumerate() {
                if active.contains(&i) || rule.groups.iter().any(|g| occupied.contains(g)) {
                    continue;
                }
                if let Some(score) = rule.matched(branch, &recursion, level, &seed, wider, &query) {
                    let weight = rule.number("group_weight", 100);
                    let rank = if rule.groups.is_empty() {
                        0.0
                    } else if weight == 0 {
                        f64::INFINITY
                    } else {
                        -rule.roll(&format!("group:{seed}")).ln() / weight as f64
                    };
                    if setting(rule.entry, "use_group_scoring") == true {
                        for group in &rule.groups {
                            let best = scores.entry(*group).or_insert(0);
                            *best = score.max(*best);
                        }
                    }
                    matches.push((i, score, rank));
                }
            }
            matches.retain(|(i, n, _)| {
                rules[*i]
                    .groups
                    .iter()
                    .all(|g| scores.get(g).is_none_or(|s| s <= n))
            });
            matches.sort_by(|(i, _, a), (j, _, b)| {
                let priority = |r: &Rule<'_>| {
                    (
                        r.active_until > turn,
                        setting(r.entry, "group_override") == true,
                        if setting(r.entry, "group_override") == true {
                            r.order
                        } else {
                            0
                        },
                    )
                };
                priority(&rules[*j])
                    .cmp(&priority(&rules[*i]))
                    .then_with(|| a.total_cmp(b))
            });
            matches.retain(|(i, _, _)| {
                let groups = &rules[*i].groups;
                if groups.iter().any(|g| occupied.contains(g)) {
                    return false;
                }
                occupied.extend(groups.iter().copied());
                true
            });
            matches.sort_by_key(|(i, _, _)| {
                let r = &rules[*i];
                Reverse((
                    r.entry["constant"] == true,
                    r.entry["priority"].as_i64().unwrap_or(r.order),
                ))
            });
            let previous = recursion.len();
            for (i, _, _) in matches {
                let rule = &mut rules[i];
                let entry = rule.output(ctx);
                active.insert(i);
                if !entry.ignore_budget {
                    let units = counter.count(&entry.content);
                    if units > budget {
                        continue;
                    }
                    budget -= units;
                }
                output_bytes += entry.content.len();
                if output_bytes > rustytavern_core::card::MAX_JSON_BYTES {
                    warnings.push("lore_size_limit".into());
                    return result;
                }
                if rule.active_until <= turn {
                    rule.active_until = turn.saturating_add(rule.number("sticky", 1).max(1));
                    rule.blocked_until =
                        rule.active_until.saturating_add(rule.number("cooldown", 0));
                }
                if recursive
                    && setting(rule.entry, "prevent_recursion") != true
                    && recursion.len() + entry.content.len() < 1_048_576
                {
                    recursion.push('\n');
                    recursion.push_str(&entry.content);
                    for part in rule.entry["content"]
                        .as_str()
                        .unwrap_or_default()
                        .split("{{")
                        .skip(1)
                    {
                        if let Some((key, _)) = part.split_once("}}")
                            && let Some((name, arg)) = key.split_once(':')
                            && name.eq_ignore_ascii_case("hidden_key")
                        {
                            recursion.push('\n');
                            recursion.push_str(arg);
                        }
                    }
                }
                if turn == messages.len() {
                    result.push(entry);
                }
            }
            if active.len() < min && wider < max {
                wider = rules
                    .iter()
                    .map(|r| r.depth)
                    .min()
                    .unwrap_or(0)
                    .max(wider)
                    .saturating_add(1)
                    .min(max);
                continue;
            }
            if !recursive {
                break;
            }
            if recursion.len() > previous {
                level = level.max(1);
            } else if let Some(next) = levels.iter().find(|n| **n > level) {
                level = *next;
            } else {
                break;
            }
        }
    }
    result.sort_by_key(|e| (e.order, e.source_index));
    result
}
