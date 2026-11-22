//! Port of Switchy's weighted window search (`Search.swift` and `SearchTestable.swift`).
//!
//! The six tiers, their bases, bonuses and caps match the Swift source so ranking agrees with
//! Switchy for the same query and window text. "Characters" are grapheme clusters, approximated
//! without a segmentation table: combining marks, variation selectors, skin tones and ZWJ
//! sequences join the previous cluster.
use objc2_foundation::{NSString, NSStringCompareOptions};

const TIER_EXACT: i64 = 1000;
const TIER_PREFIX: i64 = 800;
const TIER_WORD_PREFIX: i64 = 600;
const TIER_SUBSTRING: i64 = 400;
const TIER_ACRONYM: i64 = 200;
const TIER_FUZZY: i64 = 100;

type Cluster = String;

struct Normalized {
    chars: Vec<Cluster>,
    to_original: Vec<usize>,
    word_start: Vec<bool>,
    hard_word_start: Vec<bool>,
}

pub struct Prepared {
    original: String,
    normalized: Normalized,
}

impl Prepared {
    pub fn new(query: &str) -> Self {
        Self {
            original: query.to_string(),
            normalized: normalize(query),
        }
    }

    /// An empty normalized query matches everything with relevance 0.
    pub fn is_empty(&self) -> bool {
        self.normalized.chars.is_empty()
    }
}

fn extends_cluster(previous: Option<char>, c: char) -> bool {
    let code = c as u32;
    matches!(code,
        0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF
        | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F | 0x200D | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F)
        || previous == Some('\u{200D}')
        || previous.is_some_and(|p| {
            let regional = |x: char| (0x1F1E6..=0x1F1FF).contains(&(x as u32));
            regional(p) && regional(c)
        })
}

fn clusters(text: &str) -> Vec<Cluster> {
    let mut out: Vec<Cluster> = Vec::new();
    let mut previous = None;
    for c in text.chars() {
        // Two regional indicators form one flag; a third starts a new one.
        let joins = extends_cluster(previous, c)
            && !(out.last().is_some_and(|l| l.chars().count() >= 2)
                && (0x1F1E6..=0x1F1FF).contains(&(c as u32))
                && previous.is_some_and(|p| (0x1F1E6..=0x1F1FF).contains(&(p as u32))));
        if joins && let Some(last) = out.last_mut() {
            last.push(c);
        } else {
            out.push(c.to_string());
        }
        previous = Some(c);
    }
    out
}

fn scalar_alnum(c: char) -> bool {
    c.is_alphanumeric()
        || matches!(c as u32, 0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF)
}

fn is_alnum(cluster: &str) -> bool {
    cluster.chars().all(scalar_alnum)
}

fn is_lower(cluster: &str) -> bool {
    cluster.chars().all(char::is_lowercase)
}

fn is_upper(cluster: &str) -> bool {
    cluster.chars().all(char::is_uppercase)
}

fn is_whitespace(cluster: &str) -> bool {
    cluster.chars().all(char::is_whitespace)
}

/// Case- and diacritic-insensitive folding; a folded cluster can expand to several.
fn fold(cluster: &str) -> Vec<Cluster> {
    if cluster.is_ascii() {
        return vec![cluster.to_ascii_lowercase()];
    }
    let folded = NSString::from_str(cluster).stringByFoldingWithOptions_locale(
        NSStringCompareOptions::CaseInsensitiveSearch
            | NSStringCompareOptions::DiacriticInsensitiveSearch,
        None,
    );
    clusters(&folded.to_string())
}

fn word_start_at(chars: &[Cluster], i: usize, camel: bool) -> bool {
    if !is_alnum(&chars[i]) {
        return false;
    }
    if i == 0 {
        return true;
    }
    let previous = &chars[i - 1];
    if !is_alnum(previous) {
        return true;
    }
    camel && is_lower(previous) && is_upper(&chars[i])
}

fn normalize(text: &str) -> Normalized {
    let original = clusters(text);
    let mut out = Normalized {
        chars: Vec::new(),
        to_original: Vec::new(),
        word_start: Vec::new(),
        hard_word_start: Vec::new(),
    };
    for (i, c) in original.iter().enumerate() {
        if is_whitespace(c) {
            continue;
        }
        let start = word_start_at(&original, i, true);
        let hard = word_start_at(&original, i, false);
        for (n, folded) in fold(c).into_iter().enumerate() {
            out.chars.push(folded);
            out.to_original.push(i);
            out.word_start.push(n == 0 && start);
            out.hard_word_start.push(n == 0 && hard);
        }
    }
    out
}

fn spans(normalized: &Normalized, starts: &[bool]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut open: Option<usize> = None;
    for (i, &start) in starts.iter().enumerate().take(normalized.chars.len()) {
        if start {
            if let Some(s) = open {
                out.push((s, i));
            }
            open = Some(i);
        } else if !is_alnum(&normalized.chars[i])
            && let Some(s) = open.take()
        {
            out.push((s, i));
        }
    }
    if let Some(s) = open {
        out.push((s, normalized.chars.len()));
    }
    out
}

fn damerau_levenshtein(a: &[Cluster], b: &[Cluster], k: usize) -> Option<usize> {
    let (n, m) = (a.len(), b.len());
    if n.abs_diff(m) > k {
        return None;
    }
    let inf = usize::MAX / 2;
    let mut dp = vec![vec![inf; m + 1]; n + 1];
    for (i, row) in dp.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in dp[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=n {
        let lo = i.saturating_sub(k).max(1);
        let hi = m.min(i + k);
        if lo > hi {
            continue;
        }
        let mut row_min = inf;
        for j in lo..=hi {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = dp[i - 1][j - 1] + cost;
            if dp[i - 1][j] != inf {
                v = v.min(dp[i - 1][j] + 1);
            }
            if dp[i][j - 1] != inf {
                v = v.min(dp[i][j - 1] + 1);
            }
            if i >= 2
                && j >= 2
                && a[i - 1] == b[j - 2]
                && a[i - 2] == b[j - 1]
                && dp[i - 2][j - 2] != inf
            {
                v = v.min(dp[i - 2][j - 2] + 1);
            }
            dp[i][j] = v;
            row_min = row_min.min(v);
        }
        if row_min > k {
            return None;
        }
    }
    (dp[n][m] <= k).then_some(dp[n][m])
}

struct Ctx<'a> {
    query: &'a Prepared,
    text: &'a [Cluster],
    t: &'a Normalized,
    words: &'a [(usize, usize)],
    query_has_upper: bool,
}

fn count_case_exact(ctx: &Ctx, span: (usize, usize), tier: u8) -> usize {
    let q = &ctx.query.normalized;
    let original_query = clusters(&ctx.query.original);
    let mut count = 0;
    if tier == 5 {
        let mut qi = 0;
        for word in ctx.words {
            if qi >= q.chars.len() {
                break;
            }
            if word.0 >= ctx.t.chars.len() {
                continue;
            }
            if ctx.t.chars[word.0] == q.chars[qi] {
                let (q_orig, t_orig) = (q.to_original[qi], ctx.t.to_original[word.0]);
                if q_orig < original_query.len()
                    && t_orig < ctx.text.len()
                    && original_query[q_orig] == ctx.text[t_orig]
                {
                    count += 1;
                }
                qi += 1;
            }
        }
        return count;
    }
    let mut seen = std::collections::HashSet::new();
    for k in 0..q.chars.len() {
        let index = span.0 + k;
        if index >= ctx.t.to_original.len() || k >= q.to_original.len() {
            break;
        }
        let (q_orig, t_orig) = (q.to_original[k], ctx.t.to_original[index]);
        if !seen.insert(q_orig) {
            continue;
        }
        if q_orig < original_query.len()
            && t_orig < ctx.text.len()
            && original_query[q_orig] == ctx.text[t_orig]
        {
            count += 1;
        }
    }
    count
}

fn bonuses(ctx: &Ctx, span: (usize, usize), tier: u8) -> i64 {
    let t = ctx.t;
    let start = span.0;
    let mut bonus = (60 - start as i64).max(0);
    let start_boundary = start == 0 || (start < t.word_start.len() && t.word_start[start]);
    if start_boundary {
        bonus += 15;
    }
    if tier <= 4 {
        let end = span.1;
        let end_boundary = end >= t.chars.len() || !is_alnum(&t.chars[end]) || t.word_start[end];
        if start_boundary && end_boundary {
            bonus += 10;
        }
    }
    let (q_len, t_len) = (ctx.query.normalized.chars.len(), t.chars.len());
    if t_len > 0 {
        let ratio = ((30 * q_len) as f64 / t_len as f64).round() as i64;
        bonus += ratio.clamp(0, 30);
    }
    if ctx.query_has_upper && tier <= 5 {
        bonus += (5 * count_case_exact(ctx, span, tier) as i64).min(30);
    }
    bonus
}

fn make_result(ctx: &Ctx, tier_base: i64, tier: u8, span: (usize, usize)) -> i64 {
    let next_base = match tier {
        1 => tier_base + 1000,
        2 => TIER_EXACT,
        3 => TIER_PREFIX,
        4 => TIER_WORD_PREFIX,
        5 => TIER_SUBSTRING,
        6 => TIER_ACRONYM,
        _ => tier_base + 100,
    };
    (tier_base + bonuses(ctx, span, tier)).min(next_base - 1)
}

/// The score of the first tier that matches, or None.
pub fn tier_match(query: &Prepared, text: &str) -> Option<i64> {
    let q = &query.normalized.chars;
    let text_clusters = clusters(text);
    let t_norm = normalize(text);
    if q.is_empty() || t_norm.chars.is_empty() {
        return None;
    }
    let t = &t_norm.chars;
    let (q_len, t_len) = (q.len(), t.len());
    let words = spans(&t_norm, &t_norm.word_start);
    let ctx = Ctx {
        query,
        text: &text_clusters,
        t: &t_norm,
        words: &words,
        query_has_upper: query.original.chars().any(char::is_uppercase),
    };
    if q_len == t_len && q == t {
        return Some(make_result(&ctx, TIER_EXACT, 1, (0, t_len)));
    }
    if q_len < t_len && t[..q_len] == q[..] {
        return Some(make_result(&ctx, TIER_PREFIX, 2, (0, q_len)));
    }
    for word in &words {
        if word.1 - word.0 < q_len || word.0 == 0 {
            continue;
        }
        if t[word.0..word.0 + q_len] == q[..] {
            return Some(make_result(
                &ctx,
                TIER_WORD_PREFIX,
                3,
                (word.0, word.0 + q_len),
            ));
        }
    }
    if q_len <= t_len
        && let Some(i) = (0..=t_len - q_len).find(|&i| t[i..i + q_len] == q[..])
    {
        return Some(make_result(&ctx, TIER_SUBSTRING, 4, (i, i + q_len)));
    }
    // Acronym: the query is a subsequence of word-start characters.
    let mut matches = Vec::new();
    for word in &words {
        if matches.len() >= q_len {
            break;
        }
        if word.0 < t_len && t[word.0] == q[matches.len()] {
            matches.push(word.0);
        }
    }
    if matches.len() == q_len && q_len > 0 {
        return Some(make_result(
            &ctx,
            TIER_ACRONYM,
            5,
            (matches[0], matches[q_len - 1] + 1),
        ));
    }
    if q_len >= 3 {
        let max_edits = if q_len <= 9 { 1 } else { 2 };
        let mut best: Option<i64> = None;
        for word in spans(&t_norm, &t_norm.hard_word_start) {
            let w_len = word.1 - word.0;
            let lo = q_len.saturating_sub(max_edits).max(1);
            let hi = w_len.min(q_len + max_edits);
            if lo > hi {
                continue;
            }
            for m in lo..=hi {
                let Some(dist) = damerau_levenshtein(q, &t[word.0..word.0 + m], max_edits) else {
                    continue;
                };
                let partial = (5 * (w_len - m) as i64).min(30);
                let base = TIER_FUZZY - 25 * dist as i64 - partial;
                let score = make_result(&ctx, base, 6, (word.0, word.0 + m));
                if best.is_none_or(|b| score > b) {
                    best = Some(score);
                }
            }
        }
        return best;
    }
    None
}

/// `max(appScore * 1.02, titleScore)`. A result above 0 matches, and is also its relevance.
pub fn relevance(query: &Prepared, app_name: &str, title: &str) -> f64 {
    if query.is_empty() {
        return 0.0;
    }
    let app = tier_match(query, app_name).unwrap_or(0) as f64;
    let title = tier_match(query, title).unwrap_or(0) as f64;
    (app * 1.02).max(title)
}
