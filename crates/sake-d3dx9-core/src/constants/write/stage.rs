//! 値の語の数え方と、呼び出しをゲストに並べる置き場と、既定値の書き込み。

use super::super::Table;
use super::{BLOCK, Kind, LANE, Layout, Source, register_kind};

impl Source {
    /// この並べ方で `count` 個の値の語の数 (詰めた並びは語の数、ベクトルは 4 語、行列は 16 語ずつ)。
    ///
    /// # 契約
    /// - 後: 収まらなければ端 @test(values_are_counted_in_words)
    #[must_use]
    pub const fn words(self, count: u32) -> u32 {
        count.saturating_mul(match self.layout {
            Layout::Dense => 1,
            Layout::Lanes => LANE,
            Layout::Blocks | Layout::Transposed => BLOCK,
        })
    }
}

/// `bytes` バイトの値 (SetValue) の語の数。
///
/// # 契約
/// - 後: 端の 4 バイトに満たない分は読まない @test(values_are_counted_in_words)
#[must_use]
pub const fn whole_words(bytes: u32) -> u32 {
    bytes / 4
}

/// 行列の番地の並びから集める値の、語一つの所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pointed {
    /// 何番目の行列か。
    pub matrix: u32,
    /// 行列の中の何番目の語か。
    pub word: u32,
}

/// 値の `at` 番目の語のある行列と、その中の語。
///
/// # 契約
/// - 後: 行列は 16 語ずつ @test(values_are_counted_in_words)
#[must_use]
pub const fn pointed(at: u32) -> Pointed {
    Pointed { matrix: at / BLOCK, word: at % BLOCK }
}

/// 呼び出し一つの置き場のバイト数 (方法の番号、初めのレジスタ、数、語の番地)。
pub const ENTRY: u32 = 16;

/// 呼び出しの一覧と、その後ろに直した語を並べる置き場。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Staged {
    /// 置き場のバイト数。
    pub size: u32,
    /// 呼び出しごとの語の、置き場の先頭からの位置。
    pub offsets: Vec<u32>,
}

/// 呼び出しごとの語の数 `lengths` の置き場の並べ方。
///
/// # 契約
/// - 後: 語は呼び出しの一覧の後ろに重ならず順に並ぶ。収まらなければ `None` @test(staged_words_follow_the_calls)
#[must_use]
pub fn staged(lengths: &[usize]) -> Option<Staged> {
    let mut size = u32::try_from(lengths.len()).ok()?.checked_mul(ENTRY)?;
    let mut offsets = Vec::with_capacity(lengths.len());
    for &length in lengths {
        offsets.push(size);
        size = u32::try_from(length).ok()?.checked_mul(4)?.checked_add(size)?;
    }
    Some(Staged { size, offsets })
}

/// 表の定数の既定値の書き込み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preset {
    /// レジスタの組。
    pub set: Kind,
    /// 初めのレジスタ。
    pub start: u32,
    /// レジスタの数。
    pub count: u32,
    /// 既定値の、本体の中の位置。
    pub offset: u32,
}

impl Table {
    /// 頂点シェーダーの表か。
    ///
    /// # 契約
    /// - 後: 版の上の語が 0xFFFE @test(presets_follow_the_table)
    #[must_use]
    pub const fn vertex(&self) -> bool {
        self.version >> 16 == 0xFFFE
    }

    /// 既定値のある表の定数の書き込みを、表の順に。
    ///
    /// # 契約
    /// - 後: 既定値の無い定数とサンプラーは含まない @test(presets_follow_the_table)
    #[must_use]
    pub fn presets(&self) -> Vec<Preset> {
        let mut presets = Vec::new();
        for &number in &self.top {
            let Some(constant) = self.constants.get(number).filter(|constant| constant.default != 0) else { continue };
            let Some(set) = register_kind(constant.set) else { continue };
            presets.push(Preset { set, start: constant.index, count: constant.registers, offset: constant.default });
        }
        presets
    }
}
