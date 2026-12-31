//! 一行ぶんの重ね方。

use super::*;

/// 重ねる行の画素の並びと、色。
#[derive(Clone, Copy, Debug)]
pub struct Lay<'a> {
    /// 行の画素の色の並び。
    pub format: PixelFormat,
    /// 書き直す画素の数。
    pub count: u32,
    /// `first` 番目の画素からの色。
    pub colors: &'a [u32],
    /// 色の始まる画素の番号。
    pub first: u32,
    /// `colors` の画素ごとの塗る標本の数。0 の画素は塗らない (透明な色を重ねると、半透明の画素は色が変わる)。
    pub counts: &'a [u32],
}

/// 塗る標本の数が 0 の画素を書き換えずに、行 `row` の画素を色で置き換える。`row` と `lay` は [`lay_row`] と同じ。
///
/// # 契約
/// - 拒む: [`lay_row`] の拒むもの
/// - 後: 塗る数が 0 でない画素は [`Mixer::over`] にその色を渡した値、他は `None` を渡した値 @test(replacing_keeps_what_is_not_painted)
/// - 失敗: 変えうる mixer、row — 拒まれた画素の前まで書く
#[flux_rs::spec(fn(&mut Mixer, &mut [u8], Lay) -> Option<()>)]
pub fn replace_row(mixer: &mut Mixer<'_>, row: &mut [u8], Lay { format, count, colors, first, counts }: Lay<'_>) -> Option<()> {
    for index in 0..count {
        let value = pixel(format, row, index)?;
        let at = index.checked_sub(first).and_then(|at| usize::try_from(at).ok());
        let painted = at.filter(|at| counts.get(*at).is_some_and(|count| *count > 0));
        let color = painted.and_then(|at| colors.get(at)).copied();
        set_pixel(format, row, index, mixer.over(color, value)?)?;
    }
    Some(())
}

/// 並び `format` の行 `row` の始めの `count` 個の画素を `mixer` で書き直す。`colors` は、`first` 番目の画素からの色。
///
/// # 契約
/// - 拒む: [`Mixer::over`] の拒むパレットか、行が短ければ `None`
/// - 後: 色があって塗る数が 0 でない画素には重ね、他の画素は [`Mixer::over`] に `None` を渡した値。行の端のバイトの残りは変えない @test(laying_keeps_what_lies_past_the_count) @test(a_pixel_without_coverage_is_left_as_it_was)
/// - 失敗: 変えうる mixer、row — 拒まれた画素の前まで書く
#[flux_rs::spec(fn(&mut Mixer, &mut [u8], Lay) -> Option<()>)]
pub fn lay_row(mixer: &mut Mixer<'_>, row: &mut [u8], Lay { format, count, colors, first, counts }: Lay<'_>) -> Option<()> {
    for index in 0..count {
        let value = pixel(format, row, index)?;
        let at = index.checked_sub(first).and_then(|at| usize::try_from(at).ok());
        let color = at.filter(|at| counts.get(*at) != Some(&0)).and_then(|at| colors.get(at)).copied();
        set_pixel(format, row, index, mixer.over(color, value)?)?;
    }
    Some(())
}

/// 三色の濃さで混ぜるときの、光の強さと色の値の表と筆の不透明度。
#[derive(Clone, Copy, Debug)]
pub struct Tones<'a> {
    /// 色の値の光の強さ。
    pub linear: &'a [u8; 256],
    /// 光の強さの色の値。
    pub curved: &'a [u8; 256],
    /// 筆の不透明度。
    pub alpha: u8,
}

/// 一つの色の値の混ぜ方。
#[derive(Clone, Copy, Debug)]
pub struct Blend {
    /// 筆の色の値。
    pub ink: u8,
    /// 下の色の値。
    pub under: u8,
    /// 三色の濃さ (0 から 6)。
    pub level: u8,
}

/// 三色の濃さと筆の不透明度の積の最大。
pub(super) const WHOLE: i32 = 1530;

impl Tones<'_> {
    /// 色の値 `ink` を、三色の濃さ `level` で色の値 `under` に混ぜた値。
    ///
    /// # 契約
    /// - 後: 濃さが 0 なら `under`。他は光の強さで混ぜて、一番近い整数にしてから色の値に戻した値 @test(no_level_keeps_what_is_under) @test(sake::guests gdipstr::the_default_host_matches_windows)
    #[must_use]
    pub fn blended(&self, Blend { ink, under, level }: Blend) -> u8 {
        if level == 0 {
            return under;
        }
        let line = |value: u8| self.linear.get(usize::from(value)).copied().map(i32::from).absent(Absent::PastEnd, 0);
        let share = i32::from(level).wrapping_mul(i32::from(self.alpha));
        let (from, to) = (line(under), line(ink));
        let sum = from.wrapping_mul(WHOLE).wrapping_add(to.wrapping_sub(from).wrapping_mul(share)).wrapping_add(WHOLE / 2);
        let mixed = usize::try_from(sum.wrapping_div(WHOLE)).ok();
        mixed.and_then(|mixed| self.curved.get(mixed)).copied().absent(Absent::OutOfRange, ink)
    }
}
