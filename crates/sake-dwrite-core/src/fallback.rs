//! 書体に無い文字の代わりの書体を決める規則 (IDWriteFontFallback::MapCharacters) の、ゲストのメモリに触れない部分。
//!
//! Windows 実機 (guest/dwfall.golden・dwfallrun.golden と、全ての文字の表 guest/dwfallmap.golden) に一致する規則:
//! - 前の文字とつながる文字 (結合する文字と、ZWJ などのつなぐ文字の後の文字) は、選んだ書体が持つ限り、他の決まりに関わらず続く。異体字の選択は
//!   書体が持たなくても続く ([`Bond`]。guest/dwfalljoin.golden)。
//! - もとの家族が集まりに在って初めの文字を持てば、その家族の中で同じ書体が選ばれる文字が続く限りを覆う。
//! - 他は、言語ごとの表で文字の組を引く。同じ組の、もとの家族に無い、組の家族の中で同じ書体が選ばれる文字が続く限りを、組の家族が覆う。家族の無い組は
//!   書体を答えない。
//! - 片方だけの代用対は一つの文字として組を引く。
//! - 文字列は、初めの答えが範囲を全て持てば一度だけ尋ねる。他は、持っている残りが二つより短くなるごとに、読む所から尋ね直す ([`Walk`])。

use sake_save::Save;
use crate::groups::group_at;

pub mod covering;
#[cfg(kani)]
mod proofs;
mod tongue;
mod walk;

pub use tongue::tongue;
pub use walk::{First, Halt, Walk};

/// 組の文字の、前と後ろの文字とのつながり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bond {
    /// 結合しない文字。同じ組の文字に続く。
    Own,
    /// 結合する文字。前の文字の書体が持てば続く。
    Mark {
        /// 初めに在るとき、後に続く組。
        lead: Option<usize>,
        /// 後の文字も、書体が持てば続くか (ZWJ など)。
        glue: bool,
    },
    /// 前の文字の書体に無くても続く、結合する文字 (異体字の選択)。
    Always {
        /// 初めに在るとき、後に続く組。
        lead: Option<usize>,
        /// 後に続かない組。
        apart: &'static [usize],
    },
}

/// 文字の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Group {
    /// 組の家族の、`Fallbacks::stands` の番号 (書体を答えない組は `None`)。
    pub stand: Option<usize>,
    /// つながり方。
    pub bond: Bond,
}

/// 前の文字とのつながり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// つながらない。
    Free,
    /// 書体が持てば続く。
    Held,
    /// 書体に無くても続く。
    Kept,
}

/// 隣り合う二つの文字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Neighbors {
    /// 前の文字。
    pub before: u32,
    /// すぐ後の文字。
    pub now: u32,
}

/// 範囲の初めの文字の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opening {
    /// 後に続く、結合しない文字の組。
    pub key: Option<usize>,
    /// 組の家族。
    pub stand: Option<usize>,
}

/// 一つの言語の、文字の組の表。
#[derive(Debug, PartialEq, Eq)]
pub struct Language {
    /// 文字の順の、隙間の無い範囲: 初めの文字の下に組の番号を置いた語 (little endian)。
    pub runs: &'static [u8],
    /// 組。
    pub groups: &'static [Group],
}

impl Language {
    /// 文字 `point` の組の番号と組。
    ///
    /// # 契約
    /// - 拒む: 表に無い文字なら `None`
    /// - 後: 文字は必ずどれかの組に入る @test(every_character_has_a_group)
    #[must_use]
    pub fn group(&self, point: u32) -> Option<(usize, Group)> {
        let number = group_at(self.runs.as_chunks().0, point)?;
        Some((number, *self.groups.get(number)?))
    }

    /// 文字 `point` で始まる範囲の組。
    ///
    /// # 契約
    /// - 後: 結合しない文字なら自分の組、結合する文字なら後に続く組 @kani(dwrite_fallback_links) @test(sake::guests dwfalljoin::the_default_host_matches_windows)
    #[must_use]
    pub fn opening(&self, point: u32) -> Opening {
        let Some((number, group)) = self.group(point) else { return Opening { key: None, stand: None } };
        let key = match group.bond {
            Bond::Own => Some(number),
            Bond::Mark { lead, .. } | Bond::Always { lead, .. } => lead,
        };
        Opening { key, stand: group.stand }
    }

    /// 文字 `before` のすぐ後の文字 `now` のつながり。
    ///
    /// # 契約
    /// - 後: 異体字の選択は [`Link::Kept`]、他の結合する文字と、つなぐ文字の後の文字は [`Link::Held`]、他は [`Link::Free`] @kani(dwrite_fallback_links) @test(sake::guests dwfalljoin::the_default_host_matches_windows)
    #[must_use]
    pub fn link(&self, Neighbors { before, now }: Neighbors) -> Link {
        match (self.group(before).map(|(_, group)| group.bond), self.group(now).map(|(_, group)| group.bond)) {
            (_, Some(Bond::Always { .. })) => Link::Kept,
            (_, Some(Bond::Mark { .. })) | (Some(Bond::Mark { glue: true, .. }), _) => Link::Held,
            (_, Some(Bond::Own) | None) => Link::Free,
        }
    }

    /// `opening` で始まる範囲の、文字 `before` のすぐ後の文字 `now` が、組として続くか (書体が持つかは見ない)。
    ///
    /// # 契約
    /// - 後: つながらない文字は組が同じなら真。つながる文字は組に家族が在れば真、無ければ組が同じか、異体字の選択で `apart` の組でなければ真 @kani(dwrite_fallback_links) @test(sake::guests dwfalljoin::the_default_host_matches_windows)
    #[must_use]
    pub fn follows(&self, opening: Opening, neighbors: Neighbors) -> bool {
        let now = neighbors.now;
        let same = opening.key.is_some() && self.opening(now).key == opening.key;
        match self.link(neighbors) {
            Link::Free => same,
            Link::Held => opening.stand.is_some() || same,
            Link::Kept => {
                let Some((_, Group { bond: Bond::Always { apart, .. }, .. })) = self.group(now) else { return true };
                opening.key.is_none_or(|key| !apart.contains(&key))
            }
        }
    }
}

/// 代わりの家族の一つの書体に無い文字。
#[derive(Debug, PartialEq, Eq)]
pub struct Lack {
    /// 家族の中の番号 (IDWriteFontList::GetFont)。
    pub font: u32,
    /// 無い文字の範囲の、入る所と出る所の文字の並び (little endian)。
    pub edges: &'static [u8],
}

/// 代わりの家族。
#[derive(Debug, PartialEq, Eq)]
pub struct Stand {
    /// 家族の名前。
    pub name: &'static str,
    /// 模倣していない書体ごとの、無い文字。
    pub lacks: &'static [Lack],
}

/// 一つの機械の表。
#[derive(Debug, PartialEq, Eq)]
pub struct Fallbacks {
    /// 言語 ([`Tongue`] の順)。
    pub languages: [Language; 6],
    /// 代わりの家族。
    pub stands: &'static [Stand],
}

/// 表の言語。並びは build/dwfall.rs の `LOCALES` の順。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Tongue {
    /// 下のどれでもない言語。
    Other,
    /// 日本語。
    Japanese,
    /// 中国語の簡体字。
    Simplified,
    /// 中国語の繁体字。
    Traditional,
    /// 韓国語。
    Korean,
    /// 香港の中国語。
    HongKong,
}

impl Fallbacks {
    /// 言語 `tongue` の表。
    ///
    /// # 契約
    /// - 後: 並びの、その言語の所 @test(sake::guests dwfall::the_default_host_matches_windows)
    #[must_use]
    pub const fn language(&self, tongue: Tongue) -> &Language {
        let [other, japanese, simplified, traditional, korean, hong_kong] = &self.languages;
        match tongue {
            Tongue::Other => other,
            Tongue::Japanese => japanese,
            Tongue::Simplified => simplified,
            Tongue::Traditional => traditional,
            Tongue::Korean => korean,
            Tongue::HongKong => hong_kong,
        }
    }
}

include!(concat!(env!("OUT_DIR"), "/dwfall_table.rs"));

#[cfg(test)]
mod tests;
