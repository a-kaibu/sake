//! ペンの線の分け方 (`GdipSetPenCompoundArray`)。太さを 0 から 1 の位置で分け、二つずつの位置の間だけを塗る
//! (guest/gdippca.golden)。

use sake_save::Save;
use sake_vector::real::Real;

/// ペンの分け方の位置。空なら分けない。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Compound {
    marks: Vec<Real>,
}

impl Compound {
    /// 分けないペン。
    pub const NONE: Compound = Compound { marks: Vec::new() };

    /// 分け方を `marks` にする。偶数個 (2 以上) で、どれも 0 より小さくも 1 より大きくもなく、前の位置より小さくない時だけ受け付ける。
    /// NaN はどの比べも偽なので受け付ける。
    ///
    /// # 契約
    /// - 後: 受け付ければ真で位置が替わり、受け付けなければ偽でそのまま @proptest(sake_gdiplus_rules::pen::tests::the_compound_keeps_ordered_marks)
    #[must_use]
    pub fn set(&mut self, marks: Vec<Real>) -> bool {
        let inside = marks.iter().all(|&mark| !mark.below(Real::ZERO) && !Real::ONE.below(mark));
        let ordered = marks.windows(2).all(|pair| !matches!(pair, [first, next] if next.below(*first)));
        let accepted = marks.len() >= 2 && marks.len().is_multiple_of(2) && inside && ordered;
        if accepted {
            self.marks = marks;
        }
        accepted
    }

    /// 持っている位置。
    #[must_use]
    pub fn marks(&self) -> &[Real] {
        &self.marks
    }

    /// 太さ `width` の線で塗る帯。帯ごとの、線の中心から進む向きの左へ測った二つの端。位置 0 が左の端。
    ///
    /// # 契約
    /// - 後: 位置の二つごとに一本 @proptest(sake_gdiplus_rules::pen::tests::the_compound_keeps_ordered_marks)
    #[must_use]
    pub fn bands(&self, width: Real) -> Vec<[Real; 2]> {
        let half = width * Real::HALF;
        self.marks.as_chunks::<2>().0.iter().map(|&[from, to]| [half - from * width, half - to * width]).collect()
    }
}
