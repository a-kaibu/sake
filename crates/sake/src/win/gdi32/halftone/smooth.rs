//! 1 ビットの模様で 2 色の面を塗るときの、網かけの前のならし。
//!
//! 階段になった斜めの境を暗く寄せ、細かい市松模様を中間の明るさにする。規則は Windows の答えから求めた。17x17 の模様
//! 240 個 (乱数と、一部を反した市松) を 256 か所のしきい値の全てに置いて、白い画素の数が全ての画素で一致した
//! (測り方は docs/measured/gdi32.md)。

#[cfg(kani)]
mod proofs;

/// 1 ビットの模様の画素の二つの明るさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::gdi32) struct Tones {
    /// 暗い方。
    pub dark: u8,
    /// 明るい方。
    pub light: u8,
}

impl Tones {
    /// 画素の明るさ。`lit` は明るい方の画素か。
    ///
    /// # 契約
    /// - 後: 真なら明るい方、偽なら暗い方
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Self, bool) -> u8)]
    const fn of(self, lit: bool) -> u8 {
        if lit { self.light } else { self.dark }
    }

    /// 細かい市松模様の画素の明るさ。
    ///
    /// # 契約
    /// - 後: 二つの明るさの平均 (半分は上へ丸める) で、二つの間 @kani(gdi_smooth_between)
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 明るさはどの値でも (証明 gdi_smooth_between が全ての値を確かめる)
    #[flux_rs::spec(fn(Self) -> u8)]
    const fn middle(self) -> u8 {
        self.dark.midpoint(self.light).wrapping_add((self.dark ^ self.light) & 1)
    }

    /// 斜めの境にある明るい画素の、暗く寄せた明るさ。`now` は今の明るさ、`beyond` は境の暗い画素の先の二つの画素。
    ///
    /// # 契約
    /// - 前: `now` は暗い方以上、明るい方以下
    /// - 後: 今の明るさ 12、境の二つの暗い画素 2、その先の二つの画素 2 の割合の平均 (半分は上へ丸める)。暗い方以上、明るい方以下 @kani(gdi_smooth_between)
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 明るさはどの値でも (和は 16 ビットに収まる。証明 gdi_smooth_between が全ての値を確かめる)
    #[flux_rs::spec(fn(Self, u8, [bool; 2]) -> u8)]
    fn eased(self, now: u8, beyond: [bool; 2]) -> u8 {
        let [one, two] = beyond;
        let sum = u16::from(now)
            .wrapping_mul(12)
            .wrapping_add(u16::from(self.dark).wrapping_mul(2))
            .wrapping_add(u16::from(self.of(one)))
            .wrapping_add(u16::from(self.of(two)))
            .wrapping_add(8);
        let [low, _] = sum.wrapping_shr(4).to_le_bytes();
        low
    }
}

/// 幅 `width`、高さ `height` の模様の画素 (上の行から。真が明るい方)。
struct Weave<'a> {
    width: usize,
    height: usize,
    lit: &'a [bool],
}

impl Weave<'_> {
    /// 位置 (`x`, `y`) の画素の番号。
    ///
    /// # 契約
    /// - 後: 上の行からの番号
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 位置はどの値でも (番号を求めるだけ)
    #[flux_rs::spec(fn(&Self, usize, usize) -> usize)]
    const fn index(&self, x: usize, y: usize) -> usize {
        y.wrapping_mul(self.width).wrapping_add(x)
    }

    /// 位置 (`x`, `y`) の画素が明るい方か。
    ///
    /// # 契約
    /// - 後: 模様の中ならその画素、外なら偽
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 位置はどの値でも (無ければ偽)
    #[flux_rs::spec(fn(&Self, usize, usize) -> bool)]
    fn at(&self, x: usize, y: usize) -> bool {
        self.lit.get(self.index(x, y)).copied().unwrap_or(false)
    }
}

/// 隣り合う二つの位置 `first` と次の、外側の隣の二つの位置。模様の外へ出る方は、端の画素を軸に折り返す。
///
/// # 契約
/// - 前: `first + 1 < length`
/// - 後: 前の隣と、次の次。始めが 0 なら前の隣は 1、次の次が `length` なら `first` @kani(gdi_smooth_around)
/// - 変える: なし
///
/// 篩型で絞らない: 位置はどの値でも (証明 gdi_smooth_around が範囲を確かめる)
#[flux_rs::spec(fn(usize, usize) -> (usize, usize))]
const fn around(first: usize, length: usize) -> (usize, usize) {
    let before = if first == 0 { 1 } else { first.wrapping_sub(1) };
    let after = first.wrapping_add(2);
    (before, if after >= length { first } else { after })
}

/// 1 ビットの模様 `lit` (幅 `width`、高さ `height`、上の行から。真が明るい方) の、ならした明るさ。
///
/// 隣り合う 2x2 の画素を左上から順に見て、斜めに同じ (市松の) 所だけを直す。
/// - 市松が左右か上下の両側へ一画素ずつ続いていれば、4 画素を [`Tones::middle`] にする (前に直した値も置き換える)。
/// - 続いていなければ、明るい方の 2 画素をそれぞれ [`Tones::eased`] で暗く寄せる。
///
/// # 契約
/// - 後: `lit` と同じ数の明るさ。どれも二つの明るさの間で、暗い画素は暗いままか [`Tones::middle`] @kani(gdi_smooth_small) @test(sake::guests monotile::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 大きさと切れ端の長さはどの値でも (足りない画素は暗い方として読む)
#[flux_rs::spec(fn(&[bool], usize, usize, Tones) -> Vec<u8>)]
pub(in crate::win::gdi32) fn smoothed(lit: &[bool], width: usize, height: usize, tones: Tones) -> Vec<u8> {
    let weave = Weave { width, height, lit };
    let mut levels = Vec::with_capacity(lit.len());
    for one in lit {
        levels.push(tones.of(*one));
    }
    for y in 0..height.saturating_sub(1) {
        for x in 0..width.saturating_sub(1) {
            smooth_square(&weave, tones, (x, y), &mut levels);
        }
    }
    levels
}

/// 左上が `corner` の 2x2 の画素を直す ([`smoothed`] の一歩)。
///
/// # 契約
/// - 前: `corner` の右と下の画素も模様の中
/// - 後: 市松でなければ何も変えない。他は [`smoothed`] の二つの直し方のどちらか @kani(gdi_smooth_small) @test(sake::guests monotile::the_default_host_matches_windows)
/// - 変える: levels
///
/// 篩型で絞らない: 位置はどの値でも (外の画素は暗い方として読み、書かない)
#[flux_rs::spec(fn(&Weave, Tones, (usize, usize), &mut [u8]))]
fn smooth_square(weave: &Weave<'_>, tones: Tones, corner: (usize, usize), levels: &mut [u8]) {
    let (x, y) = corner;
    let (right, below) = (x.wrapping_add(1), y.wrapping_add(1));
    let lit = weave.at(x, y);
    if weave.at(right, below) != lit || weave.at(right, y) == lit || weave.at(x, below) == lit {
        return;
    }
    let (before, after) = around(x, weave.width);
    let (above, under) = around(y, weave.height);
    let checkered = [!lit, lit, lit, !lit];
    let wide = [weave.at(before, y), weave.at(after, y), weave.at(before, below), weave.at(after, below)] == checkered;
    let tall = [weave.at(x, above), weave.at(x, under), weave.at(right, above), weave.at(right, under)] == checkered;
    if wide || tall {
        for at in [weave.index(x, y), weave.index(right, y), weave.index(x, below), weave.index(right, below)] {
            put(levels, at, tones.middle());
        }
        return;
    }
    // 明るい方の 2 画素から、それぞれの横と縦の隣の暗い画素の先の画素を見る。
    let (top, bottom) = if lit { (x, right) } else { (right, x) };
    for (column, row) in [(top, y), (bottom, below)] {
        let across = if column == x { after } else { before };
        let down = if row == y { under } else { above };
        let at = weave.index(column, row);
        let now = levels.get(at).copied().unwrap_or(tones.dark);
        put(levels, at, tones.eased(now, [weave.at(across, row), weave.at(column, down)]));
    }
}

/// `levels` の `at` 番目を `level` にする。
///
/// # 契約
/// - 後: 中の番号なら置き換え、外なら何も変えない
/// - 変える: levels
///
/// 篩型で絞らない: 番号はどの値でも (外なら書かない)
#[flux_rs::spec(fn(&mut [u8], usize, u8))]
fn put(levels: &mut [u8], at: usize, level: u8) {
    if let Some(slot) = levels.get_mut(at) {
        *slot = level;
    }
}
