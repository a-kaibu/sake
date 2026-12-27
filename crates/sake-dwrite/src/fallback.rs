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
use sake_dwrite_core::groups::group_at;

mod tongue;

pub(super) use tongue::tongue;

mod walk;

pub(super) use walk::{Halt, Walk};

/// 組の文字の、前と後ろの文字とのつながり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Bond {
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
pub(super) struct Group {
    /// 組の家族の、`Fallbacks::stands` の番号 (書体を答えない組は `None`)。
    pub(super) stand: Option<usize>,
    /// つながり方。
    pub(super) bond: Bond,
}

/// 前の文字とのつながり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Link {
    /// つながらない。
    Free,
    /// 書体が持てば続く。
    Held,
    /// 書体に無くても続く。
    Kept,
}

/// 範囲の初めの文字の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Opening {
    /// 後に続く、結合しない文字の組。
    pub(super) key: Option<usize>,
    /// 組の家族。
    pub(super) stand: Option<usize>,
}

/// 一つの言語の、文字の組の表。
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Language {
    /// 文字の順の、隙間の無い範囲: 初めの文字の下に組の番号を置いた語 (little endian)。
    pub(super) runs: &'static [u8],
    /// 組。
    pub(super) groups: &'static [Group],
}

impl Language {
    /// 文字 `point` の組の番号と組。
    ///
    /// # 契約
    /// - 拒む: 表に無い文字なら `None`
    /// - 後: 文字は必ずどれかの組に入る @test(every_character_has_a_group)
    pub(super) fn group(&self, point: u32) -> Option<(usize, Group)> {
        let number = group_at(self.runs.as_chunks().0, point)?;
        Some((number, *self.groups.get(number)?))
    }

    /// 文字 `point` で始まる範囲の組。
    ///
    /// # 契約
    /// - 後: 結合しない文字なら自分の組、結合する文字なら後に続く組 @kani(dwrite_fallback_links) @test(sake::guests dwfalljoin::the_default_host_matches_windows)
    pub(super) fn opening(&self, point: u32) -> Opening {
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
    pub(super) fn link(&self, before: u32, now: u32) -> Link {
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
    pub(super) fn follows(&self, opening: Opening, before: u32, now: u32) -> bool {
        let same = opening.key.is_some() && self.opening(now).key == opening.key;
        match self.link(before, now) {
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
pub(super) struct Lack {
    /// 家族の中の番号 (IDWriteFontList::GetFont)。
    pub(super) font: u32,
    /// 無い文字の範囲の、入る所と出る所の文字の並び (little endian)。
    pub(super) edges: &'static [u8],
}

/// 代わりの家族。
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Stand {
    /// 家族の名前。
    pub(super) name: &'static str,
    /// 模倣していない書体ごとの、無い文字。
    pub(super) lacks: &'static [Lack],
}

/// 一つの機械の表。
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Fallbacks {
    /// 言語 ([`Tongue`] の順)。
    pub(super) languages: [Language; 6],
    /// 代わりの家族。
    pub(super) stands: &'static [Stand],
}

/// 表の言語。並びは build/dwfall.rs の `LOCALES` の順。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Tongue {
    /// 下のどれでもない言語。
    #[save(1)]
    Other,
    /// 日本語。
    #[save(2)]
    Japanese,
    /// 中国語の簡体字。
    #[save(3)]
    Simplified,
    /// 中国語の繁体字。
    #[save(4)]
    Traditional,
    /// 韓国語。
    #[save(5)]
    Korean,
    /// 香港の中国語。
    #[save(6)]
    HongKong,
}

impl Fallbacks {
    /// 言語 `tongue` の表。
    ///
    /// # 契約
    /// - 後: 並びの、その言語の所 @test(sake::guests dwfall::the_default_host_matches_windows)
    pub(super) const fn language(&self, tongue: Tongue) -> &Language {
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
mod tests {
    use super::{Halt, JAPANESE_FALLBACK, Tongue, WESTERN_FALLBACK, Walk, tongue};

    /// 地域の名前の、言語の表。どれも Windows 実機で、全ての文字の表のどれと同じかを測った。
    #[test]
    fn locale_names_choose_the_measured_tables() {
        let of = |name: &str| tongue(&name.encode_utf16().collect::<Vec<_>>());
        assert_eq!(["en-us", "zh", "zh-us", "jav", "en-jp", "x-ja", "fr-fr", ""].map(of), [Tongue::Other; 8]);
        assert_eq!(["ja", "ja-jp", "ja_jp"].map(of), [Tongue::Japanese; 3]);
        assert_eq!(["ko", "ko-kr"].map(of), [Tongue::Korean; 2]);
        assert_eq!(["zh-hans", "zh-hans-hk", "zh-cn", "zh-sg"].map(of), [Tongue::Simplified; 4]);
        assert_eq!(["zh-hant", "zh-tw", "zh-mo", "zh-hk_x"].map(of), [Tongue::Traditional; 4]);
        assert_eq!(["zh-hk", "zh-hk-x"].map(of), [Tongue::HongKong; 2]);
    }

    /// 二つの機械の表は、全ての文字に組を持ち、組の家族は表の中にある。
    #[test]
    fn every_character_has_a_group() {
        for machine in [&WESTERN_FALLBACK, &JAPANESE_FALLBACK] {
            for language in &machine.languages {
                for point in 0..=0x10_FFFF {
                    let group = language.group(point);
                    assert!(group.is_some_and(|(_, group)| group.stand.is_none_or(|stand| stand < machine.stands.len())), "{point:x}");
                }
            }
        }
    }

    /// 文字列 `text` の `start` からを、一度に `chunk` 単位まで答えて `walk` を終わりまで辿らせ、尋ねられた位置を並べる。
    fn asked<T>(text: &[u16], start: usize, chunk: usize, walk: impl Fn(Walk<'_>) -> Result<T, Halt>) -> (Vec<usize>, Option<T>) {
        let (mut answers, mut asked) = (Vec::new(), Vec::new());
        loop {
            let done = match Walk::new(&answers, text.len().strict_sub(start)) {
                Ok(begun) => walk(begun),
                Err(halt) => Err(halt),
            };
            match done {
                Ok(done) => return (asked, Some(done)),
                Err(Halt::Text(at)) => {
                    let at = at.strict_add(start);
                    asked.push(at);
                    answers.push(text[at..].iter().take(chunk).copied().collect());
                }
                Err(Halt::Locale | Halt::End(_)) => return (asked, None),
            }
        }
    }

    /// [`asked`] の、一度に答える単位が 1 と 2 と 3 のとき。
    fn thrice(text: &[u16], start: usize, walk: impl Fn(Walk<'_>) -> Result<usize, Halt>) -> [(Vec<usize>, Option<usize>); 3] {
        [1, 2, 3].map(|chunk| asked(text, start, chunk, &walk))
    }

    /// 渡す側の呼ばれる順は guest/dwfall.golden の chunk と同じ。
    #[test]
    fn a_source_is_asked_as_windows_asks() {
        let plain = [0x61, 0x62, 0x20, 0x3042, 0x6F22, 0x63];
        let all = |mut walk: Walk<'_>| {
            walk.at(0)?;
            walk.run((0x61, 1), usize::MAX, |_, _| Ok(true))
        };
        for (chunk, places) in [(1, vec![0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5]), (2, vec![0, 0, 1, 2, 3, 4, 5]), (3, vec![0, 0, 2, 4, 5]), (6, vec![0])] {
            assert_eq!(asked(&plain, 0, chunk, all), (places, Some(6)));
        }
        let until = |mut walk: Walk<'_>, same: fn(u32, u32) -> bool| {
            let first = walk.at(0)?.unwrap_or_default();
            let to = walk.ahead(|walk| walk.reach(first, usize::MAX, |_, point| same(first.0, point)))?;
            walk.run(first, to, |_, _| Ok(true))
        };
        let twice = |walk: Walk<'_>| until(walk, |first, point| (point < 0x100) == (first < 0x100));
        let doubled = [vec![0, 0, 1, 1, 2, 2, 3, 3, 4, 1, 2, 2, 3], vec![0, 0, 1, 2, 3, 1, 2], vec![0, 0, 2, 2]];
        assert_eq!(thrice(&plain, 0, twice), doubled.map(|places| (places, Some(3))));
        let face = [0x61, 0xD83D, 0xDE00, 0x3042, 0xD83D];
        let pair = |walk: Walk<'_>| until(walk, |first, point| first == 0x1_F600 && point == first);
        assert_eq!(thrice(&face, 1, pair), [vec![1, 1, 2, 2, 3, 3, 4, 2, 3], vec![1, 1, 2, 3, 2], vec![1, 1, 3]].map(|places| (places, Some(2))));
        let lone = [0xD83D, 0xDE00, 0xD83D];
        assert_eq!(asked(&lone, 0, 1, pair), (vec![0, 0, 1, 1, 2, 2, 2, 1, 2], Some(2)));
        assert_eq!(asked(&lone, 0, 2, pair), (vec![0, 0, 1, 2, 1], Some(2)));
        let thai = [0x0E01, 0x0E02];
        assert_eq!(asked(&thai, 0, 1, twice), (vec![0, 0, 1, 1, 1, 1], Some(2)));
        assert_eq!(asked(&[], 0, 1, all), (vec![0], Some(0)));
    }
}
