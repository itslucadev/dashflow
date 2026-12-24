// The app's own catalogue and its way of searching, after apps/native/data/src/characters.rs.
const files = import.meta.glob<string>(
  "../../../../native/data/assets/{characters,EmojiKeywords/*}.txt",
  { import: "default", query: "?raw" }
);

const file = async (name: string) => {
  const load = files[`../../../../native/data/assets/${name}.txt`];

  return load ? await load() : "";
};

export interface Character {
  category: string;
  folded: string;
  glyph: string;
  keywords: string[];
  name: string;
}

export const categories: [id: string, title: string][] = [
  ["sp", "Smileys & People"],
  ["an", "Animals & Nature"],
  ["fd", "Food & Drink"],
  ["ac", "Activity"],
  ["tp", "Travel & Places"],
  ["ob", "Objects"],
  ["sy", "Symbols"],
  ["fl", "Flags"],
  ["xa", "Arrows"],
  ["xc", "Currency"],
  ["xm", "Math"],
  ["xs", "Shapes & Punctuation"],
  ["xj", "CJK Symbols"],
  ["xk", "Keys & Technical"],
];

/** The languages besides English that the app can search, each with a word to try. */
const words = new Map(
  Object.entries({
    de: "Welle",
    es: "ola",
    fr: "vague",
    ja: "波",
    ko: "파도",
    pt: "onda",
    ru: "волна",
    "zh-Hans": "海浪",
  })
);

/** Like the app: English, plus the languages this browser asks for. */
const languages = () => {
  const found = navigator.languages.map((l) =>
    /^zh(?!.*(?:Hant|TW|HK|MO))/iu.test(l) ? "zh-Hans" : l.slice(0, 2)
  );

  return [...new Set(found)].filter((l) => words.has(l));
};

export const localWord = () => {
  const [first] = languages();

  return words.get(first) ?? "";
};

export const fold = (text: string) =>
  text
    .normalize("NFKD")
    .replaceAll(/\p{Mn}/gu, "")
    .normalize("NFKC")
    .toLowerCase();

export const loadCatalogue = async (): Promise<Character[]> => {
  const [base, ...packs] = await Promise.all([
    file("characters"),
    ...languages().map((l) => file(`EmojiKeywords/${l}`)),
  ]);

  const local = new Map<string, string>();

  for (const line of packs.flatMap((p) => p.split("\n"))) {
    const cut = line.indexOf("|");
    const glyph = line.slice(0, cut);

    local.set(glyph, `${local.get(glyph) ?? ""},${line.slice(cut + 1)}`);
  }

  return base
    .split("\n")
    .map((line) => line.split("|"))
    .filter((f) => f.length >= 5)
    .map(([glyph, name, category, , ...keywords]) => ({
      category,
      folded: fold(name),
      glyph,
      keywords: fold(keywords.join("|") + (local.get(glyph) ?? "")).split(","),
      name,
    }));
};

/** Below every real score: no match at all. */
const NONE = Number.NEGATIVE_INFINITY;

const letter = /[\p{L}\p{N}]/u;

const isWordStart = (text: string, at: number) =>
  at === 0 || !letter.test(text[at - 1]);

/** Letters of the query in order, but not side by side. Runs and word starts count more. */
const loose = (query: string, text: string) => {
  let score = 0;
  let run = 0;
  let found = 0;
  let last = -2;

  for (let i = 0; i < text.length && found < query.length; i += 1) {
    if (text[i] === query[found]) {
      run = i === last + 1 ? run + 1 : 0;
      score += 1 + run * 3;

      if (i === 0) {
        score += 12;
      } else if (isWordStart(text, i)) {
        score += 8;
      }

      last = i;
      found += 1;
    }
  }

  return found === query.length ? score : NONE;
};

const literal = (query: string, text: string) => {
  if (text === query) {
    return 100_000;
  }

  const at = text.indexOf(query);

  if (at === -1) {
    return loose(query, text);
  }

  const next = text[query.length] ?? "";

  if (at === 0) {
    return (letter.test(next) ? 90_000 : 95_000) - text.length;
  }

  return (isWordStart(text, at) ? 80_000 : 70_000) - text.length;
};

const startsWord = (text: string, term: string) => {
  let at = text.indexOf(term);

  while (at !== -1 && !isWordStart(text, at)) {
    at = text.indexOf(term, at + 1);
  }

  return at !== -1;
};

const rate = (c: Character, query: string, terms: string[]) => {
  const name = literal(query, c.folded);

  if (name === 100_000) {
    return name;
  }

  let best = name;

  if (terms.length > 1) {
    const inName = terms.every((t) => startsWord(c.folded, t));

    const known = terms.every(
      (t) => startsWord(c.folded, t) || c.keywords.some((k) => startsWord(k, t))
    );

    if (!known) {
      return NONE;
    }

    best = Math.max(best, inName ? 60_000 : 50_000);
  }

  for (const keyword of c.keywords) {
    const score = literal(query, keyword);

    best = Math.max(best, Math.min(score, 95_000) - 500);
  }

  return best;
};

/** The best matches first. What was used lately wins a tie. */
export const search = (
  catalogue: Character[],
  text: string,
  frequent: string[]
) => {
  const terms = fold(text).trim().split(/\s+/u);
  const query = terms.join(" ");

  return catalogue
    .flatMap((c) => {
      const used = frequent.indexOf(c.glyph);
      const score = rate(c, query, terms);

      return score > NONE
        ? [{ c, total: score + (used === -1 ? 0 : 100 - used) }]
        : [];
    })
    .toSorted((a, b) => b.total - a.total)
    .slice(0, 320)
    .map((r) => r.c);
};
