//! msacm32 の状態の型: 開いている流れ、アプリが足した駆動部とその流れ。

use sake_ordered::BTreeMap;
use sake_save::Save;

use crate::adpcm::{Care, Strides};
use crate::builtin::Place;
use crate::format::Conversion;
use crate::script::Whom;

pub mod handles;
mod registry;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 頭を用意したときの、元と先の番地と大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Buffers {
    /// 元の番地。
    pub source: u32,
    /// 元のバイト数。
    pub given: u32,
    /// 先の番地。
    pub target: u32,
    /// 先のバイト数。
    pub room: u32,
}

impl Buffers {
    /// 用意した頭 `self` で、今の頭 `now` を変換できるか。
    ///
    /// # 契約
    /// - 後: 番地が同じで、大きさが用意したとき以下で、先を後から空にしたのでなければ真 @kani(acm_prepared_buffers) @test(sake::guests acmstream::the_default_host_matches_windows)
    #[must_use]
    pub const fn hold(&self, now: &Buffers) -> bool {
        self.source == now.source && self.target == now.target && now.given <= self.given && now.room <= self.room && (now.room != 0 || self.room == 0)
    }
}

/// 開いている流れ。
#[derive(Debug, Save)]
pub struct Stream {
    /// 変換する駆動部。
    pub place: Place,
    /// 変換。
    pub conversion: Conversion,
    /// Microsoft ADPCM への圧縮の選び方。
    pub care: Care,
    /// IMA ADPCM への圧縮が持ち続ける歩幅の番号。
    pub strides: Strides,
    /// 用意した頭の番地から、そのときの番地と大きさへ。
    pub prepared: BTreeMap<u32, Buffers>,
}

/// 駆動部の扱う形式の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Tag {
    /// dwFormatTag。
    pub tag: u32,
    /// cbFormatSize。
    pub size: u32,
}

/// 足した駆動部。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Added {
    /// 知らせの受け手。
    pub whom: Whom,
    /// 全てのプロセスの駆動部か (偽ならこのプロセスだけ)。
    pub global: bool,
    /// fdwSupport。
    pub support: u32,
    /// 形式の種類。番号の順。
    pub tags: Vec<Tag>,
}

impl Added {
    /// 形式 `tag` を扱うか。
    ///
    /// # 契約
    /// - 後: 足したときに答えた種類のどれかなら真 @test(prop_the_largest_size_of_a_known_tag) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[must_use]
    pub fn handles(&self, tag: u32) -> bool {
        self.tags.iter().any(|known| known.tag == tag)
    }

    /// 種類 `tag` (決めなければどれでも) の形式の最も大きいバイト数。
    ///
    /// # 契約
    /// - 拒む: その種類を扱わなければ `None`
    /// - 後: cbFormatSize の最も大きいもの @test(prop_the_largest_size_of_a_known_tag) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[must_use]
    pub fn size(&self, tag: Option<u32>) -> Option<u32> {
        self.tags.iter().filter_map(|known| tag.is_none_or(|tag| known.tag == tag).then_some(known.size)).max()
    }
}

/// 開いた、足した駆動部。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct OpenOwn {
    /// 足した順の番号。
    pub serial: u32,
    /// dwDriverId が DRV_OPEN の答えの受け手。
    pub whom: Whom,
}

/// 開いた流れ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Begun {
    /// 駆動部の番号。
    pub serial: u32,
    /// 受け手。
    pub whom: Whom,
    /// ACMDRVSTREAMINSTANCE の番地。
    pub at: u32,
    /// 流れのために駆動部を開いたか。
    pub owned: bool,
}

/// 足した駆動部で開いた流れ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct OwnFlow {
    /// 開いた流れ。
    pub begun: Begun,
    /// 用意した頭の番地から、そのときの番地と大きさへ。
    pub prepared: BTreeMap<u32, Buffers>,
}

impl OwnFlow {
    /// 頭の無い流れ。
    ///
    /// # 契約
    /// - 後: 用意した頭が無い @test(sake::guests acmuser::the_default_host_matches_windows)
    #[must_use]
    pub const fn new(begun: Begun) -> OwnFlow {
        OwnFlow { begun, prepared: BTreeMap::new() }
    }

    /// 用意したままの頭があるか。
    ///
    /// # 契約
    /// - 後: 一つでも残っていれば真 @test(sake::guests acmuser::the_default_host_matches_windows)
    #[must_use]
    pub const fn holds(&self) -> bool {
        !self.prepared.is_empty()
    }

    /// 頭 `at` を用意したときの元と先。
    ///
    /// # 契約
    /// - 拒む: 用意していなければ `None`
    /// - 後: 用意したときの値 @test(sake::guests acmuser::the_default_host_matches_windows)
    #[must_use]
    pub fn head(&self, at: u32) -> Option<Buffers> {
        self.prepared.get(&at).copied()
    }
}

/// 流れを開く相手。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Candidate {
    /// アプリが足した駆動部。
    Own {
        /// 足した順の番号。
        serial: u32,
        /// 受け手。
        whom: Whom,
    },
    /// Windows に入っている駆動部。
    BuiltIn,
}
