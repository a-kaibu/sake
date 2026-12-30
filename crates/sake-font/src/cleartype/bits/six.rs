//! 六つに分けた画素の印の、並べた計算。

use super::*;

/// 一つの行の一つの画素の横 6 標本 (左が下のビット)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Six(pub(super) u8);

impl Six {
    /// 全ての標本。
    pub(super) const ALL: Six = Six(0b11_1111);

    /// 列 `start` から `end` の前 (画素の左の標本から数え、0 から 6) の標本を灯したもの。
    ///
    /// # 契約
    /// - 後: `start` 以上 `end` 未満の標本だけが灯る (範囲の外の番号は 0 から 6 へ切る) @kani(gdi_six_span)
    pub const fn span(Range { start, end }: Range<i64>) -> Six {
        /// 左から `n` 個の標本。
        ///
        /// # 契約
        /// - 後: 左から `n` 個 (0 から 6 へ切る) が灯ったビット @kani(gdi_six_span)
        const fn left(n: i64) -> u8 {
            match n {
                i64::MIN..=0 => 0,
                1 => 0b1,
                2 => 0b11,
                3 => 0b111,
                4 => 0b1111,
                5 => 0b1_1111,
                6.. => Six::ALL.0,
            }
        }
        Six(left(end) & !left(start))
    }

    /// 両方の標本。
    pub const fn or(self, other: Six) -> Six {
        Six(self.0 | other.0)
    }

    /// 灯る標本があるか。
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl Six {
    /// 太字の横の合成: この画素の標本に、左の画素の標本 `behind` を重ねる。
    ///
    /// # 契約
    /// - 後: この画素と左の画素のうち灯りのあるものが二つ以上なら画素の全ての標本、そうでなければ重ねた標本 @test(the_bold_cells_smear_and_fill)
    pub(super) fn smeared(self, behind: &[Six]) -> Six {
        let mut lit = behind.iter().chain([&self]).filter(|cell| !cell.is_empty());
        match (lit.next(), lit.next()) {
            (Some(_), Some(_)) => Six::ALL,
            (Some(only), None) => *only,
            (None, _) => Six::default(),
        }
    }

    /// 三色の窓の灯りの数: 赤は左へ 2 標本ずらした 6 標本、緑は画素の 6 標本、青は右へ 2 標本ずらした 6 標本。
    ///
    /// # 契約
    /// - 後: 左の画素 `before` と右の画素 `after` にまたがる窓の (赤, 緑, 青) の灯りの数 (0 から 6) @kani(gdi_six_windows)
    pub const fn windows(before: Six, now: Six, after: Six) -> [u32; 3] {
        let red = (before.0 >> 4).count_ones().wrapping_add((now.0 & 0b1111).count_ones());
        let blue = (now.0 >> 2).count_ones().wrapping_add((after.0 & 0b11).count_ones());
        [red, now.0.count_ones(), blue]
    }

    /// 左から 2 標本ずつの灯りの数を並べた、三進の 3 桁の番号。色の窓は 2 標本ずつずれるので、濃さはこの番号だけで決まる。
    ///
    /// # 契約
    /// - 後: 左の組の数 × 9 + 中の組の数 × 3 + 右の組の数 (0 から 26) @kani(gdi_six_pairs)
    pub const fn pairs(self) -> u32 {
        let middle = (self.0 & 0b1100).count_ones().wrapping_mul(3);
        (self.0 & 0b11).count_ones().wrapping_mul(9).wrapping_add(middle).wrapping_add((self.0 >> 4).count_ones())
    }

    /// 太字の縦の合成: この画素の標本と、下の行の標本 `under` のうち、番号 ([`Six::pairs`]) の大きい方。
    ///
    /// # 契約
    /// - 後: 番号の大きい方。片方がもう片方の標本を全て含めば、含む方と同じ番号になる @kani(gdi_six_raised)
    pub const fn raised(self, under: Six) -> Six {
        if self.pairs() < under.pairs() { under } else { self }
    }
}
