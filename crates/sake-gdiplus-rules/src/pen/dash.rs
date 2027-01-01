//! ペンの点線 (`DashStyle`・点線の並び・始めの位置)。測った出力は guest/gdipdash.golden。

use sake_save::Save;
use sake_vector::real::Real;

/// DashStyleCustom。
const CUSTOM: u32 = 5;
/// Dash・Dot・DashDot・DashDotDot の並び (線の太さが単位)。
const PRESETS: [&[f32]; 5] = [&[], &[3.0, 1.0], &[1.0, 1.0], &[3.0, 1.0, 1.0, 1.0], &[3.0, 1.0, 1.0, 1.0, 1.0, 1.0]];

/// ペンの点線。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Dash {
    /// `DashStyle`。
    style: u32,
    /// 引くところと空けるところの長さ (単精度のビット)。実線なら空。
    array: Vec<u32>,
    /// 並びの始めの位置 (単精度のビット)。
    offset: u32,
}

impl Dash {
    /// 作ったペンの実線。
    pub const SOLID: Dash = Dash { style: 0, array: Vec::new(), offset: 0 };

    /// `DashStyle` の番号。
    #[must_use]
    pub const fn style(&self) -> u32 {
        self.style
    }

    /// 点線の長さの並び。
    #[must_use]
    pub fn lengths(&self) -> &[u32] {
        &self.array
    }

    /// 始めの位置 (単精度のビット)。
    #[must_use]
    pub const fn offset(&self) -> u32 {
        self.offset
    }

    /// 実線でない形か。
    #[must_use]
    pub const fn dashed(&self) -> bool {
        self.style != 0
    }

    /// 形を `style` にする。
    ///
    /// # 契約
    /// - 後: 0〜4 は決まった並びになる。5 は並びを変えない。他の数は何も変えない @proptest(sake_gdiplus_rules::pen::tests::a_dash_style_carries_its_lengths)
    pub fn set_style(&mut self, style: u32) {
        let preset = usize::try_from(style).ok().and_then(|index| PRESETS.get(index));
        if let Some(lengths) = preset {
            self.array = lengths.iter().map(|&length| Real::of(length).bits()).collect();
            self.style = style;
        } else if style == CUSTOM {
            self.style = style;
        }
    }

    /// 並びを `lengths` (単精度のビット) にして、形を 5 にする。
    ///
    /// # 契約
    /// - 拒む: 空か、0 以下の長さがあれば、変えずに偽 (NaN と無限大は受け取る)
    /// - 後: 並びを持って真 @proptest(sake_gdiplus_rules::pen::tests::only_positive_dashes_are_taken)
    pub fn set_lengths(&mut self, lengths: Vec<u32>) -> bool {
        if lengths.is_empty() || lengths.iter().any(|&length| Real::from_bits(length).at_most(Real::ZERO)) {
            return false;
        }
        self.style = CUSTOM;
        self.array = lengths;
        true
    }

    /// 始めの位置を `offset` (単精度のビット) にする。
    ///
    /// # 契約
    /// - 後: 始めの位置だけが変わる @proptest(sake_gdiplus_rules::pen::tests::only_positive_dashes_are_taken)
    pub const fn set_offset(&mut self, offset: u32) {
        self.offset = offset;
    }
}
