//! A small backtracking regular-expression engine covering the pattern
//! subset used by the Python `regex` calls ported in this crate
//! (pauses character classes, the `+++ (...) +++` skip pattern, and the
//! fixed patterns in `brahmic.rs` / `accent.rs` / `detect.rs`).
//!
//! Supported: literals, `.` (with optional DOTALL), character classes
//! (`[...]`, negation, ranges, `\d\s\w` inside), escapes
//! (`\d\D\s\S\w\W`, `\n\r\t\f\v\a`, `\xHH`, `\uHHHH`, `\UHHHHHHHH`,
//! `\A`, `\z`, `\Z`, `^`, `$`, `\b`, `\B`, back-references `\1`-`\9`),
//! groups `(...)`, `(?:...)`, `(?P<name>...)`, `(?=...)`, `(?!...)`,
//! `(?<=...)`, `(?<!...)`, flag directives `(?imsx)` / `(?imsx:...)`,
//! alternation, and greedy/lazy quantifiers `* + ? {n} {n,} {n,m}`
//! (a trailing possessive `+` is accepted and treated as greedy).
//!
//! Approximations relative to Python's `regex` module: `\w` is
//! alphanumeric-plus-underscore (Rust `char::is_alphanumeric`, which also
//! covers most combining marks via Other_Alphabetic, but excludes
//! join-control characters), `\d` is exactly Unicode category Nd
//! (range table below), and `\s` is Python `str.isspace()` whitespace.
//! Look-around captures keep the first successful inner match only.
//! Unsupported constructs (e.g. `(?(` conditionals, `\N{...}`) are a
//! compile error (`Err` from [`Regex::new`]).

/// Unicode category Nd ranges (generated from Python `unicodedata`).
const ND_RANGES: &[(u32, u32)] = &[
    (0x30, 0x39),
    (0x660, 0x669),
    (0x6f0, 0x6f9),
    (0x7c0, 0x7c9),
    (0x966, 0x96f),
    (0x9e6, 0x9ef),
    (0xa66, 0xa6f),
    (0xae6, 0xaef),
    (0xb66, 0xb6f),
    (0xbe6, 0xbef),
    (0xc66, 0xc6f),
    (0xce6, 0xcef),
    (0xd66, 0xd6f),
    (0xde6, 0xdef),
    (0xe50, 0xe59),
    (0xed0, 0xed9),
    (0xf20, 0xf29),
    (0x1040, 0x1049),
    (0x1090, 0x1099),
    (0x17e0, 0x17e9),
    (0x1810, 0x1819),
    (0x1946, 0x194f),
    (0x19d0, 0x19d9),
    (0x1a80, 0x1a89),
    (0x1a90, 0x1a99),
    (0x1b50, 0x1b59),
    (0x1bb0, 0x1bb9),
    (0x1c40, 0x1c49),
    (0x1c50, 0x1c59),
    (0xa620, 0xa629),
    (0xa8d0, 0xa8d9),
    (0xa900, 0xa909),
    (0xa9d0, 0xa9d9),
    (0xa9f0, 0xa9f9),
    (0xaa50, 0xaa59),
    (0xabf0, 0xabf9),
    (0xff10, 0xff19),
    (0x104a0, 0x104a9),
    (0x10d30, 0x10d39),
    (0x11066, 0x1106f),
    (0x110f0, 0x110f9),
    (0x11136, 0x1113f),
    (0x111d0, 0x111d9),
    (0x112f0, 0x112f9),
    (0x11450, 0x11459),
    (0x114d0, 0x114d9),
    (0x11650, 0x11659),
    (0x116c0, 0x116c9),
    (0x11730, 0x11739),
    (0x118e0, 0x118e9),
    (0x11950, 0x11959),
    (0x11c50, 0x11c59),
    (0x11d50, 0x11d59),
    (0x11da0, 0x11da9),
    (0x11f50, 0x11f59),
    (0x16a60, 0x16a69),
    (0x16ac0, 0x16ac9),
    (0x16b50, 0x16b59),
    (0x1d7ce, 0x1d7ff),
    (0x1e140, 0x1e149),
    (0x1e2f0, 0x1e2f9),
    (0x1e4f0, 0x1e4f9),
    (0x1e950, 0x1e959),
    (0x1fbf0, 0x1fbf9),
];

/// Python `str.isspace()` for a single character.
pub(crate) fn py_isspace(c: char) -> bool {
    matches!(
        c,
        '\t'..='\r'
            | ' '
            | '\u{1c}'..='\u{1f}'
            | '\u{85}'
            | '\u{a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
    )
}

/// Python `str.isspace()`.
pub(crate) fn is_py_space(s: &str) -> bool {
    !s.is_empty() && s.chars().all(py_isspace)
}

pub(crate) fn is_nd_pub(c: char) -> bool {
    is_nd(c)
}

fn is_nd(c: char) -> bool {
    let cp = c as u32;
    ND_RANGES.iter().any(|(lo, hi)| *lo <= cp && cp <= *hi)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Digit,
    Word,
    Space,
}

fn kind_matches(kind: Kind, c: char) -> bool {
    match kind {
        Kind::Digit => is_nd(c),
        Kind::Word => c == '_' || c.is_alphanumeric(),
        Kind::Space => py_isspace(c),
    }
}

#[derive(Debug, Clone)]
struct ClassSet {
    negated: bool,
    ranges: Vec<(char, char)>,
    kinds: Vec<(Kind, bool)>, // (kind, negated)
    fold: bool,
}

impl ClassSet {
    fn test_raw(&self, c: char) -> bool {
        let inside = self.ranges.iter().any(|(lo, hi)| *lo <= c && c <= *hi)
            || self
                .kinds
                .iter()
                .any(|(k, neg)| kind_matches(*k, c) != *neg);
        inside != self.negated
    }
    fn matches(&self, c: char) -> bool {
        if self.fold {
            if self.test_raw(c) {
                return true;
            }
            for alt in c.to_lowercase().chain(c.to_uppercase()) {
                if alt != c && self.test_raw(alt) {
                    return true;
                }
            }
            false
        } else {
            self.test_raw(c)
        }
    }
}

#[derive(Debug, Clone)]
enum Ast {
    Empty,
    Literal(char, bool),
    Any { dotall: bool },
    Class(ClassSet),
    Start { multiline: bool },
    End { multiline: bool },
    StartAbs,
    EndAbs,
    WordBoundary { negated: bool },
    BackRef(usize, bool),
    Group(Option<usize>, Box<Ast>),
    Concat(Vec<Ast>),
    Alt(Vec<Ast>),
    Repeat {
        inner: Box<Ast>,
        min: usize,
        max: Option<usize>,
        greedy: bool,
    },
    LookAhead(Box<Ast>, bool),
    LookBehind(Box<Ast>, bool),
}

#[derive(Debug, Default, Clone, Copy)]
struct Flags {
    i: bool,
    s: bool,
    m: bool,
    x: bool,
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
    groups: usize,
    flags: Flags,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }
    fn peek2(&self) -> Option<char> {
        self.chars.get(self.pos + 1).copied()
    }
    fn bump(&mut self) -> Option<char> {
        let c = self.peek();
        if c.is_some() {
            self.pos += 1;
        }
        c
    }
    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn skip_x(&mut self) {
        if !self.flags.x {
            return;
        }
        loop {
            match self.peek() {
                Some(c) if c.is_whitespace() => {
                    self.pos += 1;
                }
                Some('#') => {
                    while let Some(c) = self.peek() {
                        if c == '\n' {
                            break;
                        }
                        self.pos += 1;
                    }
                }
                _ => break,
            }
        }
    }

    fn parse_alt(&mut self) -> Result<Ast, String> {
        let saved = self.flags;
        let mut branches = vec![self.parse_concat()?];
        loop {
            self.skip_x();
            if self.eat('|') {
                branches.push(self.parse_concat()?);
            } else {
                break;
            }
        }
        self.flags = saved;
        if branches.len() == 1 {
            Ok(branches.pop().unwrap())
        } else {
            Ok(Ast::Alt(branches))
        }
    }

    fn parse_concat(&mut self) -> Result<Ast, String> {
        let mut nodes = Vec::new();
        loop {
            self.skip_x();
            match self.peek() {
                None | Some(')') | Some('|') => break,
                _ => {}
            }
            let atom = self.parse_atom()?;
            nodes.push(self.parse_quantifiers(atom)?);
        }
        match nodes.len() {
            0 => Ok(Ast::Empty),
            1 => Ok(nodes.pop().unwrap()),
            _ => Ok(Ast::Concat(nodes)),
        }
    }

    fn parse_quantifiers(&mut self, mut atom: Ast) -> Result<Ast, String> {
        loop {
            // Note: no skip_x here (quantifier binds tightly); (?x) spaces
            // before a quantifier are not valid in Python either.
            let (min, max) = match self.peek() {
                Some('*') => {
                    self.pos += 1;
                    (0, None)
                }
                Some('+') => {
                    self.pos += 1;
                    (1, None)
                }
                Some('?') => {
                    self.pos += 1;
                    (0, Some(1))
                }
                Some('{') => match self.try_parse_brace_quantifier() {
                    Some(q) => q,
                    None => break,
                },
                _ => break,
            };
            let mut greedy = true;
            if self.peek() == Some('?') {
                self.pos += 1;
                greedy = false;
            } else if self.peek() == Some('+') {
                // Possessive quantifier: accepted, treated as greedy.
                self.pos += 1;
            }
            atom = Ast::Repeat {
                inner: Box::new(atom),
                min,
                max,
                greedy,
            };
        }
        Ok(atom)
    }

    fn try_parse_brace_quantifier(&mut self) -> Option<(usize, Option<usize>)> {
        let save = self.pos;
        self.pos += 1; // '{'
        let mut min_s = String::new();
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                min_s.push(c);
                self.pos += 1;
            } else {
                break;
            }
        }
        if min_s.is_empty() {
            self.pos = save;
            return None;
        }
        let min: usize = min_s.parse().ok()?;
        if self.eat('}') {
            return Some((min, Some(min)));
        }
        if !self.eat(',') {
            self.pos = save;
            return None;
        }
        let mut max_s = String::new();
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                max_s.push(c);
                self.pos += 1;
            } else {
                break;
            }
        }
        if !self.eat('}') {
            self.pos = save;
            return None;
        }
        if max_s.is_empty() {
            Some((min, None))
        } else {
            Some((min, Some(max_s.parse().ok()?)))
        }
    }

    fn parse_atom(&mut self) -> Result<Ast, String> {
        let c = self.bump().ok_or("unexpected end of pattern")?;
        match c {
            '.' => Ok(Ast::Any {
                dotall: self.flags.s,
            }),
            '^' => Ok(Ast::Start {
                multiline: self.flags.m,
            }),
            '$' => Ok(Ast::End {
                multiline: self.flags.m,
            }),
            '[' => self.parse_class(),
            '(' => self.parse_group(),
            '\\' => self.parse_escape(),
            other => Ok(Ast::Literal(other, self.flags.i)),
        }
    }

    fn parse_class(&mut self) -> Result<Ast, String> {
        let mut negated = false;
        if self.peek() == Some('^') {
            self.pos += 1;
            negated = true;
        }
        let mut set = ClassSet {
            negated,
            ranges: Vec::new(),
            kinds: Vec::new(),
            fold: self.flags.i,
        };
        let mut first = true;
        loop {
            let c = self.peek().ok_or("unterminated character class")?;
            if c == ']' && !first {
                self.pos += 1;
                break;
            }
            first = false;
            // One class item: either a char (possibly range start) or a kind.
            let item = if c == '\\' {
                self.pos += 1;
                self.parse_escape_class_item()?
            } else {
                self.pos += 1;
                ClassItem::Ch(c)
            };
            match item {
                ClassItem::Kind(kind, neg) => set.kinds.push((kind, neg)),
                ClassItem::Ch(lo) => {
                    if self.peek() == Some('-')
                        && self.chars.get(self.pos + 1).map(|&n| n != ']') == Some(true)
                    {
                        self.pos += 1; // '-'
                        let hi = if self.peek() == Some('\\') {
                            self.pos += 1;
                            match self.parse_escape_class_item()? {
                                ClassItem::Ch(ch) => ch,
                                ClassItem::Kind(_, _) => {
                                    return Err("bad character range".to_string())
                                }
                            }
                        } else {
                            self.bump().ok_or("unterminated character class")?
                        };
                        set.ranges.push((lo, hi));
                    } else {
                        set.ranges.push((lo, lo));
                    }
                }
            }
        }
        Ok(Ast::Class(set))
    }

    fn parse_escape_class_item(&mut self) -> Result<ClassItem, String> {
        // Backslash already consumed by caller.
        let c = self.bump().ok_or("trailing backslash")?;
        Ok(match c {
            'd' => ClassItem::Kind(Kind::Digit, false),
            'D' => ClassItem::Kind(Kind::Digit, true),
            's' => ClassItem::Kind(Kind::Space, false),
            'S' => ClassItem::Kind(Kind::Space, true),
            'w' => ClassItem::Kind(Kind::Word, false),
            'W' => ClassItem::Kind(Kind::Word, true),
            'b' => ClassItem::Ch('\u{8}'),
            other => ClassItem::Ch(self.escape_literal_char(other)?),
        })
    }

    fn escape_literal_char(&mut self, c: char) -> Result<char, String> {
        Ok(match c {
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'f' => '\u{c}',
            'v' => '\u{b}',
            'a' => '\u{7}',
            '0' => '\0',
            'x' => self.parse_hex(2)?,
            'u' => self.parse_hex(4)?,
            'U' => self.parse_hex(8)?,
            'N' => return Err("unsupported escape \\N".to_string()),
            other => other,
        })
    }

    fn parse_hex(&mut self, n: usize) -> Result<char, String> {
        let mut v: u32 = 0;
        for _ in 0..n {
            let c = self.bump().ok_or("bad hex escape")?;
            v = v * 16 + c.to_digit(16).ok_or("bad hex escape")?;
        }
        char::from_u32(v).ok_or_else(|| "bad hex escape".to_string())
    }

    fn parse_escape(&mut self) -> Result<Ast, String> {
        let c = self.bump().ok_or("trailing backslash")?;
        let fold = self.flags.i;
        Ok(match c {
            'd' | 'D' | 's' | 'S' | 'w' | 'W' => {
                let (kind, neg) = match c {
                    'd' => (Kind::Digit, false),
                    'D' => (Kind::Digit, true),
                    's' => (Kind::Space, false),
                    'S' => (Kind::Space, true),
                    'w' => (Kind::Word, false),
                    _ => (Kind::Word, true),
                };
                Ast::Class(ClassSet {
                    negated: false,
                    ranges: Vec::new(),
                    kinds: vec![(kind, neg)],
                    fold,
                })
            }
            'b' => Ast::WordBoundary { negated: false },
            'B' => Ast::WordBoundary { negated: true },
            'A' => Ast::StartAbs,
            'z' => Ast::EndAbs,
            'Z' => Ast::End { multiline: false },
            '1'..='9' => Ast::BackRef(c as usize - '0' as usize, fold),
            'N' => return Err("unsupported escape \\N".to_string()),
            other => Ast::Literal(self.escape_literal_char(other)?, fold),
        })
    }

    fn apply_flag_chars(&mut self, chars: &[char], negate: bool) -> Result<(), String> {
        for &f in chars {
            let val = !negate;
            match f {
                'i' => self.flags.i = val,
                's' => self.flags.s = val,
                'm' => self.flags.m = val,
                'x' => self.flags.x = val,
                'u' | 'L' | 'a' => {}
                _ => return Err(format!("unknown flag '{f}'")),
            }
        }
        Ok(())
    }

    fn parse_group(&mut self) -> Result<Ast, String> {
        // '(' already consumed.
        if self.peek() != Some('?') {
            self.groups += 1;
            let idx = self.groups;
            let saved = self.flags;
            let inner = self.parse_alt()?;
            self.flags = saved;
            if !self.eat(')') {
                return Err("unterminated group".to_string());
            }
            return Ok(Ast::Group(Some(idx), Box::new(inner)));
        }
        self.pos += 1; // '?'
        match self.peek() {
            Some(':') => {
                self.pos += 1;
                let saved = self.flags;
                let inner = self.parse_alt()?;
                self.flags = saved;
                if !self.eat(')') {
                    return Err("unterminated group".to_string());
                }
                Ok(Ast::Group(None, Box::new(inner)))
            }
            Some('=') | Some('!') => {
                let positive = self.peek() == Some('=');
                self.pos += 1;
                let saved = self.flags;
                let inner = self.parse_alt()?;
                self.flags = saved;
                if !self.eat(')') {
                    return Err("unterminated lookahead".to_string());
                }
                Ok(Ast::LookAhead(Box::new(inner), positive))
            }
            Some('<') => {
                match self.peek2() {
                    Some('=') | Some('!') => {
                        let positive = self.peek2() == Some('=');
                        self.pos += 2;
                        let saved = self.flags;
                        let inner = self.parse_alt()?;
                        self.flags = saved;
                        if !self.eat(')') {
                            return Err("unterminated lookbehind".to_string());
                        }
                        Ok(Ast::LookBehind(Box::new(inner), positive))
                    }
                    _ => {
                        // (?<name>...) named group
                        self.pos += 1; // '<'
                        self.skip_until('>')?;
                        self.groups += 1;
                        let idx = self.groups;
                        let saved = self.flags;
                        let inner = self.parse_alt()?;
                        self.flags = saved;
                        if !self.eat(')') {
                            return Err("unterminated group".to_string());
                        }
                        Ok(Ast::Group(Some(idx), Box::new(inner)))
                    }
                }
            }
            Some('P') => {
                self.pos += 1;
                if self.peek() == Some('<') {
                    self.pos += 1;
                    self.skip_until('>')?;
                    self.groups += 1;
                    let idx = self.groups;
                    let saved = self.flags;
                    let inner = self.parse_alt()?;
                    self.flags = saved;
                    if !self.eat(')') {
                        return Err("unterminated group".to_string());
                    }
                    Ok(Ast::Group(Some(idx), Box::new(inner)))
                } else {
                    Err("unsupported (?P construct".to_string())
                }
            }
            Some('#') => {
                self.pos += 1;
                self.skip_until(')')?;
                Ok(Ast::Empty)
            }
            Some('(') => Err("unsupported conditional group".to_string()),
            _ => {
                // Flag directive (?flags) or scoped group (?flags:...)
                let mut flag_chars: Vec<char> = Vec::new();
                loop {
                    match self.peek() {
                        Some(c @ ('i' | 'm' | 's' | 'x' | 'u' | 'L' | 'a')) => {
                            flag_chars.push(c);
                            self.pos += 1;
                        }
                        Some('-') => {
                            self.pos += 1;
                            // Collect negated flags into a second pass marker:
                            // handled below by splitting at '-' position.
                            let mut neg_chars: Vec<char> = Vec::new();
                            while let Some(cc @ ('i' | 'm' | 's' | 'x' | 'u' | 'L' | 'a')) =
                                self.peek()
                            {
                                neg_chars.push(cc);
                                self.pos += 1;
                            }
                            match self.peek() {
                                Some(':') => {
                                    self.pos += 1;
                                    let saved = self.flags;
                                    self.apply_flag_chars(&flag_chars, false)?;
                                    self.apply_flag_chars(&neg_chars, true)?;
                                    let inner = self.parse_alt()?;
                                    self.flags = saved;
                                    if !self.eat(')') {
                                        return Err("unterminated group".to_string());
                                    }
                                    return Ok(Ast::Group(None, Box::new(inner)));
                                }
                                Some(')') => {
                                    self.pos += 1;
                                    self.apply_flag_chars(&flag_chars, false)?;
                                    self.apply_flag_chars(&neg_chars, true)?;
                                    return Ok(Ast::Empty);
                                }
                                _ => return Err("bad flag directive".to_string()),
                            }
                        }
                        Some(':') => {
                            self.pos += 1;
                            let saved = self.flags;
                            self.apply_flag_chars(&flag_chars, false)?;
                            let inner = self.parse_alt()?;
                            self.flags = saved;
                            if !self.eat(')') {
                                return Err("unterminated group".to_string());
                            }
                            return Ok(Ast::Group(None, Box::new(inner)));
                        }
                        Some(')') => {
                            self.pos += 1;
                            self.apply_flag_chars(&flag_chars, false)?;
                            return Ok(Ast::Empty);
                        }
                        other => {
                            return Err(format!(
                                "unsupported group construct near {:?}",
                                other
                            ))
                        }
                    }
                }
            }
        }
    }

    fn skip_until(&mut self, terminator: char) -> Result<(), String> {
        while let Some(c) = self.bump() {
            if c == terminator {
                return Ok(());
            }
        }
        Err("unterminated construct".to_string())
    }
}

enum ClassItem {
    Ch(char),
    Kind(Kind, bool),
}

type Caps = Vec<Option<(usize, usize)>>;

fn char_eq(a: char, b: char, fold: bool) -> bool {
    if a == b {
        return true;
    }
    if !fold {
        return false;
    }
    a.to_lowercase().eq(b.to_lowercase())
}

fn is_word_char_at(text: &[char], idx: Option<usize>) -> bool {
    match idx {
        Some(i) => kind_matches(Kind::Word, text[i]),
        None => false,
    }
}

fn push_unique(out: &mut Vec<(usize, Caps)>, item: (usize, Caps)) {
    if !out.contains(&item) {
        out.push(item);
    }
}

fn dedupe_states(states: Vec<(usize, Caps)>) -> Vec<(usize, Caps)> {
    let mut out: Vec<(usize, Caps)> = Vec::with_capacity(states.len());
    for s in states {
        push_unique(&mut out, s);
    }
    out
}

fn repeat_enum(
    inner: &Ast,
    min: usize,
    max: Option<usize>,
    greedy: bool,
    text: &[char],
    count: usize,
    pos: usize,
    caps: &Caps,
    out: &mut Vec<(usize, Caps)>,
) {
    let can_record = count >= min;
    let can_expand = max.map(|m| count < m).unwrap_or(true);
    let record = |out: &mut Vec<(usize, Caps)>| {
        push_unique(out, (pos, caps.clone()));
    };
    if !greedy && can_record {
        record(out);
    }
    if can_expand {
        for (p2, c2) in m(inner, text, pos, caps) {
            if p2 == pos {
                if count + 1 >= min {
                    push_unique(out, (p2, c2));
                }
            } else {
                repeat_enum(inner, min, max, greedy, text, count + 1, p2, &c2, out);
            }
        }
    }
    if greedy && can_record {
        record(out);
    }
}

/// Enumerate matches of `ast` at `pos` in Python backtracking priority
/// order as `(end_pos, captures)` pairs.
fn m(ast: &Ast, text: &[char], pos: usize, caps: &Caps) -> Vec<(usize, Caps)> {
    match ast {
        Ast::Empty => vec![(pos, caps.clone())],
        Ast::Literal(c, fold) => {
            if pos < text.len() && char_eq(text[pos], *c, *fold) {
                vec![(pos + 1, caps.clone())]
            } else {
                Vec::new()
            }
        }
        Ast::Any { dotall } => {
            if pos < text.len() && (*dotall || text[pos] != '\n') {
                vec![(pos + 1, caps.clone())]
            } else {
                Vec::new()
            }
        }
        Ast::Class(set) => {
            if pos < text.len() && set.matches(text[pos]) {
                vec![(pos + 1, caps.clone())]
            } else {
                Vec::new()
            }
        }
        Ast::Start { multiline } => {
            if pos == 0 || (*multiline && pos > 0 && text[pos - 1] == '\n') {
                vec![(pos, caps.clone())]
            } else {
                Vec::new()
            }
        }
        Ast::End { multiline } => {
            let ok = if *multiline {
                pos == text.len() || (pos < text.len() && text[pos] == '\n')
            } else {
                pos == text.len() || (pos + 1 == text.len() && text[pos] == '\n')
            };
            if ok {
                vec![(pos, caps.clone())]
            } else {
                Vec::new()
            }
        }
        Ast::StartAbs => {
            if pos == 0 {
                vec![(pos, caps.clone())]
            } else {
                Vec::new()
            }
        }
        Ast::EndAbs => {
            if pos == text.len() {
                vec![(pos, caps.clone())]
            } else {
                Vec::new()
            }
        }
        Ast::WordBoundary { negated } => {
            let before = if pos == 0 {
                false
            } else {
                is_word_char_at(text, Some(pos - 1))
            };
            let after = is_word_char_at(text, if pos < text.len() { Some(pos) } else { None });
            if (before != after) != *negated {
                vec![(pos, caps.clone())]
            } else {
                Vec::new()
            }
        }
        Ast::BackRef(n, fold) => {
            match caps.get(*n).copied().flatten() {
                Some((s, e)) => {
                    let len = e - s;
                    if pos + len <= text.len()
                        && (0..len).all(|i| char_eq(text[pos + i], text[s + i], *fold))
                    {
                        vec![(pos + len, caps.clone())]
                    } else {
                        Vec::new()
                    }
                }
                None => Vec::new(),
            }
        }
        Ast::Group(idx, inner) => {
            let mut out = Vec::new();
            for (end, mut c2) in m(inner, text, pos, caps) {
                if let Some(i) = idx {
                    if *i < c2.len() {
                        c2[*i] = Some((pos, end));
                    }
                }
                push_unique(&mut out, (end, c2));
            }
            out
        }
        Ast::Concat(nodes) => {
            if let Some(first_non_zw) = nodes.iter().find(|n| !is_zero_width_ast(n)) {
                let lf = compute_lead_filter(first_non_zw);
                if !lf.matches_at(text, pos) {
                    return Vec::new();
                }
            }
            let mut states: Vec<(usize, Caps)> = vec![(pos, caps.clone())];
            for node in nodes {
                let mut next: Vec<(usize, Caps)> = Vec::new();
                for (p, c) in &states {
                    for (p2, c2) in m(node, text, *p, c) {
                        push_unique(&mut next, (p2, c2));
                    }
                }
                states = if next.len() <= 1 {
                    next
                } else {
                    dedupe_states(next)
                };
                if states.is_empty() {
                    break;
                }
            }
            states
        }
        Ast::Alt(branches) => {
            let mut out = Vec::new();
            for branch in branches {
                for item in m(branch, text, pos, caps) {
                    push_unique(&mut out, item);
                }
            }
            out
        }
        Ast::Repeat {
            inner,
            min,
            max,
            greedy,
        } => {
            let mut out = Vec::new();
            repeat_enum(inner, *min, *max, *greedy, text, 0, pos, caps, &mut out);
            out
        }
        Ast::LookAhead(inner, positive) => {
            let res = m(inner, text, pos, caps);
            if *positive {
                match res.into_iter().next() {
                    Some((_, c2)) => vec![(pos, c2)],
                    None => Vec::new(),
                }
            } else if res.is_empty() {
                vec![(pos, caps.clone())]
            } else {
                Vec::new()
            }
        }
        Ast::LookBehind(inner, positive) => {
            let (start_min, start_max) = lookbehind_start_range(inner, text, pos);
            let mut found: Option<Caps> = None;
            if start_min <= start_max {
                for s in (start_min..=start_max).rev() {
                    for (end, c2) in m(inner, text, s, caps) {
                        if end == pos {
                            found = Some(c2);
                            break;
                        }
                    }
                    if found.is_some() {
                        break;
                    }
                }
            }
            match (*positive, found) {
                (true, Some(c2)) => vec![(pos, c2)],
                (false, None) => vec![(pos, caps.clone())],
                _ => Vec::new(),
            }
        }
    }
}

/// A compiled pattern (see module docs for the supported subset).
pub(crate) struct Regex {
    ast: Ast,
    groups: usize,
    lead: LeadFilter,
}

#[derive(Debug, Clone)]
enum LeadFilter {
    Any,
    Char(char, bool),
    Class(ClassSet),
    AnyOf(Vec<LeadFilter>),
}

impl LeadFilter {
    fn matches_at(&self, text: &[char], pos: usize) -> bool {
        match self {
            LeadFilter::Any => true,
            LeadFilter::Char(c, fold) => pos < text.len() && char_eq(text[pos], *c, *fold),
            LeadFilter::Class(set) => pos < text.len() && set.matches(text[pos]),
            LeadFilter::AnyOf(opts) => opts.iter().any(|o| o.matches_at(text, pos)),
        }
    }
}

fn is_zero_width_ast(ast: &Ast) -> bool {
    matches!(
        ast,
        Ast::Empty
            | Ast::Start { .. }
            | Ast::End { .. }
            | Ast::StartAbs
            | Ast::EndAbs
            | Ast::WordBoundary { .. }
            | Ast::LookAhead(_, _)
            | Ast::LookBehind(_, _)
    )
}

fn compute_lead_filter(ast: &Ast) -> LeadFilter {
    match ast {
        Ast::Literal(c, fold) => LeadFilter::Char(*c, *fold),
        Ast::Class(set) => LeadFilter::Class(set.clone()),
        Ast::Group(_, inner) => compute_lead_filter(inner),
        Ast::Repeat { inner, min, .. } => {
            if *min >= 1 {
                compute_lead_filter(inner)
            } else {
                LeadFilter::Any
            }
        }
        Ast::Concat(nodes) => {
            for n in nodes {
                if is_zero_width_ast(n) {
                    continue;
                }
                return compute_lead_filter(n);
            }
            LeadFilter::Any
        }
        Ast::Alt(branches) => {
            let mut opts = Vec::new();
            for b in branches {
                let lf = compute_lead_filter(b);
                if matches!(lf, LeadFilter::Any) {
                    return LeadFilter::Any;
                }
                match lf {
                    LeadFilter::AnyOf(sub) => opts.extend(sub),
                    other => opts.push(other),
                }
                if opts.len() > 24 {
                    return LeadFilter::Any;
                }
            }
            if opts.is_empty() {
                LeadFilter::Any
            } else {
                LeadFilter::AnyOf(opts)
            }
        }
        _ => LeadFilter::Any,
    }
}

fn ast_char_bounds(ast: &Ast) -> (usize, Option<usize>) {
    match ast {
        Ast::Empty
        | Ast::Start { .. }
        | Ast::End { .. }
        | Ast::StartAbs
        | Ast::EndAbs
        | Ast::WordBoundary { .. }
        | Ast::LookAhead(_, _)
        | Ast::LookBehind(_, _) => (0, Some(0)),
        Ast::Literal(_, _) | Ast::Any { .. } | Ast::Class(_) => (1, Some(1)),
        Ast::Group(_, inner) => ast_char_bounds(inner),
        Ast::BackRef(_, _) => (0, None),
        Ast::Concat(nodes) => {
            let mut mn = 0usize;
            let mut mx: Option<usize> = Some(0);
            for n in nodes {
                let (a, b) = ast_char_bounds(n);
                mn = mn.saturating_add(a);
                mx = mx.and_then(|x| b.and_then(|y| x.checked_add(y)));
            }
            (mn, mx)
        }
        Ast::Alt(branches) => {
            if branches.is_empty() {
                return (0, Some(0));
            }
            let mut mn = usize::MAX;
            let mut mx: Option<usize> = Some(0);
            for b in branches {
                let (a, c) = ast_char_bounds(b);
                mn = mn.min(a);
                mx = mx.and_then(|x| c.map(|y| x.max(y)));
            }
            (if mn == usize::MAX { 0 } else { mn }, mx)
        }
        Ast::Repeat {
            inner, min, max, ..
        } => {
            let (a, b) = ast_char_bounds(inner);
            let mn = min.saturating_mul(a);
            let mx = max.and_then(|m| b.and_then(|y| m.checked_mul(y)));
            (mn, mx)
        }
    }
}

fn single_char_matches(ast: &Ast, ch: char) -> Option<bool> {
    match ast {
        Ast::Literal(c, fold) => Some(char_eq(ch, *c, *fold)),
        Ast::Any { dotall } => Some(*dotall || ch != '\n'),
        Ast::Class(set) => Some(set.matches(ch)),
        _ => None,
    }
}

fn lookbehind_start_range(inner: &Ast, text: &[char], pos: usize) -> (usize, usize) {
    let (mn, mx) = ast_char_bounds(inner);
    let end_s = pos.saturating_sub(mn);
    if let Some(m_max) = mx {
        return (pos.saturating_sub(m_max), end_s);
    }
    if let Ast::Concat(nodes) = inner {
        if let Some(Ast::Repeat {
            inner: tail,
            min: 0,
            max: None,
            ..
        }) = nodes.last()
        {
            if single_char_matches(tail, ' ').is_some() {
                let mut prefix_max: Option<usize> = Some(0);
                for n in &nodes[..nodes.len() - 1] {
                    let (_, b) = ast_char_bounds(n);
                    prefix_max = prefix_max.and_then(|x| b.and_then(|y| x.checked_add(y)));
                }
                if let Some(pmx) = prefix_max {
                    let mut k = pos;
                    while k > 0 && single_char_matches(tail, text[k - 1]) == Some(true) {
                        k -= 1;
                    }
                    return (k.saturating_sub(pmx), end_s);
                }
            }
        }
    }
    (0, end_s)
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub(crate) struct Match {
    /// Capture spans as char indices (group 0 = whole match).
    pub caps: Vec<Option<(usize, usize)>>,
    caps_bytes: Vec<Option<(usize, usize)>>,
    text_len: usize,
}

#[allow(dead_code)]
impl Match {
    pub fn group(&self, i: usize) -> Option<(usize, usize)> {
        self.caps.get(i).copied().flatten()
    }
    pub fn group_text<'a>(&self, text: &'a str, i: usize) -> Option<&'a str> {
        self.caps_bytes.get(i).copied().flatten().map(|(s, e)| &text[s..e])
    }
    pub fn whole_text<'a>(&self, text: &'a str) -> &'a str {
        &text[self.start_byte()..self.end_byte()]
    }
    pub fn start_byte(&self) -> usize {
        self.caps_bytes[0].map(|(s, _)| s).unwrap_or(0)
    }
    pub fn end_byte(&self) -> usize {
        self.caps_bytes[0].map(|(_, e)| e).unwrap_or(self.text_len)
    }
}

fn char_to_byte_maps(text: &str) -> (Vec<char>, Vec<usize>) {
    let mut chars = Vec::new();
    let mut byte_of = Vec::with_capacity(text.len() + 1);
    for (b, c) in text.char_indices() {
        byte_of.push(b);
        chars.push(c);
    }
    byte_of.push(text.len());
    (chars, byte_of)
}

impl Regex {
    pub fn new(pattern: &str) -> Result<Self, String> {
        Self::with_flags(pattern, false)
    }

    pub fn with_dotall(pattern: &str, dotall: bool) -> Result<Self, String> {
        Self::with_flags(pattern, dotall)
    }

    fn with_flags(pattern: &str, dotall: bool) -> Result<Self, String> {
        let mut parser = Parser {
            chars: pattern.chars().collect(),
            pos: 0,
            groups: 0,
            flags: Flags {
                s: dotall,
                ..Default::default()
            },
        };
        let ast = parser.parse_alt()?;
        if parser.pos != parser.chars.len() {
            return Err(format!(
                "unexpected pattern content at {}",
                parser.pos
            ));
        }
        let lead = compute_lead_filter(&ast);
        Ok(Regex {
            ast,
            groups: parser.groups,
            lead,
        })
    }

    fn make_match(
        &self,
        text: &str,
        _chars: &[char],
        byte_of: &[usize],
        start_char: usize,
        end_char: usize,
        caps: &Caps,
    ) -> Match {
        let mut caps_bytes: Vec<Option<(usize, usize)>> = caps
            .iter()
            .map(|o| o.map(|(s, e)| (byte_of[s], byte_of[e])))
            .collect();
        caps_bytes[0] = Some((byte_of[start_char], byte_of[end_char]));
        Match {
            caps: caps.clone(),
            caps_bytes,
            text_len: text.len(),
        }
    }

    fn empty_caps(&self) -> Caps {
        vec![None; self.groups + 1]
    }

    fn find_from_chars(
        &self,
        text: &str,
        chars: &[char],
        byte_of: &[usize],
        start_char: usize,
    ) -> Option<(usize, usize, Match)> {
        let empty = self.empty_caps();
        for s in start_char..=chars.len() {
            if !self.lead.matches_at(chars, s) {
                continue;
            }
            let results = m(&self.ast, chars, s, &empty);
            if let Some((end, caps)) = results.into_iter().next() {
                let mat = self.make_match(text, chars, byte_of, s, end, &caps);
                return Some((s, end, mat));
            }
        }
        None
    }

    /// Search for the pattern anywhere in `text` starting at or after
    /// byte offset `start_byte`.
    pub fn find_from(&self, text: &str, start_byte: usize) -> Option<Match> {
        let (chars, byte_of) = char_to_byte_maps(text);
        let start_char = byte_of
            .iter()
            .position(|&b| b >= start_byte)
            .unwrap_or(chars.len());
        self.find_from_chars(text, &chars, &byte_of, start_char)
            .map(|(_, _, mat)| mat)
    }

    /// Attempt a match anchored at byte offset `pos_byte` (the equivalent
    /// of Python `pattern.match(text)` when `pos_byte == 0`).
    pub fn captures_at(&self, text: &str, pos_byte: usize) -> Option<Match> {
        let (chars, byte_of) = char_to_byte_maps(text);
        let s = byte_of
            .iter()
            .position(|&b| b == pos_byte)
            .unwrap_or(chars.len());
        if !self.lead.matches_at(&chars, s) {
            return None;
        }
        let results = m(&self.ast, &chars, s, &self.empty_caps());
        results
            .into_iter()
            .next()
            .map(|(end, caps)| self.make_match(text, &chars, &byte_of, s, end, &caps))
    }

    /// Search (Python `pattern.search`).
    pub fn captures(&self, text: &str) -> Option<Match> {
        self.find_from(text, 0)
    }

    /// Full match (Python `pattern.fullmatch`).
    pub fn fullmatch(&self, text: &str) -> Option<Match> {
        let (chars, byte_of) = char_to_byte_maps(text);
        if !self.lead.matches_at(&chars, 0) {
            return None;
        }
        let results = m(&self.ast, &chars, 0, &self.empty_caps());
        for (end, caps) in results {
            if end == chars.len() {
                return Some(self.make_match(text, &chars, &byte_of, 0, end, &caps));
            }
        }
        None
    }

    #[allow(dead_code)]
    pub fn is_match(&self, text: &str) -> bool {
        self.captures(text).is_some()
    }

    pub fn is_fullmatch(&self, text: &str) -> bool {
        self.fullmatch(text).is_some()
    }

    /// Non-overlapping matches (Python `pattern.finditer`), advancing one
    /// character after an empty match.
    pub fn find_iter(&self, text: &str) -> Vec<Match> {
        let (chars, byte_of) = char_to_byte_maps(text);
        let mut out = Vec::new();
        let mut pos_char = 0usize;
        while pos_char <= chars.len() {
            let (s, e, mat) = match self.find_from_chars(text, &chars, &byte_of, pos_char) {
                Some(res) => res,
                None => break,
            };
            out.push(mat);
            if e > s {
                pos_char = e;
                if pos_char == chars.len() {
                    break;
                }
            } else {
                if e == chars.len() {
                    break;
                }
                pos_char = e + 1;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basics() {
        let re = Regex::new(r"[।॥\n,;]+").unwrap();
        assert!(re.is_fullmatch("।"));
        assert!(re.is_fullmatch("॥"));
        assert!(re.is_fullmatch("\n"));
        assert!(!re.is_fullmatch("a"));
        assert!(!re.is_fullmatch("।a"));

        let skip = Regex::new(r"\+\+\+\((.+?)\)\+\+\+").unwrap();
        let mt = skip.captures("x+++(abc)+++y").unwrap();
        assert_eq!(mt.group_text("x+++(abc)+++y", 1), Some("abc"));
        assert!(skip.captures_at("+++(abc)+++", 0).is_some());
        assert!(skip.captures_at("x+++(abc)+++", 0).is_none());
        let fm = skip.fullmatch("+++(abc)+++").unwrap();
        assert_eq!(fm.group_text("+++(abc)+++", 1), Some("abc"));

        let lb = Regex::new(r"(?<=[abc]+)x").unwrap();
        assert!(lb.is_match("bcx"));
        assert!(!lb.is_match("dx"));

        let neg = Regex::new(r"a(?!b)").unwrap();
        assert!(neg.is_match("ac"));
        assert!(!neg.is_match("ab"));

        let back = Regex::new(r"(ab)\1").unwrap();
        assert!(back.is_match("abab"));
        assert!(!back.is_match("abac"));

        let lazy = Regex::new(r"<(.*?)>").unwrap();
        let mt = lazy.captures("<a><b>").unwrap();
        assert_eq!(mt.group_text("<a><b>", 1), Some("a"));
    }
}
