//! ペンの点線 (`DashStyle`・点線の並び・始めの位置)。測った出力は guest/gdipdash.golden。

use sake_save::Save;
use sake_vector::real::Real;

/// 一つの線を分ける区間 (引くところと空けるところ) の数の最大。
const MOST_SPANS: usize = 0x2000;
/// DashStyleCustom。
const CUSTOM: u32 = 5;
/// Dash・Dot・DashDot・DashDotDot の並び (線の太さが単位)。
const PRESETS: [&[f32]; 5] = [&[], &[3.0, 1.0], &[1.0, 1.0], &[3.0, 1.0, 1.0, 1.0], &[3.0, 1.0, 1.0, 1.0, 1.0, 1.0]];

/// ペンの点線。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Dash {
    /// `DashStyle`。
    style: u32,
    /// 引くところと空けるところの長さ (単精度のビット)。実線なら空。
    array: Vec<u32>,
    /// 並びの始めの位置。
    offset: Real,
}

impl Default for Dash {
    fn default() -> Self {
        Self::SOLID
    }
}

impl Dash {
    /// 作ったペンの実線。
    pub const SOLID: Dash = Dash { style: 0, array: Vec::new(), offset: Real::ZERO };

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

    /// 始めの位置。
    #[must_use]
    pub const fn offset(&self) -> Real {
        self.offset
    }

    /// 実線でない形か。
    #[must_use]
    pub const fn dashed(&self) -> bool {
        self.style != 0
    }

    /// 太さ `width` のペンで長さ `length` の線を引くところの区間 (始めからの長さ) の並び。長さの数が奇数か、
    /// 区間が [`MOST_SPANS`] を超えるか、数が有限でなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 上の通り
    /// - 後: 区間は順に並び、`0..=length` に収まり、重ならない @proptest(sake_gdiplus_rules::pen::tests::the_spans_stay_inside_the_line)
    #[must_use]
    pub fn spans(&self, width: Real, length: Real) -> Option<Vec<[Real; 2]>> {
        let pieces: Vec<Real> = self.array.iter().map(|&piece| Real::from_bits(piece) * width).collect();
        if pieces.is_empty() || !pieces.len().is_multiple_of(2) || !length.is_finite() {
            return None;
        }
        let period = pieces.iter().fold(Real::ZERO, |sum, &piece| sum + piece);
        let shift = self.offset * width;
        if !(period.is_finite() && Real::ZERO.below(period) && shift.is_finite()) {
            return None;
        }
        let mut at = shift.remainder(period);
        if at.below(Real::ZERO) {
            at = at + period;
        }
        let mut at = -at;
        let mut spans = Vec::new();
        for (index, &piece) in pieces.iter().enumerate().cycle().take(MOST_SPANS) {
            if !at.below(length) {
                // 引くところが一つも線にかからなければ、Windows は線の全体を引く (guest/gdipdsd.golden の短い線)
                if spans.is_empty() && Real::ZERO.below(length) {
                    spans.push([Real::ZERO, length]);
                }
                return Some(spans);
            }
            let next = at + piece;
            let (start, end) = (at.larger(Real::ZERO), next.smaller(length));
            if index.is_multiple_of(2) && start.below(end) {
                spans.push([start, end]);
            }
            at = next;
        }
        None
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

    /// 始めの位置を `offset` にする。
    ///
    /// # 契約
    /// - 後: 始めの位置だけが変わる @proptest(sake_gdiplus_rules::pen::tests::only_positive_dashes_are_taken)
    pub const fn set_offset(&mut self, offset: Real) {
        self.offset = offset;
    }
}
