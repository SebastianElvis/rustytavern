use super::{Card, Message, Persona, Role};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Context<'a> {
    pub name: &'a str,
    pub user: &'a str,
    pub card: Option<&'a Card>,
    pub persona: &'a str,
    pub history: &'a [Message],
    pub message: &'a str,
    pub outlets: BTreeMap<String, String>,
}

// The same input must produce the same result during inspection and replay.
pub(super) fn draw(seed: &str, index: usize) -> u64 {
    let hash = rustytavern_core::digest(format!("{index}:{seed}").as_bytes());
    u64::from_str_radix(&hash[..16], 16).unwrap()
}

pub fn expand(template: &str, character: &str, user: &str, original: Option<&str>) -> String {
    Context {
        name: character,
        user,
        ..Default::default()
    }
    .render(template, original)
}

pub fn greeting(text: &str, card: &Card, persona: &Persona) -> String {
    Context {
        name: card.nickname(),
        user: &persona.name,
        card: Some(card),
        persona: &persona.description,
        ..Default::default()
    }
    .render(text, None)
}

impl Context<'_> {
    pub fn render(&self, template: &str, original: Option<&str>) -> String {
        let mut output = String::new();
        let mut rest = template;
        let field = |key: &str| self.card.map_or("", |c| c.text(key));
        while let Some((prefix, tail)) = rest.split_once("{{") {
            let Some(end) = rustytavern_core::card::macro_end(tail) else {
                break;
            };
            let raw = &tail[..end];
            rest = &tail[end + 2..];
            if let Some(text) = prefix.strip_suffix('\\') {
                output.push_str(text);
                output.push_str("{{");
                output.push_str(&tail[..raw.len() + 2]);
                continue;
            }
            output.push_str(prefix);
            let key = raw.trim();
            let (name, args) = key
                .split_once([':', ' '])
                .map_or((key, ""), |(name, args)| {
                    (name, args.strip_prefix(':').unwrap_or(args))
                });
            let name = name.trim().to_ascii_lowercase();
            let rendered;
            let args = if args.contains("{{")
                && matches!(
                    name.as_str(),
                    "random" | "pick" | "reverse" | "roll" | "outlet" | "space" | "newline"
                ) {
                rendered = self.render(args, original);
                rendered.as_str()
            } else {
                args
            };
            if output.len().saturating_add(args.len()) > rustytavern_core::card::MAX_JSON_BYTES {
                return template.to_owned();
            }
            let value = match name.as_str() {
                "char" | "charname" | "char_name" | "group" | "groupnotmuted"
                | "charifnotgroup" => self.name,
                "user" | "user_name" => self.user,
                "original" if original.is_some() => original.unwrap_or_default(),
                "description" | "personality" | "scenario" => field(&name),
                "creatornotes" => field("creator_notes"),
                "persona" => self.persona,
                "mesexamples" | "mesexamplesraw" => field("mes_example"),
                "charprompt" => field("system_prompt"),
                "charjailbreak" => field("post_history_instructions"),
                "chardepthprompt" => self
                    .card
                    .and_then(|c| c.data()["extensions"]["depth_prompt"]["prompt"].as_str())
                    .unwrap_or_default(),
                "input" | "lastusermessage" => self.message,
                "lastmessage" => self.history.last().map_or("", |m| &m.text),
                "lastcharmessage" => self
                    .history
                    .iter()
                    .rev()
                    .find(|m| m.role == Role::Assistant)
                    .map_or("", |m| &m.text),
                "lastmessageid" => {
                    output.push_str(&self.history.len().saturating_sub(1).to_string());
                    continue;
                }
                "version" => env!("CARGO_PKG_VERSION"),
                "newline" | "space" => {
                    let repeat = args.trim().parse::<usize>().unwrap_or(1).min(1024);
                    output.extend(std::iter::repeat_n(
                        if name == "space" { ' ' } else { '\n' },
                        repeat,
                    ));
                    continue;
                }
                "noop" | "comment" | "hidden_key" => "",
                "reverse" => {
                    output.extend(args.chars().rev());
                    continue;
                }
                "trim" => {
                    output.truncate(output.trim_end().len());
                    rest = rest.trim_start();
                    continue;
                }
                "outlet" => self.outlets.get(args.trim()).map_or("", String::as_str),
                "random" | "pick" if !args.is_empty() => {
                    let args = args.replace("\\,", "\u{0}");
                    let choices: Vec<_> = args
                        .split(if args.contains("::") { "::" } else { "," })
                        .collect();
                    let index = if name == "pick" { 0 } else { rest.len() };
                    let n = draw(&format!("{}:{}:{args}", self.name, self.message), index) as usize
                        % choices.len();
                    output.push_str(&choices[n].trim().replace('\0', ","));
                    continue;
                }
                "roll" => {
                    let (dice, offset) =
                        args.trim().find(['+', '-']).map_or((args.trim(), 0), |i| {
                            let (dice, delta) = args.trim().split_at(i);
                            (dice.trim(), delta.parse::<i32>().unwrap_or(0))
                        });
                    let (count, sides) = dice.split_once(['d', 'D']).unwrap_or(("1", dice));
                    let count = if count.is_empty() {
                        1
                    } else {
                        count.parse::<usize>().unwrap_or(0)
                    };
                    if let Ok(sides @ 1..=1_000_000) = sides.parse::<u64>()
                        && (1..=100).contains(&count)
                    {
                        let sum: u64 = (0..count)
                            .map(|i| draw(self.message, rest.len() + i) % sides + 1)
                            .sum();
                        output.push_str(&(sum as i64 + i64::from(offset)).to_string());
                        continue;
                    }
                    output.push_str("{{");
                    &tail[..raw.len() + 2]
                }
                _ if key.starts_with("//") => "",
                _ => {
                    output.push_str("{{");
                    &tail[..raw.len() + 2]
                }
            };
            if output.len().saturating_add(value.len()) > rustytavern_core::card::MAX_JSON_BYTES {
                return template.to_owned();
            }
            output.push_str(value);
        }
        output.push_str(rest);
        output
    }

    pub fn instruction(&self, default: &str, override_text: &str) -> String {
        let base = self.render(default, None);
        if override_text.is_empty() {
            base
        } else {
            self.render(override_text, Some(&base))
        }
    }
}
