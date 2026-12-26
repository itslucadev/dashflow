//! Code clips: the source app's `ClipboardCodeLanguage` - the ten languages, how copied text is detected
//! as one of them, and the layered syntax highlight its card shows.
use regex::Regex;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Swift,
    JavaScript,
    TypeScript,
    Python,
    Shell,
    Json,
    Html,
    Css,
    Sql,
    Generic,
}

impl Language {
    pub fn name(self) -> &'static str {
        match self {
            Language::Swift => "Swift",
            Language::JavaScript => "JavaScript",
            Language::TypeScript => "TypeScript",
            Language::Python => "Python",
            Language::Shell => "Shell",
            Language::Json => "JSON",
            Language::Html => "HTML",
            Language::Css => "CSS",
            Language::Sql => "SQL",
            Language::Generic => "Code",
        }
    }

    /// The stored form of the language (the raw value of the source app's enum).
    pub fn key(self) -> &'static str {
        match self {
            Language::Swift => "swift",
            Language::JavaScript => "javascript",
            Language::TypeScript => "typescript",
            Language::Python => "python",
            Language::Shell => "shell",
            Language::Json => "json",
            Language::Html => "html",
            Language::Css => "css",
            Language::Sql => "sql",
            Language::Generic => "generic",
        }
    }

    pub fn from_key(key: &str) -> Option<Language> {
        Some(match key {
            "swift" => Language::Swift,
            "javascript" => Language::JavaScript,
            "typescript" => Language::TypeScript,
            "python" => Language::Python,
            "shell" => Language::Shell,
            "json" => Language::Json,
            "html" => Language::Html,
            "css" => Language::Css,
            "sql" => Language::Sql,
            "generic" => Language::Generic,
            _ => return None,
        })
    }
}

/// One compiled pattern per call site; every pattern here is a literal that compiles.
fn pattern(cell: &'static OnceLock<Regex>, source: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(source).expect("static pattern"))
}

macro_rules! re {
    ($source:expr) => {{
        static CELL: OnceLock<Regex> = OnceLock::new();
        pattern(&CELL, $source)
    }};
}

pub fn detect(text: &str) -> Option<Language> {
    let value = text.trim();
    let count = value.chars().count();
    if !(4..=100_000).contains(&count) {
        return None;
    }
    if matches!(
        serde_json::from_str::<serde_json::Value>(value),
        Ok(serde_json::Value::Object(_) | serde_json::Value::Array(_))
    ) {
        return Some(Language::Json);
    }
    if re!(r"<(?:!DOCTYPE|html|head|body|div|span|script|style|[a-z][\w-]*)(?:\s|>|/)")
        .is_match(value)
    {
        return Some(Language::Html);
    }
    if re!(r"(?im)^\s*(SELECT|INSERT|UPDATE|DELETE|CREATE|ALTER|DROP)\b").is_match(value)
        && re!(r"(?i)\b(FROM|INTO|TABLE|SET|VALUES|WHERE)\b").is_match(value)
    {
        return Some(Language::Sql);
    }
    if re!(
        r"(?m)^\s*(?:#!/(?:usr/)?bin/(?:env\s+)?(?:ba|z|fi)?sh|export\s+\w+=|(?:echo|printf|cd|mkdir|curl|brew)\s+)"
    )
    .is_match(value)
    {
        return Some(Language::Shell);
    }
    if re!(r"(?m)^\s*(?:def|class|from|import)\s+[A-Za-z_]").is_match(value)
        || re!(r"(?m)^\s*(?:if|for|while)\s+.+:\s*$").is_match(value)
    {
        return Some(Language::Python);
    }
    if re!(r"\b(?:interface|type|enum)\s+[A-Za-z_$][\w$]*").is_match(value)
        && re!(r":\s*(?:string|number|boolean|unknown|never|[A-Z][\w$]*(?:<[^>]+>)?)")
            .is_match(value)
    {
        return Some(Language::TypeScript);
    }
    if re!(
        r"\b(?:import\s+(?:SwiftUI|Foundation|AppKit)|func\s+\w+\s*\(|struct\s+\w+|guard\s+.+else|let\s+\w+\s*=|var\s+\w+\s*=|try\s+await)\b"
    )
    .is_match(value)
    {
        return Some(Language::Swift);
    }
    if re!(r"\b(?:const|let|var)\s+[A-Za-z_$][\w$]*\s*=").is_match(value)
        && re!(r"(?:=>|\bfunction\b|\bnew\s+[A-Z]|;)").is_match(value)
    {
        return Some(Language::JavaScript);
    }
    if re!(r#"(?m)^\s*(?:[.#]?[A-Za-z][\w .:#>+~\[\]="'-]*)\s*\{"#).is_match(value)
        && re!(r"(?m)^[^{}]+:\s*[^;{}]+;").is_match(value)
    {
        return Some(Language::Css);
    }
    let signals = [
        "=>", "==", "!=", "&&", "||", "{", "}", "();", "return ", "import ", "#include",
    ]
    .iter()
    .filter(|signal| value.contains(**signal))
    .count();
    (signals >= 3 && (value.contains('\n') || count >= 24)).then_some(Language::Generic)
}

/// The colors of the source app's highlight on its #1a1a1a code surface (system colors, dark appearance).
const BASE: &str = "#e0e0e0";
const NUMBER: &str = "#ff9f0a";
const KEYWORD: &str = "#ff375f";
const STRING: &str = "#ffd60a";
const COMMENT: &str = "#30d158";

fn keywords(language: Language) -> &'static [&'static str] {
    match language {
        Language::Swift => &[
            "actor",
            "associatedtype",
            "async",
            "await",
            "break",
            "case",
            "catch",
            "class",
            "continue",
            "default",
            "defer",
            "do",
            "else",
            "enum",
            "extension",
            "false",
            "for",
            "func",
            "guard",
            "if",
            "import",
            "in",
            "init",
            "let",
            "nil",
            "nonisolated",
            "private",
            "protocol",
            "public",
            "repeat",
            "return",
            "self",
            "some",
            "static",
            "struct",
            "switch",
            "throw",
            "throws",
            "true",
            "try",
            "typealias",
            "var",
            "where",
            "while",
        ],
        Language::JavaScript | Language::TypeScript => &[
            "async",
            "await",
            "break",
            "case",
            "catch",
            "class",
            "const",
            "continue",
            "default",
            "delete",
            "do",
            "else",
            "enum",
            "export",
            "extends",
            "false",
            "finally",
            "for",
            "from",
            "function",
            "if",
            "implements",
            "import",
            "in",
            "instanceof",
            "interface",
            "let",
            "new",
            "null",
            "return",
            "static",
            "super",
            "switch",
            "this",
            "throw",
            "true",
            "try",
            "type",
            "typeof",
            "undefined",
            "var",
            "while",
            "yield",
        ],
        Language::Python => &[
            "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del",
            "elif", "else", "except", "False", "finally", "for", "from", "global", "if", "import",
            "in", "is", "lambda", "None", "nonlocal", "not", "or", "pass", "raise", "return",
            "True", "try", "while", "with", "yield",
        ],
        Language::Shell => &[
            "case", "do", "done", "elif", "else", "esac", "export", "fi", "for", "function", "if",
            "in", "local", "readonly", "then", "until", "while",
        ],
        Language::Json => &["false", "null", "true"],
        Language::Html => &[],
        Language::Css => &[
            "important",
            "inherit",
            "initial",
            "none",
            "revert",
            "transparent",
            "unset",
            "var",
        ],
        Language::Sql => &[
            "ALTER", "AND", "AS", "ASC", "BY", "CREATE", "DELETE", "DESC", "DISTINCT", "DROP",
            "FROM", "GROUP", "HAVING", "IN", "INDEX", "INNER", "INSERT", "INTO", "JOIN", "LEFT",
            "LIMIT", "NOT", "NULL", "ON", "OR", "ORDER", "OUTER", "RIGHT", "SELECT", "SET",
            "TABLE", "UNION", "UPDATE", "VALUES", "WHERE",
        ],
        Language::Generic => &[
            "break", "case", "class", "const", "continue", "else", "enum", "false", "for",
            "function", "if", "import", "let", "nil", "null", "return", "struct", "switch", "true",
            "var", "while",
        ],
    }
}

/// Keyword patterns are built per language; the compiled expressions are kept for the process.
fn keyword_pattern(language: Language) -> &'static Regex {
    static CACHE: OnceLock<Vec<(Language, Regex)>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| {
        [
            Language::Swift,
            Language::JavaScript,
            Language::TypeScript,
            Language::Python,
            Language::Shell,
            Language::Json,
            Language::Html,
            Language::Css,
            Language::Sql,
            Language::Generic,
        ]
        .into_iter()
        .map(|language| {
            let source = if language == Language::Html {
                r"</?[A-Za-z][^>]*>|&[A-Za-z0-9#]+;".to_string()
            } else {
                let words: Vec<String> = keywords(language)
                    .iter()
                    .map(|w| regex::escape(w))
                    .collect();
                format!(r"(?i)\b(?:{})\b", words.join("|"))
            };
            (language, Regex::new(&source).expect("keyword pattern"))
        })
        .collect()
    });
    &cache
        .iter()
        .find(|(l, _)| *l == language)
        .expect("language")
        .1
}

fn comment_pattern(language: Language) -> &'static Regex {
    match language {
        Language::Python | Language::Shell => re!(r"(?m)#.*$"),
        Language::Html => re!(r"<!--[\s\S]*?-->"),
        Language::Sql => re!(r"(?m)--.*$|/\*[\s\S]*?\*/"),
        _ => re!(r"(?m)//.*$|/\*[\s\S]*?\*/"),
    }
}

/// How much of a clip is colored: a card shows a few lines, and every run is a contract node.
const HIGHLIGHT_LIMIT: usize = 1200;

/// The colored runs of `text`: number, keyword, string and comment layers over the base color,
/// each later layer overriding the earlier ones. Adjacent characters of one color share a run.
pub fn runs(language: Language, text: &str) -> Vec<(String, &'static str)> {
    let end = text
        .char_indices()
        .nth(HIGHLIGHT_LIMIT)
        .map_or(text.len(), |(i, _)| i);
    let text = &text[..end];
    let mut colors = vec![0u8; text.len()];
    let mut paint = |expression: &Regex, color: u8| {
        for found in expression.find_iter(text) {
            colors[found.start()..found.end()].fill(color);
        }
    };
    paint(re!(r"\b(?:0x[0-9A-Fa-f]+|\d+(?:\.\d+)?)\b"), 1);
    paint(keyword_pattern(language), 2);
    paint(
        re!(r#""(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|`(?:\\.|[^`\\])*`"#),
        3,
    );
    paint(comment_pattern(language), 4);
    let color = |layer: u8| match layer {
        1 => NUMBER,
        2 => KEYWORD,
        3 => STRING,
        4 => COMMENT,
        _ => BASE,
    };
    let mut out: Vec<(String, &'static str)> = Vec::new();
    let mut start = 0;
    for (index, _) in text.char_indices().skip(1).chain([(text.len(), ' ')]) {
        if index == text.len() || colors[index] != colors[start] {
            let layer = colors[start];
            match out.last_mut() {
                Some((run, last)) if *last == color(layer) => run.push_str(&text[start..index]),
                _ => out.push((text[start..index].to_string(), color(layer))),
            }
            start = index;
        }
    }
    out
}
