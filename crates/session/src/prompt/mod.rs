mod contribution;
mod lore;
mod macros;
mod memory;
pub use memory::{MemoryPosition, MemorySettings};
pub mod phases;
mod preset;
pub use contribution::{Contribution, Retention, apply_contributions};
pub use lore::{LoreEntry, matching_lore};
pub use macros::{expand, greeting};
pub use preset::import_sillytavern;

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use rustytavern_core::card::{Card, WorldBook};
use rustytavern_core::{Error, Message, Persona, Result, Role, digest};

/// The `[prompt]` table of `config.toml` sets these options for new chats.
/// The limits count estimated UTF-8 bytes.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PromptOptions {
    pub context_limit: usize,
    pub output_limit: usize,
    pub protocol_margin: usize,
    pub lore_budget: usize,
    pub example_budget: usize,
    /// The maximum number of history messages in the prompt. The value 0 sets no count limit.
    /// A saved session without this field keeps its configuration hash.
    #[serde(skip_serializing_if = "is_zero")]
    pub history_limit: usize,
    /// The number of new messages between two memory updates. No value selects 20. The value 0 disables the message trigger in version 2.
    /// A saved session without this field keeps its configuration hash.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_interval: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory: Option<MemorySettings>,
    pub main_instruction: String,
    /// The post-history instruction goes after the chat. Other apps call it the jailbreak.
    pub post_history_instruction: String,
    /// Some providers move every system message to the start. The user role keeps this text after the chat.
    #[serde(skip_serializing_if = "is_system")]
    pub post_history_role: Role,
    pub note: String,
    /// The number of chat messages after the note. No value puts the note after the persona.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note_depth: Option<usize>,
    #[serde(skip_serializing_if = "is_system")]
    pub note_role: Role,
    /// The prefill starts the model reply as a final assistant message.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub prefill: String,
    /// The custom blocks go into the prompt in this order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<PromptBlock>,
}

/// A custom block adds the user's text to the prompt.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PromptBlock {
    pub name: String,
    pub text: String,
    #[serde(default = "system", skip_serializing_if = "is_system")]
    pub role: Role,
    #[serde(default)]
    pub position: BlockPosition,
    /// The number of chat messages after the block. Only the `depth` position uses it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub depth: usize,
    #[serde(default = "enabled", skip_serializing_if = "is_enabled")]
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BlockPosition {
    BeforeCharacter,
    AfterCharacter,
    #[default]
    BeforeHistory,
    AfterHistory,
    Depth,
}

impl Default for PromptOptions {
    fn default() -> Self {
        Self {
            context_limit: 131072,
            output_limit: 8192,
            protocol_margin: 128,
            lore_budget: 32768,
            example_budget: 8192,
            history_limit: 0,
            memory_interval: None,
            memory: None,
            main_instruction: "You act as {{char}}. You keep the character's identity and voice."
                .into(),
            post_history_instruction: String::new(),
            post_history_role: Role::System,
            note: String::new(),
            note_depth: None,
            note_role: Role::System,
            prefill: String::new(),
            blocks: Vec::new(),
        }
    }
}

impl PromptOptions {
    /// The method returns the message interval for memory updates.
    pub fn memory_interval(&self) -> usize {
        self.memory_interval.unwrap_or(20)
    }
}

fn is_zero(value: &usize) -> bool {
    *value == 0
}

fn system() -> Role {
    Role::System
}

fn is_system(role: &Role) -> bool {
    *role == Role::System
}

fn enabled() -> bool {
    true
}

fn is_enabled(value: &bool) -> bool {
    *value
}

pub trait TokenCounter: Send + Sync {
    fn count(&self, text: &str) -> usize;
    fn mode(&self) -> &str;
    fn message_overhead(&self) -> usize {
        4
    }
}

#[derive(Debug, Default)]
pub struct ConservativeCounter;
impl TokenCounter for ConservativeCounter {
    fn count(&self, text: &str) -> usize {
        text.len()
    }
    fn mode(&self) -> &str {
        "estimated_utf8_bytes"
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Section {
    pub id: String,
    pub role: Role,
    pub text: String,
    pub source: String,
    pub mandatory: bool,
    pub units: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Omission {
    pub id: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PromptPlan {
    pub profile: String,
    pub sections: Vec<Section>,
    pub lore_ids: Vec<String>,
    pub history_ids: Vec<String>,
    pub omissions: Vec<Omission>,
    pub warnings: Vec<String>,
    pub count_mode: String,
    pub input_units: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serialized_input_units: Option<usize>,
    pub output_reserve: usize,
    pub protocol_margin: usize,
    pub hash: String,
}

impl PromptPlan {
    fn groups(&self, source: &str) -> Vec<Vec<usize>> {
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for (i, section) in self
            .sections
            .iter()
            .enumerate()
            .filter(|(_, s)| s.source == source)
        {
            let new = groups.last().and_then(|g| g.last()).is_none_or(|previous| {
                let previous = &self.sections[*previous];
                match source {
                    "history" => section.role == Role::User,
                    "example" => {
                        section.id.rsplit_once(':').map(|v| v.0)
                            != previous.id.rsplit_once(':').map(|v| v.0)
                    }
                    _ => true,
                }
            });
            if new {
                groups.push(Vec::new());
            }
            groups.last_mut().expect("The group exists.").push(i);
        }
        groups
    }
    pub fn refresh(&mut self) -> Result<()> {
        let mut ids = BTreeSet::new();
        if self
            .sections
            .iter()
            .any(|s| s.id.is_empty() || !ids.insert(s.id.as_str()))
        {
            return Err(Error::new(
                "invalid_section_id",
                "The prompt section IDs are empty or duplicated.",
            ));
        }
        self.history_ids.retain(|id| {
            self.sections
                .iter()
                .any(|s| s.id == format!("history:{id}"))
        });
        self.lore_ids
            .retain(|id| self.sections.iter().any(|s| s.id == format!("lore:{id}")));
        self.input_units = self.sections.iter().map(|s| s.units).sum();
        self.serialized_input_units = None;
        self.hash = digest(&serde_json::to_vec(&self.sections)?);
        Ok(())
    }
    pub fn select_context(&mut self, options: &PromptOptions) -> Result<()> {
        self.refresh()?;
        if options.context_limit == 0 || options.output_limit == 0 {
            return Err(Error::new(
                "invalid_context_limit",
                "Context and output limits must be positive.",
            ));
        }
        let mut selected = self
            .sections
            .iter()
            .enumerate()
            .filter(|(_, s)| s.mandatory)
            .map(|(i, _)| i)
            .collect::<BTreeSet<_>>();
        for source in ["history", "example"] {
            for group in self.groups(source) {
                if group.iter().any(|i| selected.contains(i)) {
                    selected.extend(group);
                }
            }
        }
        let required = selected
            .iter()
            .map(|i| self.sections[*i].units)
            .sum::<usize>();
        let mut remaining = options
            .context_limit
            .checked_sub(options.output_limit)
            .and_then(|n| n.checked_sub(options.protocol_margin))
            .and_then(|n| n.checked_sub(required))
            .ok_or_else(|| {
                Error::new(
                    "mandatory_context_overflow",
                    "The required prompt exceeds the input budget.",
                )
            })?;
        for (i, section) in self.sections.iter().enumerate().filter(|(_, s)| {
            !s.mandatory && !matches!(s.source.as_str(), "lore" | "example" | "history")
        }) {
            if section.units <= remaining {
                selected.insert(i);
                remaining -= section.units;
            } else {
                self.omissions.push(Omission {
                    id: section.id.clone(),
                    reason: "contribution_budget".into(),
                });
            }
        }
        for (source, budget) in [
            ("lore", options.lore_budget),
            ("example", options.example_budget),
            ("history", usize::MAX),
        ] {
            let mut groups = self.groups(source);
            if source == "lore" {
                groups.sort_by_key(|g| {
                    self.lore_ids
                        .iter()
                        .position(|id| self.sections[g[0]].id == format!("lore:{id}"))
                        .unwrap_or(usize::MAX)
                });
            }
            if source == "history" {
                groups.reverse();
            }
            let mut used = 0usize;
            let mut full = false;
            for group in groups {
                if group.iter().all(|i| selected.contains(i)) {
                    continue;
                }
                let units = group.iter().map(|i| self.sections[*i].units).sum::<usize>();
                if !full && units <= remaining && units <= budget.saturating_sub(used) {
                    remaining -= units;
                    used += units;
                    selected.extend(group);
                } else {
                    full |= source == "history";
                    let first = &self.sections[group[0]];
                    let ids = if source == "example" {
                        vec![
                            first
                                .id
                                .rsplit_once(':')
                                .map_or(first.id.clone(), |(id, _)| id.into()),
                        ]
                    } else {
                        group
                            .iter()
                            .map(|i| {
                                self.sections[*i]
                                    .id
                                    .strip_prefix(&format!("{source}:"))
                                    .unwrap_or(&self.sections[*i].id)
                                    .to_owned()
                            })
                            .collect()
                    };
                    self.omissions.extend(ids.into_iter().map(|id| Omission {
                        id,
                        reason: format!("{source}_budget"),
                    }));
                }
            }
        }
        let mut index = 0;
        self.sections.retain(|_| {
            let keep = selected.contains(&index);
            index += 1;
            keep
        });
        self.refresh()
    }
    pub fn trim_optional(&mut self, reason: &str) -> Result<()> {
        let removable = |group: &Vec<usize>| group.iter().all(|i| !self.sections[*i].mandatory);
        let group = self
            .groups("history")
            .into_iter()
            .find(removable)
            .or_else(|| self.groups("example").into_iter().rev().find(removable))
            .or_else(|| self.groups("lore").into_iter().rev().find(removable))
            .or_else(|| {
                self.sections
                    .iter()
                    .rposition(|s| {
                        !s.mandatory && !matches!(s.source.as_str(), "history" | "example" | "lore")
                    })
                    .map(|i| vec![i])
            })
            .ok_or_else(|| {
                Error::new(
                    "mandatory_context_overflow",
                    "The required prompt exceeds the input budget.",
                )
            })?;
        self.omissions.extend(group.iter().map(|i| Omission {
            id: self.sections[*i].id.clone(),
            reason: reason.into(),
        }));
        for i in group.into_iter().rev() {
            self.sections.remove(i);
        }
        self.refresh()
    }
}

/// A profile receives immutable data and returns an inspectable plan.
pub trait PromptProfile: Send + Sync {
    fn id(&self) -> &str;
    fn draft(&self, input: &PromptInput<'_>) -> Result<PromptPlan>;
    fn draft_with_worldbooks(
        &self,
        input: &PromptInput<'_>,
        books: &[WorldBook],
    ) -> Result<PromptPlan> {
        if !books.is_empty() {
            return Err(Error::new(
                "unsupported_worldbook_profile",
                "The prompt profile cannot use standalone worldbooks.",
            ));
        }
        self.draft(input)
    }
    fn draft_for(
        &self,
        input: &PromptInput<'_>,
        books: &[WorldBook],
        _trigger: &str,
    ) -> Result<PromptPlan> {
        self.draft_with_worldbooks(input, books)
    }
    fn select_context(&self, plan: &mut PromptPlan, options: &PromptOptions) -> Result<()> {
        plan.select_context(options)
    }
    fn compile(&self, input: &PromptInput<'_>) -> Result<PromptPlan> {
        let mut plan = self.draft(input)?;
        self.select_context(&mut plan, input.options)?;
        Ok(plan)
    }
}

pub struct PromptInput<'a> {
    pub card: &'a Card,
    pub persona: &'a Persona,
    pub history: &'a [Message],
    pub message: &'a str,
    pub options: &'a PromptOptions,
    pub accept_reduced: bool,
    pub counter: &'a dyn TokenCounter,
}

pub struct CoreProfile;
impl PromptProfile for CoreProfile {
    fn id(&self) -> &str {
        "core-v1"
    }
    fn draft(&self, input: &PromptInput<'_>) -> Result<PromptPlan> {
        build_core(input, &[], "normal")
    }
    fn draft_with_worldbooks(
        &self,
        input: &PromptInput<'_>,
        books: &[WorldBook],
    ) -> Result<PromptPlan> {
        build_core(input, books, "normal")
    }
    fn draft_for(
        &self,
        input: &PromptInput<'_>,
        books: &[WorldBook],
        trigger: &str,
    ) -> Result<PromptPlan> {
        build_core(input, books, trigger)
    }
}

pub fn instruction(default: &str, override_text: &str, character: &str, user: &str) -> String {
    let base = expand(default, character, user, None);
    if override_text.is_empty() {
        base
    } else {
        expand(override_text, character, user, Some(&base))
    }
}

pub fn example_blocks(text: &str, character: &str, user: &str) -> Result<Vec<Vec<(Role, String)>>> {
    examples(
        text,
        &macros::Context {
            name: character,
            user,
            ..Default::default()
        },
    )
}
fn examples(text: &str, ctx: &macros::Context<'_>) -> Result<Vec<Vec<(Role, String)>>> {
    let character = ctx.name;
    let user = ctx.user;
    let mut blocks = Vec::new();
    let mut messages: Vec<(Role, String)> = Vec::new();
    for line in text.lines() {
        if line.trim().eq_ignore_ascii_case("<START>") {
            if !messages.is_empty() {
                blocks.push(std::mem::take(&mut messages));
            }
            continue;
        }
        let role_line = [
            ("{{char}}:", Role::Assistant),
            ("{{user}}:", Role::User),
            (&format!("{character}:"), Role::Assistant),
            (
                &format!("{}:", ctx.card.map_or(character, Card::name)),
                Role::Assistant,
            ),
            (&format!("{user}:"), Role::User),
        ]
        .into_iter()
        .find_map(|(prefix, role)| {
            line.get(..prefix.len())
                .filter(|s| s.eq_ignore_ascii_case(prefix))
                .map(|_| (role, line[prefix.len()..].trim_start().to_owned()))
        });
        if let Some((role, text)) = role_line {
            messages.push((role, ctx.render(&text, None)));
        } else if let Some((_, last)) = messages.last_mut() {
            last.push('\n');
            last.push_str(&ctx.render(line, None));
        } else if !line.trim().is_empty() {
            return Err(Error::new(
                "invalid_examples",
                "Each example requires a character or user speaker prefix.",
            ));
        }
    }
    if !messages.is_empty() {
        blocks.push(messages);
    }
    Ok(blocks)
}

pub fn compile(input: &PromptInput<'_>) -> Result<PromptPlan> {
    CoreProfile.compile(input)
}

fn build_core(input: &PromptInput<'_>, books: &[WorldBook], trigger: &str) -> Result<PromptPlan> {
    let PromptInput {
        card,
        persona,
        history,
        message,
        options,
        accept_reduced,
        counter,
    } = input;
    card.ensure_compatible(*accept_reduced)?;
    let name = card.nickname();
    let user = &persona.name;
    let mut ctx = macros::Context {
        name,
        user,
        card: Some(card),
        persona: &persona.description,
        history,
        message,
        ..Default::default()
    };
    let mut scan_messages = history.iter().map(|m| m.text.clone()).collect::<Vec<_>>();
    if matches!(trigger, "normal" | "regenerate" | "swipe") {
        scan_messages.push((*message).to_owned());
    }
    let mut warnings = rustytavern_core::card::compatibility(&card.document)
        .iter()
        .map(|d| format!("{}:{}", d.code, d.field))
        .collect::<Vec<_>>();
    let mut entries = lore::scan(
        &card.data()["character_book"],
        &scan_messages,
        &ctx,
        trigger,
        *counter,
        &mut warnings,
    );
    for book in books {
        book.validate()?;
        let document = book.document();
        let data = if document.get("spec").is_some() {
            &document["data"]
        } else {
            document
        };
        if data == &card.data()["character_book"] {
            continue;
        }
        let data = lore::portable(data);
        let diagnostics = rustytavern_core::card::compatibility(
            &serde_json::json!({"data":{"character_book":data,"extensions":data["extensions"]}}),
        );
        if !*accept_reduced
            && diagnostics
                .iter()
                .any(|d| d.severity == rustytavern_core::card::Severity::Unsupported)
        {
            return Err(Error::new(
                "unsupported_behavior",
                "The worldbook requires unsupported behavior. The session requires explicit acceptance of the reduced profile.",
            ));
        }
        warnings.extend(
            diagnostics
                .iter()
                .map(|d| format!("{}:{}:{}", book.id(), d.code, d.field)),
        );
        for mut entry in lore::scan(
            &data,
            &scan_messages,
            &ctx,
            trigger,
            *counter,
            &mut warnings,
        ) {
            entry.id = format!("{}:{}", book.id(), entry.id);
            entries.push(entry);
        }
    }
    entries.retain(|entry| {
        let Some(outlet) = &entry.outlet else {
            return true;
        };
        if !outlet.is_empty() {
            let text = ctx.outlets.entry(outlet.to_owned()).or_default();
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&entry.content);
        }
        false
    });
    let mut lore = Vec::new();
    let make = |id: &str, role: Role, text: String, source: &str, mandatory: bool| {
        let units = counter
            .count(&text)
            .saturating_add(counter.message_overhead());
        Section {
            id: id.to_owned(),
            role,
            text,
            source: source.to_owned(),
            mandatory,
            units,
        }
    };
    let mut sections = Vec::new();
    let main = ctx.instruction(&options.main_instruction, card.text("system_prompt"));
    if !main.is_empty() {
        sections.push(make("main", Role::System, main, "instruction", true));
    }
    for field in ["description", "personality", "scenario"] {
        let text = ctx.render(card.text(field), None);
        if !text.is_empty() {
            sections.push(make(field, Role::System, text, "character", true));
        }
    }
    sections.push(make(
        "persona",
        Role::System,
        format!("{}\n{}", persona.name, persona.description),
        "persona",
        true,
    ));
    let note = (!options.note.is_empty()).then(|| {
        make(
            "note",
            options.note_role.clone(),
            ctx.render(&options.note, None),
            "manual_note",
            true,
        )
    });
    let mut deep = Vec::new();
    let depth_prompt = &card.data()["extensions"]["depth_prompt"];
    if let Some(text) = depth_prompt["prompt"].as_str().filter(|s| !s.is_empty()) {
        let role = match depth_prompt["role"].as_str() {
            Some("assistant") => Role::Assistant,
            Some("user") => Role::User,
            _ => Role::System,
        };
        deep.push((
            depth_prompt["depth"].as_u64().unwrap_or(4) as usize,
            make(
                "character_note",
                role,
                ctx.render(text, None),
                "character",
                true,
            ),
        ));
    }
    match (note, options.note_depth) {
        (Some(note), Some(depth)) => deep.push((depth, note)),
        (Some(note), None) => sections.push(note),
        _ => {}
    }
    let mut blocks: [Vec<Section>; 4] = Default::default();
    for (i, block) in options.blocks.iter().enumerate().filter(|(_, b)| b.enabled) {
        let text = ctx.render(&block.text, None);
        let section = make(
            &format!("block:{i}"),
            block.role.clone(),
            text,
            "block",
            true,
        );
        match block.position {
            BlockPosition::BeforeCharacter => blocks[0].push(section),
            BlockPosition::AfterCharacter => blocks[1].push(section),
            BlockPosition::BeforeHistory => blocks[2].push(section),
            BlockPosition::AfterHistory => blocks[3].push(section),
            BlockPosition::Depth => deep.push((block.depth, section)),
        }
    }
    let [
        before_character,
        after_character,
        before_history,
        after_history,
    ] = blocks;
    let post = ctx.instruction(
        &options.post_history_instruction,
        card.text("post_history_instructions"),
    );
    if !post.is_empty() {
        sections.push(make(
            "post_history",
            options.post_history_role.clone(),
            post,
            "instruction",
            true,
        ));
    }
    let current = make(
        "current_user",
        Role::User,
        (*message).to_owned(),
        "current_user",
        true,
    );
    for entry in entries {
        let section = make(
            &format!("lore:{}", entry.id),
            entry.role.clone(),
            entry.content.clone(),
            if entry.ignore_budget {
                "lore_exempt"
            } else {
                "lore"
            },
            false,
        );
        lore.push((entry, section));
    }
    let mut example_sections = Vec::new();
    for (i, block) in examples(card.text("mes_example"), &ctx)?
        .into_iter()
        .enumerate()
    {
        let block_sections = block
            .into_iter()
            .enumerate()
            .map(|(j, (role, text))| {
                make(&format!("example:{i}:{j}"), role, text, "example", false)
            })
            .collect::<Vec<_>>();
        example_sections.extend(block_sections);
    }
    let lore_ids = lore.iter().map(|(entry, _)| entry.id.clone()).collect();
    let mut before = Vec::new();
    let mut after = Vec::new();
    let mut card_inserts = Vec::new();
    let mut above_note = Vec::new();
    let mut below_note = Vec::new();
    let mut above_examples = Vec::new();
    let mut below_examples = Vec::new();
    for (entry, section) in lore {
        if let Some(depth) = entry.depth {
            deep.push((depth, section));
        } else {
            match entry.position.as_str() {
                "after_char" => after.push(section),
                "after_desc" | "scenario" | "personality" => {
                    card_inserts.push((entry.position, section))
                }
                "before_note" => above_note.push(section),
                "after_note" => below_note.push(section),
                "before_examples" => above_examples.push(section),
                "after_examples" => below_examples.push(section),
                _ => before.push(section),
            }
        }
    }
    for (position, section) in card_inserts.into_iter().rev() {
        let field = if position == "after_desc" {
            "description"
        } else {
            &position
        };
        if let Some(i) = sections.iter().position(|s| s.id == field) {
            sections.insert(i + 1, section);
        }
    }
    let main_index = usize::from(sections.first().is_some_and(|s| s.id == "main"));
    sections.splice(main_index..main_index, before);
    let persona_index = sections
        .iter()
        .position(|s| s.id == "persona")
        .unwrap_or(sections.len());
    if let Some(depth) = options.note_depth {
        let index = deep
            .iter()
            .position(|(_, s)| s.id == "note")
            .unwrap_or(deep.len());
        deep.splice(index..index, above_note.into_iter().map(|s| (depth, s)));
        deep.extend(below_note.into_iter().map(|s| (depth, s)));
    } else {
        let at = persona_index + 1;
        let end = at + usize::from(sections.get(at).is_some_and(|s| s.id == "note"));
        sections.splice(end..end, below_note);
        sections.splice(at..at, above_note);
    }
    sections.splice(persona_index + 1..persona_index + 1, after);
    sections.splice(main_index..main_index, before_character);
    let post = sections
        .iter()
        .position(|s| s.id == "post_history")
        .map(|i| sections.remove(i));
    sections.extend(after_character);
    sections.extend(above_examples);
    sections.extend(example_sections);
    sections.extend(below_examples);
    sections.extend(before_history);
    let mut history_ids = Vec::new();
    let mut omissions = Vec::new();
    let skip = match options.history_limit {
        0 => 0,
        limit => history.len().saturating_sub(limit),
    };
    for node in &history[..skip] {
        omissions.push(Omission {
            id: node.id.clone(),
            reason: "history_limit".into(),
        });
    }
    let mut chat = Vec::new();
    for node in &history[skip..] {
        history_ids.push(node.id.clone());
        chat.push(make(
            &format!("history:{}", node.id),
            node.role.clone(),
            node.text.clone(),
            "history",
            false,
        ));
    }
    chat.push(current);
    // Depth 0 puts a section after the last chat message. A larger depth counts back from it.
    let count = chat.len();
    deep.sort_by_key(|(depth, _)| count - (*depth).min(count));
    let mut deep = deep.into_iter().peekable();
    for (i, section) in chat.into_iter().enumerate() {
        while let Some((_, inserted)) = deep.next_if(|(depth, _)| count - (*depth).min(count) == i)
        {
            sections.push(inserted);
        }
        sections.push(section);
    }
    sections.extend(deep.map(|(_, section)| section));
    sections.extend(after_history);
    if let Some(post) = post {
        sections.push(post);
    }
    if !options.prefill.is_empty() {
        let text = ctx.render(&options.prefill, None);
        sections.push(make("prefill", Role::Assistant, text, "instruction", true));
    }
    let input_units = sections.iter().map(|s| s.units).sum();
    let hash = digest(&serde_json::to_vec(&sections)?);
    Ok(PromptPlan {
        profile: "core-v1".into(),
        sections,
        lore_ids,
        history_ids,
        omissions,
        warnings,
        count_mode: counter.mode().to_owned(),
        input_units,
        serialized_input_units: None,
        output_reserve: options.output_limit,
        protocol_margin: options.protocol_margin,
        hash,
    })
}
