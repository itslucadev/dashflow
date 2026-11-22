//! Rust port of Tinycast's EmojiIndex, EmojiGrid and ordered local stores.
//! Reference revision and AGPL provenance: docs/PORTING.md.
use super::local;
use exact_runner::Value;
use objc2_foundation::{NSArray, NSBundle, NSLocale, NSString, NSStringCompareOptions};
use rusqlite::{Connection, params};
use std::{
    collections::HashMap,
    sync::OnceLock,
    time::{SystemTime, UNIX_EPOCH},
};
const CATEGORIES: &[(&str, &str, &str)] = &[
    ("sp", "Smileys & People", "face.smiling"),
    ("an", "Animals & Nature", "pawprint"),
    ("fd", "Food & Drink", "pizza.slice"),
    ("ac", "Activity", "gamecontroller"),
    ("tp", "Travel & Places", "paperplane"),
    ("ob", "Objects", "lightbulb"),
    ("sy", "Symbols", "number.sign"),
    ("fl", "Flags", "flag"),
    ("xa", "Arrows", "arrow.up.right"),
    ("xc", "Currency", "dollarsign"),
    ("xm", "Math", "squareroot"),
    ("xs", "Shapes & Punctuation", "triangle"),
    ("xj", "CJK Symbols", "globe"),
    ("xk", "Keys & Technical", "command"),
];
struct Character {
    glyph: String,
    name: String,
    category: String,
    tone: bool,
    folded: String,
    keywords: Vec<String>,
}
fn normalized(s: &str) -> String {
    let s:String=s.chars().filter(|c| !matches!(*c,'\u{00ad}'|'\u{061c}'|'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2060}'..='\u{206f}'|'\u{feff}')).collect();
    NSString::from_str(&s)
        .stringByFoldingWithOptions_locale(
            NSStringCompareOptions::CaseInsensitiveSearch
                | NSStringCompareOptions::DiacriticInsensitiveSearch
                | NSStringCompareOptions::WidthInsensitiveSearch,
            None,
        )
        .to_string()
}
fn catalog() -> &'static [Character] {
    static DATA: OnceLock<Vec<Character>> = OnceLock::new();
    DATA.get_or_init(|| {
        let packs = [
            ("de", include_str!("../assets/EmojiKeywords/de.txt")),
            ("es", include_str!("../assets/EmojiKeywords/es.txt")),
            ("fr", include_str!("../assets/EmojiKeywords/fr.txt")),
            ("ja", include_str!("../assets/EmojiKeywords/ja.txt")),
            ("ko", include_str!("../assets/EmojiKeywords/ko.txt")),
            ("pt", include_str!("../assets/EmojiKeywords/pt.txt")),
            ("ru", include_str!("../assets/EmojiKeywords/ru.txt")),
            (
                "zh-Hans",
                include_str!("../assets/EmojiKeywords/zh-Hans.txt"),
            ),
        ];
        let candidates = NSArray::from_retained_slice(
            &std::iter::once("en")
                .chain(packs.iter().map(|(id, _)| *id))
                .map(NSString::from_str)
                .collect::<Vec<_>>(),
        );
        let mut selected = Vec::new();
        for language in NSLocale::preferredLanguages().iter() {
            let preferences =
                NSArray::from_retained_slice(&[NSString::from_str(&language.to_string())]);
            if let Some(choice) = NSBundle::preferredLocalizationsFromArray_forPreferences(
                &candidates,
                Some(&preferences),
            )
            .firstObject()
            {
                let choice = choice.to_string();
                if choice != "en" && !selected.contains(&choice) {
                    selected.push(choice);
                }
            }
        }
        let mut localized: HashMap<&str, Vec<&str>> = HashMap::new();
        for (_, pack) in packs
            .iter()
            .filter(|(id, _)| selected.iter().any(|p| p == id))
        {
            for line in pack.lines() {
                if let Some((glyph, terms)) = line.split_once('|') {
                    localized.entry(glyph).or_default().push(terms);
                }
            }
        }
        include_str!("../assets/characters.txt")
            .lines()
            .filter_map(|line| {
                let f: Vec<_> = line.splitn(5, '|').collect();
                (f.len() == 5).then(|| Character {
                    glyph: f[0].into(),
                    name: f[1].into(),
                    category: f[2].into(),
                    tone: f[3] == "1",
                    folded: normalized(f[1]),
                    keywords: std::iter::once(f[4])
                        .chain(localized.get(f[0]).into_iter().flatten().copied())
                        .flat_map(|k| k.split(','))
                        .map(normalized)
                        .collect(),
                })
            })
            .collect()
    })
}
#[derive(Clone, Default)]
struct Preference {
    pinned: bool,
    uses: i64,
    order: i64,
    last: i64,
}
#[derive(Default)]
pub struct Characters {
    db: Option<Connection>,
}
fn literal_score(q: &str, c: &str) -> Option<(i64, bool, bool)> {
    let len = c.chars().count() as i64;
    if c == q {
        return Some((100_000, true, false));
    }
    if let Some(tail) = c.strip_prefix(q) {
        let boundary = tail.chars().next().is_some_and(|x| !x.is_alphanumeric());
        return Some((if boundary { 95_000 } else { 90_000 } - len, false, false));
    }
    if let Some(i) = c.find(q) {
        let boundary = c[..i]
            .chars()
            .next_back()
            .is_none_or(|x| !x.is_alphanumeric());
        return Some((if boundary { 80_000 } else { 70_000 } - len, false, false));
    }
    let query: Vec<_> = q.chars().collect();
    let mut qi = 0;
    let mut score = 0;
    let mut run = 0;
    let mut prev = -2;
    let mut previous = None;
    for (i, ch) in c.chars().enumerate() {
        let i = i as i64;
        if qi < query.len() && ch == query[qi] {
            let mut bonus = 1;
            if i == prev + 1 {
                run += 1;
                bonus += run * 3;
            } else {
                run = 0;
            }
            if i == 0 {
                bonus += 12;
            } else if previous.is_some_and(|x: char| !x.is_alphanumeric()) {
                bonus += 8;
            }
            score += bonus;
            prev = i;
            qi += 1;
            if qi == query.len() {
                return Some((score, false, true));
            }
        }
        previous = Some(ch);
    }
    None
}
fn word_start(text: &str, q: &str) -> bool {
    text.match_indices(q).any(|(i, _)| {
        text[..i]
            .chars()
            .next_back()
            .is_none_or(|x| !x.is_alphanumeric())
    })
}
fn score(c: &Character, q: &str) -> Option<i64> {
    let terms: Vec<_> = q.split_whitespace().collect();
    let mut name_only = true;
    if terms.len() > 1 {
        for term in &terms {
            if !word_start(&c.folded, term) {
                if term.contains(',') || !c.keywords.iter().any(|k| word_start(k, term)) {
                    return None;
                }
                name_only = false;
            }
        }
    }
    let name = literal_score(q, &c.folded);
    if name.is_some_and(|x| x.1) {
        return name.map(|x| x.0);
    }
    let mut best = name.map(|x| x.0);
    if terms.len() > 1 {
        let ordered = name.filter(|x| x.2).map_or(0, |x| x.0);
        best = Some(
            best.unwrap_or(i64::MIN)
                .max(if name_only { 60_000 } else { 50_000 } + ordered),
        );
    }
    for keyword in &c.keywords {
        if let Some((n, exact, _)) = literal_score(q, keyword) {
            best = Some(best.unwrap_or(i64::MIN).max(n.min(95_000) - 500));
            if exact {
                break;
            }
        }
    }
    best
}
impl Characters {
    fn db(&mut self) -> Result<&mut Connection, String> {
        if self.db.is_none() {
            let dir = local::directory();
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let db = Connection::open(dir.join("characters.sqlite")).map_err(|e| e.to_string())?;
            db.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE IF NOT EXISTS characters(glyph TEXT PRIMARY KEY,pinned INTEGER NOT NULL DEFAULT 0,uses INTEGER NOT NULL DEFAULT 0);").map_err(|e|e.to_string())?;
            let names: Vec<String> = db
                .prepare("PRAGMA table_info(characters)")
                .map_err(|e| e.to_string())?
                .query_map([], |r| r.get(1))
                .map_err(|e| e.to_string())?
                .collect::<Result<_, _>>()
                .map_err(|e| e.to_string())?;
            for name in ["pin_order", "last_used"] {
                if !names.iter().any(|n| n == name) {
                    db.execute_batch(&format!(
                        "ALTER TABLE characters ADD COLUMN {name} INTEGER NOT NULL DEFAULT 0;"
                    ))
                    .map_err(|e| e.to_string())?;
                }
            }
            db.execute(
                "UPDATE characters SET pin_order=rowid WHERE pinned=1 AND pin_order=0",
                [],
            )
            .map_err(|e| e.to_string())?;
            self.db = Some(db);
        }
        Ok(self.db.as_mut().unwrap())
    }
    fn preferences(&mut self) -> Result<HashMap<String, Preference>, String> {
        let mut stmt = self
            .db()?
            .prepare("SELECT glyph,pinned,uses,pin_order,last_used FROM characters")
            .map_err(|e| e.to_string())?;
        stmt.query_map([], |r| {
            Ok((
                r.get(0)?,
                Preference {
                    pinned: r.get(1)?,
                    uses: r.get(2)?,
                    order: r.get(3)?,
                    last: r.get(4)?,
                },
            ))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())
    }
    pub fn search(&mut self, query: &str, category: &str, tone: f64, columns: f64) -> Value {
        let (prefs, error) = match self.preferences() {
            Ok(p) => (p, String::new()),
            Err(e) => (HashMap::new(), e),
        };
        let cols = (columns as usize).clamp(6, 10);
        let data = catalog();
        let mut pins: Vec<_> = data
            .iter()
            .filter(|c| prefs.get(&c.glyph).is_some_and(|p| p.pinned))
            .collect();
        pins.sort_by_key(|c| prefs[&c.glyph].order);
        let pin_ids = pins.iter().map(|c| Value::str(&c.glyph)).collect();
        let mut frequent: Vec<_> = data
            .iter()
            .filter(|c| prefs.get(&c.glyph).is_some_and(|p| p.uses > 0))
            .collect();
        frequent.sort_by_key(|c| std::cmp::Reverse(prefs[&c.glyph].last));
        frequent.truncate(cols * 2);
        let mut sections: Vec<(String, String, Vec<&Character>)> = Vec::new();
        let normalized_query = normalized(query);
        let trimmed = normalized_query.trim();
        let trimmed =
            if trimmed.chars().count() > 2 && trimmed.starts_with(':') && trimmed.ends_with(':') {
                &trimmed[1..trimmed.len() - 1]
            } else {
                trimmed
            };
        let q = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
        if q.is_empty() {
            if category == "all" || category == "pinned" {
                sections.push(("pinned".into(), "Pinned".into(), pins));
            }
            if category == "all" || category == "frequent" {
                sections.push(("frequent".into(), "Frequently Used".into(), frequent));
            }
            for &(id, title, _) in CATEGORIES {
                if category == "all" || category == id {
                    sections.push((
                        id.into(),
                        title.into(),
                        data.iter().filter(|c| c.category == id).collect(),
                    ));
                }
            }
        } else {
            let mut ranked: Vec<_> = data
                .iter()
                .enumerate()
                .filter_map(|(order, c)| score(c, &q).map(|s| (order, c, s)))
                .collect();
            let mut top: Vec<_> = prefs.iter().filter(|(_, p)| p.uses > 0).collect();
            top.sort_by_key(|(_, p)| (std::cmp::Reverse(p.uses), std::cmp::Reverse(p.last)));
            let frecency: HashMap<_, _> = top
                .into_iter()
                .take(100)
                .enumerate()
                .map(|(i, (g, _))| (g.as_str(), (100 - i) as i64))
                .collect();
            ranked.sort_by_key(|(order, c, s)| {
                (
                    std::cmp::Reverse(s + frecency.get(c.glyph.as_str()).unwrap_or(&0)),
                    *order,
                )
            });
            ranked.truncate(320);
            let results = ranked
                .into_iter()
                .map(|(_, c, _)| c)
                .filter(|c| match category {
                    "all" => true,
                    "pinned" => prefs.get(&c.glyph).is_some_and(|p| p.pinned),
                    "frequent" => frequent.iter().any(|f| f.glyph == c.glyph),
                    other => c.category == other,
                })
                .collect();
            sections.push(("results".into(), "Results".into(), results));
        }
        sections.retain(|(_, _, entries)| !entries.is_empty());
        let counts: Vec<_> = sections.iter().map(|(_, _, e)| e.len()).collect();
        let starts: Vec<_> = counts
            .iter()
            .scan(0, |n, count| {
                let start = *n;
                *n += count;
                Some(start)
            })
            .collect();
        let mut entries = Vec::new();
        let mut rows = Vec::new();
        for (s, (id, title, items)) in sections.iter().enumerate() {
            rows.push(Value::record(vec![
                Value::str(&format!("{id}-header")),
                Value::str(title),
                Value::Number(items.len() as f64),
                Value::Bool(s == 0),
                Value::Bool(true),
                Value::Bool(false),
                Value::list(vec![]),
            ]));
            for (r, chunk) in items.chunks(cols).enumerate() {
                let mut cells = Vec::new();
                for (col, c) in chunk.iter().enumerate() {
                    let local = r * cols + col;
                    let index = starts[s] + local;
                    let up = if local >= cols {
                        index - cols
                    } else if s > 0 {
                        starts[s - 1]
                            + (((counts[s - 1] - 1) / cols) * cols + col).min(counts[s - 1] - 1)
                    } else {
                        index
                    };
                    let down = if local + cols < items.len() {
                        index + cols
                    } else if r < (items.len() - 1) / cols {
                        starts[s] + items.len() - 1
                    } else if s + 1 < sections.len() {
                        starts[s + 1] + col.min(counts[s + 1] - 1)
                    } else {
                        index
                    };
                    let value = Value::record(vec![
                        Value::str(&c.glyph),
                        Value::str(&display(c, tone)),
                        Value::str(&c.name),
                        Value::str(&c.category),
                        Value::Bool(prefs.get(&c.glyph).is_some_and(|p| p.pinned)),
                        Value::str(&format!("{id}-{}", c.glyph)),
                        Value::Number(index as f64),
                        Value::Number(up as f64),
                        Value::Number(down as f64),
                        Value::str(&format!("{id}-row-{r}")),
                    ]);
                    entries.push(value.clone());
                    cells.push(value);
                }
                rows.push(Value::record(vec![
                    Value::str(&format!("{id}-row-{r}")),
                    Value::str(""),
                    Value::Number(0.0),
                    Value::Bool(false),
                    Value::Bool(false),
                    Value::Bool((r + 1) * cols >= items.len()),
                    Value::list(cells),
                ]));
            }
        }
        let mut categories = vec![
            category_value("all", "All Categories", "square.grid.3x3.square"),
            category_value("pinned", "Pinned", "pin"),
            category_value("frequent", "Frequently Used", "clock"),
        ];
        categories.extend(
            CATEGORIES
                .iter()
                .map(|(id, title, icon)| category_value(id, title, icon)),
        );
        let count = entries.len();
        Value::record(vec![
            Value::list(entries),
            Value::Number(count as f64),
            Value::str(&error),
            Value::list(rows),
            Value::list(categories),
            Value::list(pin_ids),
        ])
    }
    pub fn pin(&mut self, glyph: &str) -> Result<(), String> {
        self.validate(glyph)?;
        self.db()?.execute("INSERT INTO characters(glyph,pinned,pin_order) VALUES(?1,1,(SELECT COALESCE(MAX(pin_order),0)+1 FROM characters)) ON CONFLICT(glyph) DO UPDATE SET pinned=NOT pinned,pin_order=CASE WHEN pinned=1 THEN 0 ELSE (SELECT COALESCE(MAX(pin_order),0)+1 FROM characters) END",[glyph]).map_err(|e|e.to_string())?;
        Ok(())
    }
    pub fn move_pin(&mut self, glyph: &str, delta: i64) -> Result<(), String> {
        self.validate(glyph)?;
        let mut pins: Vec<_> = self
            .preferences()?
            .into_iter()
            .filter(|(_, p)| p.pinned)
            .collect();
        pins.sort_by_key(|(_, p)| p.order);
        let i = pins
            .iter()
            .position(|(g, _)| g == glyph)
            .ok_or("Pin this character first.")?;
        let target = (i as i64 + delta.signum()) as usize;
        let Some((other, p)) = pins.get(target) else {
            return Ok(());
        };
        let own = pins[i].1.order;
        let other = other.clone();
        let order = p.order;
        let transaction = self.db()?.transaction().map_err(|e| e.to_string())?;
        transaction
            .execute(
                "UPDATE characters SET pin_order=?2 WHERE glyph=?1",
                params![glyph, order],
            )
            .map_err(|e| e.to_string())?;
        transaction
            .execute(
                "UPDATE characters SET pin_order=?2 WHERE glyph=?1",
                params![other, own],
            )
            .map_err(|e| e.to_string())?;
        transaction.commit().map_err(|e| e.to_string())
    }
    fn validate(&self, glyph: &str) -> Result<(), String> {
        data_entry(glyph).map(|_| ())
    }
    pub fn used(&mut self, glyph: &str) -> Result<(), String> {
        self.validate(glyph)?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_micros() as i64;
        self.db()?.execute("INSERT INTO characters(glyph,uses,last_used) VALUES(?1,1,?2) ON CONFLICT(glyph) DO UPDATE SET uses=uses+1,last_used=excluded.last_used",params![glyph,stamp]).map_err(|e|e.to_string())?;
        Ok(())
    }
    pub fn display(&self, glyph: &str, tone: f64) -> Result<String, String> {
        Ok(display(data_entry(glyph)?, tone))
    }
}
fn data_entry(glyph: &str) -> Result<&'static Character, String> {
    catalog()
        .iter()
        .find(|c| c.glyph == glyph)
        .ok_or("Unknown character.".into())
}
fn display(c: &Character, tone: f64) -> String {
    let mut glyph = c.glyph.clone();
    if c.tone && (1.0..=5.0).contains(&tone) {
        glyph = glyph.chars().filter(|&c| c != '\u{fe0f}').collect();
        glyph.push(char::from_u32(0x1f3fa + tone as u32).unwrap());
    }
    glyph
}
fn category_value(id: &str, title: &str, icon: &str) -> Value {
    Value::record(vec![
        Value::str(id),
        Value::str(title),
        Value::str(&format!("symbol:sf/{icon}")),
    ])
}

/// The same 72pt lattice as Tinycast's EmojiGridDots settings previews.
pub fn column_options() -> Value {
    use base64::Engine;
    Value::list((6..=10).map(|columns|{
  let subdivisions=columns*4;let mut svg=String::from("<svg xmlns='http://www.w3.org/2000/svg' width='72' height='72' viewBox='0 0 72 72'><g fill='#888'>");
  for row in 0..=subdivisions {for col in 0..=subdivisions {if (col>0&&col<subdivisions&&col%4==0)||(row>0&&row<subdivisions&&row%4==0){svg.push_str(&format!("<circle cx='{}' cy='{}' r='.5'/>",col as f64*72.0/subdivisions as f64,row as f64*72.0/subdivisions as f64));}}}
  svg.push_str("</g></svg>");let data=base64::engine::general_purpose::STANDARD.encode(svg);
  Value::record(vec![Value::Number(columns as f64),Value::str(&format!("data:image/svg+xml;base64,{data}"))])
 }).collect())
}
