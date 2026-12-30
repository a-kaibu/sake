//! Isla が書き出す SMT-LIB の式を、Rust の式に変える。
//!
//! 式は全ての値について成り立つので、参照実行器の結果と等しいことを Kani で示せば、その語の実行が全ての値で公式の仕様と一致する。
//! 知らない式に会えば、読み飛ばさずに失敗する。

use std::collections::{BTreeMap, BTreeSet};

mod node;

pub use self::node::{Node, parse};

/// Rust の式。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Term {
    pub text: String,
    /// ビットの数。真偽値には無い。
    pub width: Option<u32>,
}

/// 幅を収める最も小さい Rust の型の幅。
pub fn native(width: u32) -> u32 {
    width.next_power_of_two().max(8)
}

fn literal(value: u128, width: u32) -> String {
    format!("{value:#x}_u{}", native(width))
}

/// 下の `width` 桁だけを残す。
fn masked(text: &str, width: u32) -> String {
    let size = native(width);
    if width == size { text.to_owned() } else { format!("({text} & {})", literal((1 << width) - 1, width)) }
}

/// 上の桁の無い式の型を変える。
fn convert(text: &str, width: u32, to: u32) -> String {
    if native(width) == native(to) { text.to_owned() } else { format!("({text} as u{})", native(to)) }
}

/// 符号つきの i128 としての値。
fn signed(text: &str, width: u32) -> String {
    format!("signed({}, {width})", convert(text, width, 128))
}

const fn bits(text: String, width: u32) -> Term {
    Term { text, width: Some(width) }
}

const fn truth(text: String) -> Term {
    Term { text, width: None }
}

/// 全体を囲む括弧を外す。
pub fn bare(text: &str) -> &str {
    let mut depth = 0_u32;
    for (at, c) in text.char_indices() {
        depth = match c {
            '(' => depth + 1,
            ')' => depth.saturating_sub(1),
            _ => depth,
        };
        if depth == 0 {
            return if c == ')' && at + 1 == text.len() { text.strip_prefix('(').and_then(|text| text.strip_suffix(')')).unwrap_or(text) } else { text };
        }
    }
    text
}

/// ビットの並びの定数 (`#x..`、`#b..`、`(_ bvN 幅)`) の値と幅。
fn constant(node: &Node) -> Option<(u128, u32)> {
    match node {
        Node::Atom(atom) => {
            let (radix, digit, digits) = atom.strip_prefix("#x").map(|digits| (16, 4, digits)).or_else(|| atom.strip_prefix("#b").map(|digits| (2, 1, digits)))?;
            Some((u128::from_str_radix(digits, radix).ok()?, digits.bytes().fold(0, |width, _| width + digit)))
        }
        Node::List(items) => {
            let [head, value, width] = items.as_slice() else { return None };
            let value = value.atom()?.strip_prefix("bv")?.parse::<u128>().ok().filter(|_| head.atom() == Some("_"))?;
            let width = width.atom()?.parse().ok()?;
            Some((if width < 128 { value & ((1_u128 << width) - 1) } else { value }, width))
        }
    }
}

/// 名前の付いた値。
#[derive(Default)]
pub struct Scope {
    /// ビットの並びなら幅、真偽値なら `None`。
    widths: BTreeMap<String, Option<u32>>,
    /// 0 で広げた式の名前。
    widened: BTreeSet<String>,
}

impl Scope {
    /// 幅 `width` の、どんな値も取る名前を足す。
    pub fn declare(&mut self, name: &str, width: u32) {
        self.widths.insert(name.to_owned(), Some(width));
    }

    /// 式 `node` に名前を付けて、Rust の式を返す。
    pub fn define(&mut self, name: &str, node: &Node) -> Result<String, String> {
        let Term { text, width } = self.term(node)?;
        self.widths.insert(name.to_owned(), width);
        if self.natural(node) {
            self.widened.insert(name.to_owned());
        }
        Ok(text)
    }

    /// 符号つきで読んでも負にならないと分かる式か (0 で広げた式)。
    fn natural(&self, node: &Node) -> bool {
        let widened = |head: &Node| matches!(head.indexed(), Some(("zero_extend", numbers)) if numbers.first().is_some_and(|by| *by > 0));
        node.atom().is_some_and(|name| self.widened.contains(name)) || node.list().first().is_some_and(widened)
    }

    /// ビットの並びの式。
    pub fn word(&self, node: &Node) -> Result<(String, u32), String> {
        let term = self.term(node)?;
        term.width.map(|width| (term.text, width)).ok_or_else(|| format!("真偽値である: {node:?}"))
    }

    /// 真偽値の式。
    pub fn truth(&self, node: &Node) -> Result<String, String> {
        let term = self.term(node)?;
        if term.width.is_none() { Ok(term.text) } else { Err(format!("真偽値でない: {node:?}")) }
    }

    /// 同じ種類の二つの式。
    fn pair(&self, a: &Node, b: &Node) -> Result<(String, String, Option<u32>), String> {
        let (first, second) = (self.term(a)?, self.term(b)?);
        if first.width == second.width { Ok((first.text, second.text, first.width)) } else { Err(format!("幅が違う: {a:?} {b:?}")) }
    }

    /// 式 `node` の Rust の式。
    pub fn term(&self, node: &Node) -> Result<Term, String> {
        let unknown = || format!("知らない式 {node:?}");
        if let Some((value, width)) = constant(node) {
            return Ok(bits(literal(value, width), width));
        }
        match node {
            Node::Atom(atom) => self.leaf(atom),
            Node::List(items) => {
                let [head, items @ ..] = items.as_slice() else { return Err(unknown()) };
                match (head.indexed(), head.atom(), items) {
                    (Some((name, numbers)), _, [item]) => self.cut(head, name, &numbers, item)?.ok_or_else(unknown),
                    (None, Some(name), items) => self.apply(name, items)?.ok_or_else(unknown),
                    _ => Err(unknown()),
                }
            }
        }
    }

    /// 真偽の定数か名前。
    fn leaf(&self, atom: &str) -> Result<Term, String> {
        if ["true", "false"].contains(&atom) {
            return Ok(truth(atom.to_owned()));
        }
        let width = self.widths.get(atom).ok_or_else(|| format!("知らない名前 {atom}"))?;
        Ok(Term { text: atom.to_owned(), width: *width })
    }

    /// `((_ name numbers...) item)`: 桁を取り出すか、広げる。
    fn cut(&self, head: &Node, name: &str, numbers: &[u32], item: &Node) -> Result<Option<Term>, String> {
        Ok(Some(match (name, numbers) {
            ("extract", &[high, low]) => {
                if let [sum, items @ ..] = item.list()
                    && low == 0
                    && sum.atom().is_some_and(|sum| ["bvadd", "bvsub", "bvmul"].contains(&sum))
                {
                    // 和・差・積の下位は、項の下位だけで決まる。先に切り詰めれば、証明器の掛け算の回路が小さくなる。
                    let items = items.iter().map(|item| Node::List(vec![head.clone(), item.clone()]));
                    return self.term(&Node::List(std::iter::once(sum.clone()).chain(items).collect())).map(Some);
                }
                if let [wide, inner] = item.list()
                    && matches!(wide.indexed(), Some(("zero_extend" | "sign_extend", _)))
                {
                    // 広げる前の桁だけを取るなら、広げない。
                    let (inner, width) = self.word(inner)?;
                    if low == 0 && high + 1 == width {
                        return Ok(Some(bits(inner, width)));
                    }
                }
                let (value, width) = self.word(item)?;
                let wanted = high - low + 1;
                let narrow = convert(&if low == 0 { value } else { format!("({value} >> {low})") }, width, wanted);
                bits(if low == 0 && wanted == width { narrow } else { masked(&narrow, wanted) }, wanted)
            }
            ("zero_extend", &[by]) => {
                let (value, width) = self.word(item)?;
                bits(convert(&value, width, width + by), width + by)
            }
            ("sign_extend", &[by]) => {
                let (value, width) = self.word(item)?;
                let wide = width + by;
                bits(masked(&format!("({} as u{})", signed(&value, width), native(wide)), wide), wide)
            }
            _ => return Ok(None),
        }))
    }

    /// `(name items...)`。
    fn apply(&self, name: &str, items: &[Node]) -> Result<Option<Term>, String> {
        let joined = |with: &str| Ok::<_, String>(truth(format!("({})", items.iter().map(|item| self.truth(item)).collect::<Result<Vec<_>, _>>()?.join(with))));
        Ok(Some(match (name, items) {
            ("ite", [condition, a, b]) => {
                let (condition, (a, b, width)) = (self.truth(condition)?, self.pair(a, b)?);
                Term { text: format!("(if {condition} {{ {a} }} else {{ {b} }})"), width }
            }
            ("=", [a, b]) => {
                let (a, b, _) = self.pair(a, b)?;
                truth(format!("({a} == {b})"))
            }
            ("and", _) => joined(" && ")?,
            ("or", _) => joined(" || ")?,
            ("not", [item]) => truth(format!("(!{})", self.truth(item)?)),
            ("concat", [high, low]) => self.concat(high, low)?,
            ("bvnot", [item]) => {
                let (value, width) = self.word(item)?;
                bits(masked(&format!("(!{value})"), width), width)
            }
            (_, [a, b]) => return self.compute(name, a, b),
            _ => return Ok(None),
        }))
    }

    fn concat(&self, high: &Node, low: &Node) -> Result<Term, String> {
        // 同じ 1 ビットを並べたものは、符号を広げた形。
        let (mut repeated, mut last) = (1, low);
        while let [name, again, rest] = last.list()
            && name.atom() == Some("concat")
            && again == high
        {
            (repeated, last) = (repeated + 1, rest);
        }
        let (mut value, mut width) = self.word(high)?;
        if width == 1 && repeated > 1 {
            (value, width) = (masked(&format!("({} as u{})", signed(&value, 1), native(repeated)), repeated), repeated);
        } else {
            last = low;
        }
        let (low, other) = self.word(last)?;
        let wide = width + other;
        Ok(bits(format!("(({} << {other}) | {})", convert(&value, width, wide), convert(&low, other, wide)), wide))
    }

    /// ビットの並びの二項の演算。
    fn compute(&self, name: &str, first: &Node, second: &Node) -> Result<Option<Term>, String> {
        let (a, b, width) = self.pair(first, second)?;
        let Some(width) = width else { return Ok(None) };
        let constant = constant(second).map(|(value, _)| value);
        let word = |text: &str| Some(bits(masked(text, width), width));
        let shifted = |by: &str| match constant {
            Some(count) if count >= u128::from(width) => Some(bits(literal(0, width), width)),
            Some(0) => Some(bits(a.clone(), width)),
            Some(count) => word(&format!("({a} {by} {count})")),
            None => word(&format!("(if {b} < {width} {{ {a} {by} {b} }} else {{ 0 }})")),
        };
        let ordered = |by: &str| Some(truth(format!("({} {by} {})", signed(&a, width), signed(&b, width))));
        let plain = |by: &str| format!("({a} {by} {b})");
        Ok(match name {
            "bvand" => Some(bits(plain("&"), width)),
            "bvor" => Some(bits(plain("|"), width)),
            "bvxor" => Some(bits(plain("^"), width)),
            "bvadd" => word(&format!("{a}.wrapping_add({b})")),
            "bvsub" => word(&format!("{a}.wrapping_sub({b})")),
            "bvmul" => word(&format!("{a}.wrapping_mul({b})")),
            "bvslt" => ordered("<"),
            "bvsle" => ordered("<="),
            "bvsgt" => ordered(">"),
            "bvsge" => ordered(">="),
            "bvult" => Some(truth(plain("<"))),
            "bvule" => Some(truth(plain("<="))),
            "bvugt" => Some(truth(plain(">"))),
            "bvuge" => Some(truth(plain(">="))),
            "bvshl" => shifted("<<"),
            "bvlshr" => shifted(">>"),
            "bvashr" => word(&format!("(({} >> (if {b} < {width} {{ {b} }} else {{ {} }})) as u{})", signed(&a, width), width - 1, native(width))),
            // 正の 2 の冪で割った余りはビットの積になる (証明器に割り算の回路を作らせない)。
            "bvsrem" => match constant.filter(|by| by.is_power_of_two() && *by < 1 << (width - 1)) {
                Some(by) if self.natural(first) => Some(bits(format!("({a} & {})", literal(by - 1, width)), width)),
                _ => word(&format!("(({} % {}) as u{})", signed(&a, width), signed(&b, width), native(width))),
            },
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests;
