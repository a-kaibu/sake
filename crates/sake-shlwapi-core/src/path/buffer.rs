//! 関数の形と、書き換えるバッファ。

use super::*;

/// 文字列の形 (どの関数の族か)。
#[derive(Clone, Copy, Debug)]
pub enum Form {
    /// W の関数 (UTF-16 の単位、`\\?\` の接頭辞を根として扱う)。
    Wide,
    /// A の関数 (バイト、既定の ANSI コードページで字を歩く。`\\?\` は知らない)。
    Ansi(Walk),
}

/// 字の歩き方 (A のコードページによる)。
#[derive(Clone, Copy, Debug)]
pub enum Walk {
    /// どの単位も一つの字。
    Single,
    /// 述語が先頭とするバイトは、次の単位が終わりの 0 でなければ 2 単位の字 (932)。
    Paired(fn(u8) -> bool),
}

impl Form {
    /// 字の歩き方。
    ///
    /// # 契約
    /// - 後: A の形の歩き方。W はどの単位も一つの字 @test(sake::guests japan::pathgrid::the_japanese_host_matches_windows)
    pub(super) const fn walk(self) -> Walk {
        match self {
            Form::Ansi(walk) => walk,
            Form::Wide => Walk::Single,
        }
    }

    /// `\\?\` の接頭辞を根として扱うか (W だけ)。
    ///
    /// # 契約
    /// - 後: W なら真 @test(sake::guests pathgridw::the_default_host_matches_windows)
    pub(super) const fn prefixes(self) -> bool {
        matches!(self, Form::Wide)
    }
}

/// 関数が書き換えるバッファ: 文字列と終わりの 0 (関数はその先へも書く)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Buffer {
    /// 今の中身 (初めは文字列と終わりの 0)。
    units: Vec<u16>,
}

impl Buffer {
    /// 文字列 `text` (終わりの 0 を含めない) のバッファ。
    ///
    /// # 契約
    /// - 後: 中身は `text` と終わりの 0 @test(sake-shlwapi-core::path::calls tests::the_rules_match_the_windows_grids)
    #[must_use]
    pub fn new(text: &[u16]) -> Self {
        let mut units = Vec::with_capacity(text.len().saturating_add(1));
        units.extend_from_slice(text);
        units.push(NUL);
        Buffer { units }
    }

    /// まだ何も書いていないバッファ (出力の先の今の中身を問わない関数の出力)。
    ///
    /// # 契約
    /// - 後: 中身は空 @test(sake::guests pathjoin::the_default_host_matches_windows)
    #[must_use]
    pub const fn blank() -> Self {
        Buffer { units: Vec::new() }
    }

    /// 今の中身 (書いた所まで)。
    ///
    /// # 契約
    /// - 後: 初めの文字列と終わりの 0 の長さ以上の単位の列 @test(sake-shlwapi-core::path::calls tests::the_rules_match_the_windows_grids)
    #[must_use]
    pub fn units(&self) -> &[u16] {
        &self.units
    }

    /// 位置 `at` の単位を `unit` にする (今の長さより先なら、間を変えずに伸ばす位置は無いので、続く位置だけを許す)。
    ///
    /// # 契約
    /// - 前: `at` は今の長さ以下 @caller
    /// - 後: `at` の単位は `unit` (今の長さなら一つ伸びる) @test(sake-shlwapi-core::path::calls tests::the_rules_match_the_windows_grids)
    #[flux_rs::spec(fn(&mut Self, usize, u16))]
    pub(super) fn set(&mut self, at: usize, unit: u16) {
        if let Some(slot) = self.units.get_mut(at) {
            *slot = unit;
        } else if at == self.units.len() {
            self.units.push(unit);
        }
    }

    /// 位置 `at` から列 `units` を書く。
    ///
    /// # 契約
    /// - 前: `at` は今の長さ以下 @caller
    /// - 後: `at` から `units` が並ぶ @test(sake-shlwapi-core::path::calls tests::the_rules_match_the_windows_grids)
    #[flux_rs::spec(fn(&mut Self, usize, &[u16]))]
    pub(super) fn put(&mut self, at: usize, units: &[u16]) {
        let mut place = at;
        for &unit in units {
            self.set(place, unit);
            place = place.saturating_add(1);
        }
    }
}
