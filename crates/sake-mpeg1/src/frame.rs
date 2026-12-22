//! 復号した絵: 輝度と、縦横半分の色差の面。マクロブロック (16x16) の単位で描き、見せる大きさは [`Size`] が持つ。

use crate::Broken;
use crate::motion::Halves;

/// 絵の見せる大きさ (画素)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    width: u16,
    height: u16,
}

impl Size {
    /// 幅と高さ (12 ビットの値) の大きさ。
    ///
    /// # 契約
    /// - 拒む: どちらかが 0 か 4095 を超えれば `None` @test(sizes_round_up_to_macroblocks)
    /// - 後: `width` と `height` をそのまま持つ大きさ @test(sizes_round_up_to_macroblocks)
    ///
    /// 篩型で絞らない: 位置と画素はどの値でも (面の外なら拒み、画素は 0〜255 に切り詰める)
    #[flux_rs::spec(fn(u32, u32) -> Option<Size>)]
    pub(crate) fn of(width: u32, height: u32) -> Option<Size> {
        let part = |value: u32| u16::try_from(value).ok().filter(|value| (1..=4095).contains(value));
        Some(Size { width: part(width)?, height: part(height)? })
    }

    /// 幅。
    ///
    /// # 契約
    /// - 後: 1〜4095 @test(sizes_round_up_to_macroblocks)
    ///
    /// 篩型で絞らない: 位置と画素はどの値でも (面の外なら拒み、画素は 0〜255 に切り詰める)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u16)]
    pub const fn width(self) -> u16 {
        self.width
    }

    /// 高さ。
    ///
    /// # 契約
    /// - 後: 1〜4095 @test(sizes_round_up_to_macroblocks)
    ///
    /// 篩型で絞らない: 位置と画素はどの値でも (面の外なら拒み、画素は 0〜255 に切り詰める)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u16)]
    pub const fn height(self) -> u16 {
        self.height
    }

    /// 横に並ぶマクロブロックの数。
    ///
    /// # 契約
    /// - 後: 幅を 16 で割って切り上げた数 @test(sizes_round_up_to_macroblocks)
    ///
    /// 篩型で絞らない: 位置と画素はどの値でも (面の外なら拒み、画素は 0〜255 に切り詰める)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(crate) fn columns(self) -> u32 {
        u32::from(self.width.div_ceil(16))
    }

    /// マクロブロックの総数。
    ///
    /// # 契約
    /// - 後: 横の数と縦の数の積 @test(sizes_round_up_to_macroblocks)
    ///
    /// 篩型で絞らない: 位置と画素はどの値でも (面の外なら拒み、画素は 0〜255 に切り詰める)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(crate) fn macroblocks(self) -> u32 {
        self.columns().saturating_mul(u32::from(self.height.div_ceil(16)))
    }
}

/// 一つの面 (輝度か色差)。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Plane {
    /// 一行のバイト数 (マクロブロックの数の倍数)。
    stride: usize,
    /// 上の行から。
    pixels: Vec<u8>,
}

/// 復号した絵。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    size: Size,
    y: Plane,
    blue: Plane,
    red: Plane,
}

/// 半画素の位置の画素の作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Between {
    Whole,
    Across,
    Down,
    Both,
}

/// 二つの画素の平均 (0.5 は切り上げ)。
///
/// # 契約
/// - 後: (a+b+1)/2 の切り捨て @kani(averages_round_half_up)
///
/// 篩型で絞らない: 位置と画素はどの値でも (面の外なら拒み、画素は 0〜255 に切り詰める)
#[flux_rs::spec(fn(u8, u8) -> u8)]
const fn average(a: u8, b: u8) -> u8 {
    a.midpoint(b).wrapping_add((a ^ b) & 1)
}

/// 四つの画素の平均 (0.5 は切り上げ)。
///
/// # 契約
/// - 後: (a+b+c+d+2)/4 の切り捨て @kani(averages_round_half_up)
///
/// 篩型で絞らない: 位置と画素はどの値でも (面の外なら拒み、画素は 0〜255 に切り詰める)
#[flux_rs::spec(fn(u8, u8, u8, u8) -> u8)]
fn average_of_four(a: u8, b: u8, c: u8, d: u8) -> u8 {
    let sum = u16::from(a).wrapping_add(u16::from(b)).wrapping_add(u16::from(c)).wrapping_add(u16::from(d)).wrapping_add(2);
    let [low, _] = (sum / 4).to_le_bytes();
    low
}

impl Plane {
    /// 全てが `value` の面。
    ///
    /// # 契約
    /// - 後: 一行 `stride` バイトで `rows` 行の面 @test(a_stream_decodes_to_the_measured_pictures)
    ///
    /// 篩型で絞らない: 位置と画素はどの値でも (面の外なら拒み、画素は 0〜255 に切り詰める)
    #[flux_rs::spec(fn(usize, usize, u8) -> Plane)]
    fn filled(stride: usize, rows: usize, value: u8) -> Plane {
        Plane { stride, pixels: vec![value; stride.saturating_mul(rows)] }
    }

    /// `top` 行目の、`left` 列目から右の画素。
    ///
    /// # 契約
    /// - 拒む: 面の外なら `None`
    /// - 後: その行の右端までの画素 @test(a_stream_decodes_to_the_measured_pictures)
    ///
    /// 篩型で絞らない: 位置と画素はどの値でも (面の外なら拒み、画素は 0〜255 に切り詰める)
    #[flux_rs::spec(fn(&Self, usize, usize) -> Option<&[u8]>)]
    fn row(&self, left: usize, top: usize) -> Option<&[u8]> {
        let start = top.checked_mul(self.stride)?;
        self.pixels.get(start..start.checked_add(self.stride)?)?.get(left..)
    }

    /// `top` 行目の、`left` 列目から右の `SIDE` 個の画素を書き換えるために貸す。
    ///
    /// # 契約
    /// - 拒む: 面の外なら `None`
    /// - 後: その行の `SIDE` 個の画素 @test(a_stream_decodes_to_the_measured_pictures)
    /// - 変える: self.pixels
    ///
    /// 篩型で絞らない: 位置と画素はどの値でも (面の外なら拒み、画素は 0〜255 に切り詰める)
    #[flux_rs::spec(fn(&mut Self, usize, usize) -> Option<&mut [u8; _]>)]
    fn row_mut<const SIDE: usize>(&mut self, left: usize, top: usize) -> Option<&mut [u8; SIDE]> {
        let start = top.checked_mul(self.stride)?;
        self.pixels.get_mut(start..start.checked_add(self.stride)?)?.get_mut(left..)?.first_chunk_mut::<SIDE>()
    }

    /// 一辺 `SIDE` のブロックを、`source` の `halves` だけ動いた所から写す。`mix` なら今の画素と平均する。
    ///
    /// # 契約
    /// - 拒む: 動いた先が面の外なら [`Broken::Order`]
    /// - 後: 半画素の位置は隣の画素との平均 @test(a_stream_decodes_to_the_measured_pictures)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読めた所まで進む
    ///
    /// 篩型で絞らない: 位置と画素はどの値でも (面の外なら拒み、画素は 0〜255 に切り詰める)
    #[flux_rs::spec(fn(&mut Self, (usize, usize), &Plane, Halves, bool) -> Result<(), Broken>)]
    fn copy<const SIDE: usize>(&mut self, (left, top): (usize, usize), source: &Plane, halves: Halves, mix: bool) -> Result<(), Broken> {
        let place = |at: usize, halves: i16| at.checked_add_signed(isize::from(halves >> 1)).ok_or(Broken::Order);
        let (from_left, from_top) = (place(left, halves.right)?, place(top, halves.down)?);
        let between = match (halves.right & 1, halves.down & 1) {
            (0, 0) => Between::Whole,
            (_, 0) => Between::Across,
            (0, _) => Between::Down,
            (..) => Between::Both,
        };
        for down in 0..SIDE {
            let from = from_top.saturating_add(down);
            let row = source.row(from_left, from).ok_or(Broken::Order)?;
            let mut line = *row.first_chunk::<SIDE>().ok_or(Broken::Order)?;
            let across = || row.get(1..).and_then(<[u8]>::first_chunk::<SIDE>).ok_or(Broken::Order);
            let below = source.row(from_left, from.saturating_add(1));
            match between {
                Between::Whole => {}
                Between::Across => line.iter_mut().zip(across()?).for_each(|(a, b)| *a = average(*a, *b)),
                Between::Down => {
                    let below = below.and_then(<[u8]>::first_chunk::<SIDE>).ok_or(Broken::Order)?;
                    line.iter_mut().zip(below).for_each(|(a, b)| *a = average(*a, *b));
                }
                Between::Both => {
                    let below = below.ok_or(Broken::Order)?;
                    let below_left = below.first_chunk::<SIDE>().ok_or(Broken::Order)?;
                    let below_right = below.get(1..).and_then(<[u8]>::first_chunk::<SIDE>).ok_or(Broken::Order)?;
                    let others = across()?.iter().zip(below_left.iter().zip(below_right));
                    line.iter_mut().zip(others).for_each(|(a, (b, (c, d)))| *a = average_of_four(*a, *b, *c, *d));
                }
            }
            let to = self.row_mut::<SIDE>(left, top.saturating_add(down)).ok_or(Broken::Order)?;
            if mix {
                to.iter_mut().zip(&line).for_each(|(to, from)| *to = average(*to, *from));
            } else {
                *to = line;
            }
        }
        Ok(())
    }

    /// 8x8 のブロックを置く。`add` なら今の画素に足す。
    ///
    /// # 契約
    /// - 拒む: 面の外なら [`Broken::Order`]
    /// - 後: 0〜255 に切り詰めた画素 @test(a_stream_decodes_to_the_measured_pictures)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読めた所まで進む
    ///
    /// 篩型で絞らない: 位置と画素はどの値でも (面の外なら拒み、画素は 0〜255 に切り詰める)
    #[flux_rs::spec(fn(&mut Self, (usize, usize), &[[i16; _]; _], bool) -> Result<(), Broken>)]
    fn put(&mut self, (left, top): (usize, usize), pixels: &[[i16; 8]; 8], add: bool) -> Result<(), Broken> {
        for (down, pixels) in pixels.iter().enumerate() {
            let row = self.row_mut::<8>(left, top.saturating_add(down)).ok_or(Broken::Order)?;
            for (to, pixel) in row.iter_mut().zip(pixels) {
                let base = if add { i16::from(*to) } else { 0 };
                let [low, _] = base.wrapping_add(*pixel).clamp(0, 255).to_le_bytes();
                *to = low;
            }
        }
        Ok(())
    }
}

impl Frame {
    /// 輝度も色差も 0 の絵。
    ///
    /// # 契約
    /// - 後: 大きさ `size` を覆うマクロブロックの面 @test(a_stream_decodes_to_the_measured_pictures)
    pub(crate) fn blank(size: Size) -> Frame {
        let (columns, rows) = (usize::from(size.width.div_ceil(16)), usize::from(size.height.div_ceil(16)));
        let part = || Plane::filled(columns.saturating_mul(8), rows.saturating_mul(8), 0);
        Frame { size, y: Plane::filled(columns.saturating_mul(16), rows.saturating_mul(16), 0), blue: part(), red: part() }
    }

    /// 見せる大きさ。
    ///
    /// # 契約
    /// - 後: 作ったときの大きさ @test(a_stream_decodes_to_the_measured_pictures)
    #[must_use]
    pub const fn size(&self) -> Size {
        self.size
    }

    /// マクロブロック `address` の左上の (列, 行)。
    ///
    /// # 契約
    /// - 拒む: 絵の外なら [`Broken::Order`]
    /// - 後: 16 画素を単位とする位置 @test(a_stream_decodes_to_the_measured_pictures)
    ///
    /// 篩型で絞らない: 位置と画素はどの値でも (面の外なら拒み、画素は 0〜255 に切り詰める)
    #[flux_rs::spec(fn(&Self, u32) -> Result<(usize, usize), Broken>)]
    fn place(&self, address: u32) -> Result<(usize, usize), Broken> {
        if address >= self.size.macroblocks() {
            return Err(Broken::Order);
        }
        let columns = self.size.columns();
        let part = |value: Option<u32>| value.and_then(|value| usize::try_from(value).ok()).ok_or(Broken::Order);
        Ok((part(address.checked_rem(columns))?, part(address.checked_div(columns))?))
    }

    /// マクロブロック `address` を、`source` の `halves` だけ動いた所から写す。`mix` なら今の画素と平均する。
    ///
    /// # 契約
    /// - 拒む: 番地か動いた先が絵の外なら [`Broken::Order`]
    /// - 後: 色差の動きは輝度の半分 (0 へ丸め) @test(a_stream_decodes_to_the_measured_pictures)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読めた所まで進む
    ///
    /// 篩型で絞らない: 位置と画素はどの値でも (面の外なら拒み、画素は 0〜255 に切り詰める)
    #[flux_rs::spec(fn(&mut Self, u32, &Frame, Halves, bool) -> Result<(), Broken>)]
    pub(crate) fn copy(&mut self, address: u32, source: &Frame, halves: Halves, mix: bool) -> Result<(), Broken> {
        let (column, row) = self.place(address)?;
        self.y.copy::<16>((column.saturating_mul(16), row.saturating_mul(16)), &source.y, halves, mix)?;
        let halves = Halves { right: halves.right / 2, down: halves.down / 2 };
        let at = (column.saturating_mul(8), row.saturating_mul(8));
        self.blue.copy::<8>(at, &source.blue, halves, mix)?;
        self.red.copy::<8>(at, &source.red, halves, mix)
    }

    /// マクロブロック `address` の `part` 番目 (Y の左上・右上・左下・右下、Cb、Cr) のブロックを置く。
    ///
    /// # 契約
    /// - 拒む: 番地が絵の外なら [`Broken::Order`]
    /// - 後: `add` なら予測に足した、でなければそのままの画素 @test(a_stream_decodes_to_the_measured_pictures)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読めた所まで進む
    ///
    /// 篩型で絞らない: 位置と画素はどの値でも (面の外なら拒み、画素は 0〜255 に切り詰める)
    #[flux_rs::spec(fn(&mut Self, u32, Part, &[[i16; _]; _], bool) -> Result<(), Broken>)]
    pub(crate) fn put(&mut self, address: u32, part: Part, pixels: &[[i16; 8]; 8], add: bool) -> Result<(), Broken> {
        let (column, row) = self.place(address)?;
        let (left, top) = (column.saturating_mul(8), row.saturating_mul(8));
        match part {
            Part::Luma { right, down } => {
                let at = |at: usize, second: bool| at.saturating_mul(2).saturating_add(if second { 8 } else { 0 });
                self.y.put((at(left, right), at(top, down)), pixels, add)
            }
            Part::Blue => self.blue.put((left, top), pixels, add),
            Part::Red => self.red.put((left, top), pixels, add),
        }
    }

    /// YUY2 (Y U Y V、上の行から) の画素。
    ///
    /// # 契約
    /// - 後: 一行が幅を偶数に切り上げた 2 倍のバイト。色差は縦に二行同じ @test(a_stream_decodes_to_the_measured_pictures)
    ///
    /// 篩型で絞らない: 位置と画素はどの値でも (面の外なら拒み、画素は 0〜255 に切り詰める)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Vec<u8>)]
    pub fn yuy2(&self) -> Vec<u8> {
        let pairs = usize::from(self.size.width.div_ceil(2));
        let mut out = Vec::with_capacity(pairs.saturating_mul(4).saturating_mul(usize::from(self.size.height)));
        self.for_rows(|y, blue, red| {
            for (y, (blue, red)) in y.as_chunks::<2>().0.iter().zip(blue.iter().zip(red)).take(pairs) {
                let [first, second] = *y;
                out.extend_from_slice(&[first, *blue, second, *red]);
            }
        });
        out
    }

    /// 見せる行ごとに、輝度と、その行の色差の行を渡す (上の行から)。
    ///
    /// # 契約
    /// - 後: 高さの数だけ呼ぶ。色差の行は二行ずつ同じ @test(a_stream_decodes_to_the_measured_pictures)
    ///
    /// 篩型で絞らない: 位置と画素はどの値でも (面の外なら拒み、画素は 0〜255 に切り詰める)
    #[flux_rs::spec(fn(&Self, F))]
    fn for_rows<F: FnMut(&[u8], &[u8], &[u8])>(&self, mut row: F) {
        let chroma = self.blue.pixels.chunks_exact(self.blue.stride).zip(self.red.pixels.chunks_exact(self.red.stride));
        let doubled = chroma.flat_map(|pair| [pair, pair]);
        for (y, (blue, red)) in self.y.pixels.chunks_exact(self.y.stride).zip(doubled).take(usize::from(self.size.height)) {
            row(y, blue, red);
        }
    }

    /// `out` を 32 ビットの画素 (下のバイトから B・G・R・0、上の行から) にする。同じ大きさの絵を続けて置くときは
    /// `out` のメモリをそのまま使う。
    ///
    /// # 契約
    /// - 後: `out` は幅 × 高さ × 4 バイトで、一行が幅の画素。縦横 2 画素ごとに同じ色差を使う。前の中身は残らない @test(a_stream_decodes_to_the_measured_pictures)
    /// - 変える: out
    ///
    /// 篩型で絞らない: 位置と画素はどの値でも (面の外なら拒み、画素は 0〜255 に切り詰める)
    #[flux_rs::spec(fn(&Self, &mut Vec<u8>))]
    pub fn bgrx(&self, out: &mut Vec<u8>) {
        let width = usize::from(self.size.width);
        out.resize(width.saturating_mul(usize::from(self.size.height)).saturating_mul(4), 0);
        let mut rows = out.as_chunks_mut::<4>().0.chunks_exact_mut(width);
        // バイトの値ごとの三つの成分の分。画素は表を三つ引いて足すだけにする。
        let (light, blues, reds) = (by_value(light), by_value(|blue| chroma(blue, NEUTRAL)), by_value(|red| chroma(NEUTRAL, red)));
        // 行ごとに、まず三つの成分の和 (色差の分は横の 2 画素で一度だけ足す) を並べ、次に画素へ切り詰める。
        let mut sums: Vec<[i32; 2]> = Vec::with_capacity(width.div_ceil(2));
        self.for_rows(|y, blue, red| {
            sums.clear();
            sums.extend(y.as_chunks::<2>().0.iter().zip(blue.iter().zip(red)).take(width.div_ceil(2)).map(|(pair, (blue, red))| {
                let chroma = value_of(&blues, *blue).wrapping_add(value_of(&reds, *red));
                pair.map(|y| value_of(&light, y).wrapping_add(chroma))
            }));
            for (pixel, sum) in rows.next().into_iter().flatten().zip(sums.as_flattened()) {
                *pixel = clamped(*sum);
            }
        });
    }
}

/// ブロックの場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Luma { right: bool, down: bool },
    Blue,
    Red,
}

/// 三つの成分 (R・G・B) を 10 ビットずつ、下から一つの語に詰める。
///
/// # 契約
/// - 後: 成分ごとの下位 10 ビットを 0・10・20 ビットから置いた値
///
/// 篩型で絞らない: 位置と画素はどの値でも (下位 10 ビットだけを使う)
#[flux_rs::spec(fn(i32, i32, i32) -> i32)]
const fn pack(red: i32, green: i32, blue: i32) -> i32 {
    (red & 0x3ff) | (green & 0x3ff) << 10 | (blue & 0x3ff) << 20
}

/// 成分 `value` から `zero` を引いて `scale` / 256 を掛けた値 (負の無限大へ切り捨て)。
///
/// # 契約
/// - 後: (value - zero) × scale ÷ 256 の床
///
/// 篩型で絞らない: 位置と画素はどの値でも (係数は呼ぶ側の定数で、積はあふれない)
#[flux_rs::spec(fn(u8, i32, i32) -> i32)]
fn scaled(value: u8, zero: i32, scale: i32) -> i32 {
    i32::from(value).wrapping_sub(zero).wrapping_mul(scale) >> 8
}

/// 輝度 `y` の分: 16〜235 を 0〜255 に伸ばした値を三つの成分に詰めた語。
///
/// # 契約
/// - 後: (y - 16) × 298 ÷ 256 の床を三つの成分に詰めた語 @test(colors_carry_between_the_packed_fields)
///
/// 篩型で絞らない: 位置と画素はどの値でも (下位 10 ビットだけを使う)
#[flux_rs::spec(fn(u8) -> i32)]
fn light(y: u8) -> i32 {
    let light = scaled(y, 16, 298);
    pack(light, light, light)
}

/// 色差 `blue`・`red` の分: BT.601 の係数を掛けて三つの成分に詰めた二つの語の和。
///
/// # 契約
/// - 後: Cb の分と Cr の分を詰めた語の和 (下の成分の桁上がりは上の成分に入る) @test(colors_carry_between_the_packed_fields)
///
/// 篩型で絞らない: 位置と画素はどの値でも (下位 10 ビットだけを使う)
#[flux_rs::spec(fn(u8, u8) -> i32)]
fn chroma(blue: u8, red: u8) -> i32 {
    pack(0, scaled(blue, 128, -100), scaled(blue, 128, 516)).wrapping_add(pack(scaled(red, 128, 409), scaled(red, 128, -209), 0))
}

/// 色の無い色差の値 (足す分が 0)。
const NEUTRAL: u8 = 128;

/// バイトの値ごとの `part` の値の表。
///
/// # 契約
/// - 後: 位置 v が `part(v)` @test(the_tables_give_the_same_pixels)
///
/// 篩型で絞らない: 表の値はどの値でも
#[flux_rs::spec(fn<F>(F) -> [i32; _])]
fn by_value<F: Fn(u8) -> i32>(part: F) -> [i32; 256] {
    core::array::from_fn(|value| u8::try_from(value).map_or(0, &part))
}

/// 表 `table` の、バイト `value` の値。
///
/// # 契約
/// - 後: 位置 `value` の値 (256 個の表はどのバイトの値も含む) @test(the_tables_give_the_same_pixels)
///
/// 篩型で絞らない: 位置はバイトで、表の長さは型が決める
#[flux_rs::spec(fn(&[i32; _], u8) -> i32)]
fn value_of(table: &[i32; 256], value: u8) -> i32 {
    table.get(usize::from(value)).copied().unwrap_or(0)
}

/// 輝度の分と色差の分の和 `sum` から B・G・R・0。
///
/// Windows の復号器は三つの成分を 10 ビットずつ一つの語に詰めて足すので、下の成分の桁上がりが上の成分に 1 入る。
///
/// # 契約
/// - 後: 成分ごとに、10 ビットの符号つきの値を 0〜255 に切り詰めた値 @test(colors_carry_between_the_packed_fields)
///
/// 篩型で絞らない: 位置と画素はどの値でも (面の外なら拒み、画素は 0〜255 に切り詰める)
#[flux_rs::spec(fn(i32) -> [u8; _])]
fn clamped(sum: i32) -> [u8; 4] {
    let field = |left: u32| (sum.wrapping_shl(left) >> 22).clamp(0, 255);
    (field(2) | field(12) << 8 | field(22) << 16).to_le_bytes()
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
