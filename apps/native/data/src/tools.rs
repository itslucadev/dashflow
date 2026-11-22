//! Independent local modules. Each request carries the current configuration.
use super::{
    catalog_value, characters::Characters, files::Files, local, notes, permissions, reply, system,
    text,
};
use exact_runner::{DataError, Value};
#[derive(Default)]
pub struct Tools {
    files: Files,
    characters: Characters,
    settings: system::Settings,
}
struct Config {
    enabled: [bool; 5],
    roots: String,
    exclusions: String,
    editor: String,
    notes: String,
    emoji_alias: String,
}
impl Config {
    fn read(v: &Value) -> Result<Self, DataError> {
        let Value::Record(f) = v else {
            return Err(DataError::BadArguments(
                "Missing tool configuration.".into(),
            ));
        };
        let mut enabled = [false; 5];
        for (i, flag) in enabled.iter_mut().enumerate() {
            let Some(Value::Bool(b)) = f.get(i) else {
                return Err(DataError::BadArguments("Invalid module flag.".into()));
            };
            *flag = *b;
        }
        Ok(Self {
            enabled,
            roots: text(f, 5)?.into(),
            exclusions: text(f, 6)?.into(),
            editor: text(f, 7)?.into(),
            notes: text(f, 8)?.into(),
            emoji_alias: text(f, 9)?.into(),
        })
    }
    fn permits(&self, mode: &str) -> bool {
        match mode {
            "files" => self.enabled[0],
            "notes" => self.enabled[1],
            "characters" => self.enabled[2],
            "system-settings" => self.enabled[3],
            "system-actions" => self.enabled[4],
            _ => false,
        }
    }
}
fn number(args: &[Value], i: usize) -> f64 {
    match args.get(i) {
        Some(Value::Number(n)) if n.is_finite() => *n,
        _ => 0.0,
    }
}
impl Tools {
    pub fn commands(&mut self, query: &str, config: &Value) -> Result<Vec<Value>, DataError> {
        let c = Config::read(config)?;
        if !c.enabled[0] {
            self.files.stop();
        }
        let mut entries: Vec<Value> = [
            ("files", "Search Files", "folder", 0),
            ("notes", "Notes", "note.text", 1),
            ("characters", "Search Emoji & Symbols", "face.smiling", 2),
            ("system-settings", "System Settings", "gearshape", 3),
            ("system-actions", "System Actions", "bolt", 4),
        ]
        .iter()
        .filter(|(_, title, _, i)| {
            c.enabled[*i]
                && (local::matches(title, query)
                    || (*i == 2
                        && !c.emoji_alias.trim().is_empty()
                        && local::matches(&c.emoji_alias, query)))
        })
        .map(|(id, title, icon, _)| {
            local::entry(
                &format!("tool:{id}"),
                title,
                "Command",
                &format!("symbol:sf/{icon}"),
                "",
            )
        })
        .collect();
        if !query.trim().is_empty() {
            if c.enabled[3] {
                entries.extend(self.settings.search(query));
            }
            if c.enabled[4] {
                entries.extend(system::actions(query));
            }
            if c.enabled[1]
                && let Value::Record(fields) = notes::list(&c.notes, query)
                && let Some(Value::List(notes)) = fields.first()
            {
                entries.extend(notes.iter().take(25).cloned());
            }
        }
        Ok(entries)
    }
    pub fn answer(
        &mut self,
        source: &str,
        args: &[Value],
        native: &mut super::macos::Desktop,
    ) -> Result<Option<Value>, DataError> {
        if source == "characterColumns" {
            return Ok(Some(super::characters::column_options()));
        }
        if source == "permissionStatus" {
            return Ok(Some(permissions::status()));
        }
        if source == "openPermission" {
            return Ok(Some(reply(permissions::open(text(args, 0)?))));
        }
        if source == "toolConfiguration" {
            let c =
                Config::read(args.first().ok_or_else(|| {
                    DataError::BadArguments("Missing tool configuration.".into())
                })?)?;
            if !c.enabled[0] {
                self.files.stop();
            }
            return Ok(Some(reply(Ok(()))));
        }
        if ![
            "toolCatalog",
            "toolAction",
            "loadNote",
            "createNote",
            "saveNote",
            "deleteNote",
            "characterCatalog",
            "pinCharacter",
            "moveCharacterPin",
            "copyCharacter",
            "pasteCharacter",
            "pasteCharacterInPlace",
        ]
        .contains(&source)
        {
            return Ok(None);
        }
        let c = Config::read(
            args.first()
                .ok_or_else(|| DataError::BadArguments("Missing tool configuration.".into()))?,
        )?;
        if !c.enabled[0] {
            self.files.stop();
        }
        let mode = if source.starts_with("tool") {
            text(args, 1)?
        } else if source.ends_with("Note") {
            "notes"
        } else {
            "characters"
        };
        if !c.permits(mode) {
            return Err(DataError::Unavailable(
                "This module is disabled in Settings.".into(),
            ));
        }
        let value = match source {
            "toolCatalog" => {
                let q = text(args, 2)?;
                match mode {
                    "files" => self
                        .files
                        .search(&c.roots, &c.exclusions, q, number(args, 3)),
                    "notes" => notes::list(&c.notes, q),
                    "system-settings" => {
                        catalog_value(self.settings.search(q), "macOS System Settings")
                    }
                    "system-actions" => catalog_value(system::actions(q), ""),
                    _ => catalog_value(vec![], ""),
                }
            }
            "toolAction" => {
                let id = text(args, 2)?;
                let operation = text(args, 3)?;
                reply(match mode {
                    "files" => self.files.path(id).and_then(|p| {
                        if operation == "reveal" {
                            system::reveal(&p)
                        } else {
                            system::open(&p, &c.editor)
                        }
                    }),
                    "system-settings" => self
                        .settings
                        .open(id.strip_prefix("setting:").unwrap_or("")),
                    "system-actions" => system::run(
                        id.strip_prefix("action:").unwrap_or(""),
                        operation == "confirmed",
                    ),
                    _ => Err("Unknown operation.".into()),
                })
            }
            "loadNote" => notes::load(&c.notes, text(args, 1)?),
            "createNote" => notes::create(&c.notes),
            "saveNote" => reply(notes::save(&c.notes, text(args, 1)?, text(args, 2)?)),
            "deleteNote" => reply(notes::delete(&c.notes, text(args, 1)?)),
            "characterCatalog" => self.characters.search(
                text(args, 1)?,
                text(args, 2)?,
                number(args, 3),
                number(args, 4),
            ),
            "moveCharacterPin" => reply(
                self.characters
                    .move_pin(text(args, 1)?, number(args, 2) as i64),
            ),
            "pinCharacter" => reply(self.characters.pin(text(args, 1)?)),
            "copyCharacter" | "pasteCharacter" | "pasteCharacterInPlace" => {
                let glyph = text(args, 1)?;
                reply(
                    self.characters
                        .display(glyph, number(args, 2))
                        .and_then(|s| system::copy(&s))
                        .and_then(|_| {
                            if source == "pasteCharacterInPlace" {
                                native.paste_in_place()
                            } else if source == "pasteCharacter" {
                                native.paste_previous()
                            } else {
                                Ok(())
                            }
                        })
                        .and_then(|_| self.characters.used(glyph)),
                )
            }
            _ => unreachable!(),
        };
        Ok(Some(value))
    }
}
