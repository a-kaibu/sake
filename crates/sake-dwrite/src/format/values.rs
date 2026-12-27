//! 行の間隔と切り方と設計の値。

use sake_dwrite_core::place::Pitch;
use sake_save::Save;
use super::super::real;

/// 行の間隔 (DWRITE_LINE_SPACING の並び)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(crate) struct Spacing {
    /// 決め方 (DWRITE_LINE_SPACING_METHOD)。
    #[save(1)]
    pub(crate) method: u32,
    /// 行の高さ。
    #[save(2)]
    pub(crate) height: u32,
    /// 行の上から基線まで。
    #[save(3)]
    pub(crate) baseline: u32,
    /// 余りのうち行の前に置く割合。
    #[save(4)]
    pub(crate) leading: u32,
    /// フォントの行の間隔を使うか (DWRITE_FONT_LINE_GAP_USAGE)。
    #[save(5)]
    pub(crate) gap: u32,
}

impl Spacing {
    /// ゲストの構造体の並びの五つの語から。
    ///
    /// # 契約
    /// - 後: 決め方・高さ・基線・前に置く割合・フォントの間隔の順 @kani(dwrite_format_words) @test(sake::guests dwformat::the_default_host_matches_windows)
    pub(crate) const fn of([method, height, baseline, leading, gap]: [u32; 5]) -> Spacing {
        Spacing { method, height, baseline, leading, gap }
    }

    /// ゲストの構造体の並びの五つの語。
    ///
    /// # 契約
    /// - 後: [`Spacing::of`] に渡した語 @kani(dwrite_format_words) @test(sake::guests dwformat::the_default_host_matches_windows)
    pub(crate) const fn words(self) -> [u32; 5] {
        [self.method, self.height, self.baseline, self.leading, self.gap]
    }

    /// 行の寸法を決める値 (フォントの間隔の指定は除く)。
    ///
    /// # 契約
    /// - 後: 語を単精度の小数として読んだ値 @test(sake::guests dwspacing::the_default_host_matches_windows)
    pub(crate) const fn pitch(self) -> Pitch {
        Pitch { method: self.method, height: f32::from_bits(self.height), baseline: f32::from_bits(self.baseline), leading: f32::from_bits(self.leading) }
    }

    /// 受ける値の組か。
    ///
    /// # 契約
    /// - 後: 決め方が 2 以下、高さが 0 以上、基線が数、前に置く割合が 0 以上 1 以下のときだけ真 (フォントの間隔の番号は確かめない) @kani(dwrite_spacing_ranges) @test(sake::guests dwformat::the_default_host_matches_windows)
    pub(crate) const fn accepted(self) -> bool {
        self.method <= 2 && real::not_negative(self.height) && real::number(self.baseline) && real::portion(self.leading)
    }
}

/// 入りきらない文字の切り方 (DWRITE_TRIMMING)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(crate) struct Trimming {
    /// 切る単位 (DWRITE_TRIMMING_GRANULARITY)。
    #[save(1)]
    pub(crate) granularity: u32,
    /// 残す部分の始まりの文字 (UTF-32)。
    #[save(2)]
    pub(crate) delimiter: u32,
    /// 末から数える始まりの文字の数。
    #[save(3)]
    pub(crate) count: u32,
}

impl Trimming {
    /// ゲストの構造体の並びの三つの語から。
    ///
    /// # 契約
    /// - 後: 単位・始まりの文字・数の順 @kani(dwrite_format_words) @test(sake::guests dwformat::the_default_host_matches_windows)
    pub(crate) const fn of([granularity, delimiter, count]: [u32; 3]) -> Trimming {
        Trimming { granularity, delimiter, count }
    }

    /// ゲストの構造体の並びの三つの語。
    ///
    /// # 契約
    /// - 後: [`Trimming::of`] に渡した語 @kani(dwrite_format_words) @test(sake::guests dwformat::the_default_host_matches_windows)
    pub(crate) const fn words(self) -> [u32; 3] {
        [self.granularity, self.delimiter, self.count]
    }

    /// 受ける値の組か。
    ///
    /// # 契約
    /// - 後: 単位が 2 以下で、文字が 0x10FFFF 以下のときだけ真 (数は確かめない) @kani(dwrite_trimming_ranges) @test(sake::guests dwformat::the_default_host_matches_windows)
    pub(crate) const fn accepted(self) -> bool {
        self.granularity <= 2 && self.delimiter <= 0x10_FFFF
    }
}

/// フォントの選び方と大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) struct Design {
    /// 太さ (DWRITE_FONT_WEIGHT)。
    #[save(1)]
    pub(crate) weight: u32,
    /// 傾き (DWRITE_FONT_STYLE)。
    #[save(2)]
    pub(crate) style: u32,
    /// 幅 (DWRITE_FONT_STRETCH)。
    #[save(3)]
    pub(crate) stretch: u32,
    /// 大きさ (DIP)。
    #[save(4)]
    pub(crate) size: u32,
}

impl Design {
    /// 受ける値の組か。
    ///
    /// # 契約
    /// - 後: 太さが 1 から 999、傾きが 2 以下、幅が 1 から 9、大きさが 0 より大きいときだけ真 @kani(dwrite_design_ranges) @test(sake::guests dwformat::the_default_host_matches_windows)
    pub(crate) const fn accepted(self) -> bool {
        self.weight >= 1 && self.weight <= 999 && self.style <= 2 && self.stretch >= 1 && self.stretch <= 9 && real::positive(self.size)
    }
}
