//! DirectDraw の面の画素の形式と並び: 形式ごとのバイト数、行の幅、画素の番地。
//!
//! ここはゲストのメモリに触れない。規則は Windows 実機の出力 (guest/ddraw.golden・guest/ddformat.golden) で確かめる。

use crate::win::pixels::{self, Masks};

/// 色として読まない画素の、メモリに置く並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    /// 1 バイトに 8 画素。
    Bits1,
    /// 1 バイトに 4 画素。
    Bits2,
    /// 1 バイトに 2 画素。
    Bits4,
    /// 1 画素に 1 バイト。
    Bits8,
    /// 1 画素に 2 バイト。
    Bits16,
    /// 1 画素に 3 バイト。
    Bits24,
    /// 1 画素に 4 バイト。
    Bits32,
    /// 横 2 画素に 4 バイト (YUY2・UYVY)。
    Pair,
    /// 1 画素に 1 バイトの明るさの面と、その後ろに半分の大きさの色の面 (YV12・NV12)。
    Planar,
    /// 4×4 画素に 8 バイト (DXT1)。
    Block8,
    /// 4×4 画素に 16 バイト (DXT2 から DXT5)。
    Block16,
}

/// 面の画素の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// 32 ビット、赤 0xFF0000・緑 0xFF00・青 0xFF (上の 8 ビットは色に使わない)。
    Rgb32,
    /// 32 ビット、赤 0xFF0000・緑 0xFF00・青 0xFF と、上の 8 ビットの α。
    Argb32,
    /// 24 ビット、赤 0xFF0000・緑 0xFF00・青 0xFF。
    Rgb24,
    /// 16 ビット、赤 0x7C00・緑 0x3E0・青 0x1F。
    Rgb555,
    /// 16 ビット、赤 0xF800・緑 0x7E0・青 0x1F。
    Rgb565,
    /// 16 ビット、[`Format::Rgb555`] の色と、一番上のビットの α。
    Argb1555,
    /// 16 ビット、赤 0xF00・緑 0xF0・青 0xF と、上の 4 ビットの α。
    Argb4444,
    /// 8 ビット、色表の番号。
    Indexed8,
    /// 色として読まない画素。
    Raw(Cell),
}

/// 一続きに置かれる画素のまとまり: 幅・高さ (画素) とバイト数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unit {
    /// 幅 (画素)。
    pub width: u32,
    /// 高さ (行)。
    pub height: u32,
    /// バイト数。
    pub bytes: u32,
}

impl Format {
    /// 色として読む形式の全て。
    pub const COLORS: [Format; 8] =
        [Format::Rgb32, Format::Argb32, Format::Rgb24, Format::Rgb555, Format::Rgb565, Format::Argb1555, Format::Argb4444, Format::Indexed8];

    /// 一続きに置かれる画素のまとまり。
    ///
    /// # 契約
    /// - 後: 32 ビットは 1×1 に 4 バイト、24 ビットは 3、16 ビットは 2、8 ビットは 1。並びは [`Cell`] の決めたまとまり @test(planes_address_each_pixel_once)
    #[must_use]
    pub const fn unit(self) -> Unit {
        let (width, height, bytes) = match self {
            Format::Rgb32 | Format::Argb32 | Format::Raw(Cell::Bits32) => (1, 1, 4),
            Format::Rgb24 | Format::Raw(Cell::Bits24) => (1, 1, 3),
            Format::Rgb555 | Format::Rgb565 | Format::Argb1555 | Format::Argb4444 | Format::Raw(Cell::Bits16) => (1, 1, 2),
            Format::Indexed8 | Format::Raw(Cell::Bits8 | Cell::Planar) => (1, 1, 1),
            Format::Raw(Cell::Bits4) => (2, 1, 1),
            Format::Raw(Cell::Bits2) => (4, 1, 1),
            Format::Raw(Cell::Bits1) => (8, 1, 1),
            Format::Raw(Cell::Pair) => (2, 1, 4),
            Format::Raw(Cell::Block8) => (4, 4, 8),
            Format::Raw(Cell::Block16) => (4, 4, 16),
        };
        Unit { width, height, bytes }
    }

    /// まとまり一つのバイト数 ([`Format::is_flat`] なら一画素のバイト数)。
    ///
    /// # 契約
    /// - 後: [`Format::unit`] のバイト数 @test(planes_address_each_pixel_once)
    ///
    /// 篩型で絞らない: 列挙子を見るだけ
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn bytes(self) -> u32 {
        self.unit().bytes
    }

    /// 画素の一行が占めるバイト数 (行の幅へ揃える前)。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: `width` 画素を覆うまとまりのバイト数 @test(sake::guests ddformat::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 幅はどの値でも (溢れを調べる)
    #[must_use]
    #[flux_rs::spec(fn(Self, u32) -> Option<u32>)]
    pub const fn row(self, width: u32) -> Option<u32> {
        let unit = self.unit();
        width.div_ceil(unit.width).checked_mul(unit.bytes)
    }

    /// `height` 画素の高さの面のメモリの行の数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: `height` を覆うまとまりの行の数。YV12・NV12 は色の面の半分の行を足す @test(sake::guests ddformat::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 高さはどの値でも (溢れを調べる)
    #[must_use]
    #[flux_rs::spec(fn(Self, u32) -> Option<u32>)]
    pub const fn rows(self, height: u32) -> Option<u32> {
        let rows = height.div_ceil(self.unit().height);
        match self {
            Format::Raw(Cell::Planar) => rows.checked_add(rows.div_ceil(2)),
            Format::Rgb32 | Format::Argb32 | Format::Rgb24 | Format::Rgb555 | Format::Rgb565 | Format::Argb1555 | Format::Argb4444 | Format::Indexed8 | Format::Raw(_) => Some(rows),
        }
    }

    /// 画素ごとに決まったバイト数で置かれるか。
    ///
    /// # 契約
    /// - 後: まとまりが 1×1 の画素で、後ろに別の面の無い形式だけ真 @test(planes_address_each_pixel_once)
    ///
    /// 篩型で絞らない: 列挙子を見るだけ
    #[must_use]
    #[flux_rs::spec(fn(Self) -> bool)]
    pub const fn is_flat(self) -> bool {
        let Unit { width, height, bytes: _ } = self.unit();
        width == 1 && height == 1 && !matches!(self, Format::Raw(Cell::Planar))
    }

    /// 生の画素の値のうち、メモリに書くビット。
    ///
    /// # 契約
    /// - 後: 一画素のバイト数だけの下のビット @test(planes_address_each_pixel_once)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn mask(self) -> u32 {
        match self.unit().bytes {
            1 => 0xFF,
            2 => 0xFFFF,
            3 => 0x00FF_FFFF,
            _ => 0xFFFF_FFFF,
        }
    }

    /// 色のキー `low` のうち画素と比べる値。
    ///
    /// 実機: 画素に収まらないビットは落とし、32 ビットの面は上の 8 ビットも比べる (kikizake ddraw の key)。
    ///
    /// # 契約
    /// - 後: 画素のバイトに入るビットだけの値。もう一度掛けても変わらない @kani(ddraw_keys_fit_the_pixel)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self, u32) -> u32)]
    pub const fn keyed(self, low: u32) -> u32 {
        low & self.mask()
    }

    /// GDI と描画が読む色マスク。色表の番号と、GDI の描かない画素なら `None`。
    ///
    /// # 契約
    /// - 拒む: 8 ビットの索引と A4R4G4B4 と [`Format::Raw`] なら `None` @test(planes_address_each_pixel_once)
    /// - 後: 32 ビットと 24 ビットは 8-8-8、16 ビットは 5-5-5 か 5-6-5 @test(planes_address_each_pixel_once)
    #[must_use]
    pub const fn masks(self) -> Option<Masks> {
        match self {
            Format::Rgb32 | Format::Argb32 | Format::Rgb24 => Some(Masks::RGB888),
            Format::Rgb555 | Format::Argb1555 => Some(Masks::RGB555),
            Format::Rgb565 => Some(Masks::RGB565),
            Format::Argb4444 | Format::Indexed8 | Format::Raw(_) => None,
        }
    }
}


/// 面の矩形 (左上を含み、右下を含まない)。
pub type Rect = crate::win::geom::Rect<i32>;

/// 面の画素の並び (上の行から)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plane {
    width: u32,
    height: u32,
    pitch: u32,
    format: Format,
}

impl Plane {
    /// 行の幅を `align` の倍数に揃えた面。
    ///
    /// # 契約
    /// - 拒む: 大きさか `align` が 0 か、全体のバイト数が 32 ビットに収まらなければ `None` @test(planes_address_each_pixel_once)
    /// - 後: 行の幅が一行のバイト数を `align` の倍数に切り上げた数の面 @test(pitches_round_rows_up_to_the_alignment)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (溢れを調べる)
    #[flux_rs::spec(fn(u32, u32, Format, u32) -> Option<Plane>)]
    pub fn aligned(width: u32, height: u32, format: Format, align: u32) -> Option<Plane> {
        let pitch = format.row(width)?.checked_next_multiple_of(align)?;
        Plane::with_pitch(width, height, pitch, format)
    }

    /// システムメモリの DirectDraw の面。行の幅は 8 の倍数 (実機: 33 画素の 32 ビットは 136、
    /// 13 画素の 8 ビットは 16、64 画素の 32 ビットは 256)。
    ///
    /// # 契約
    /// - 拒む: 大きさが 0 か、全体のバイト数が 32 ビットに収まらなければ `None` @test(planes_address_each_pixel_once)
    /// - 後: 行の幅が一行のバイト数を 8 の倍数に切り上げた数の面 @test(pitches_round_rows_up_to_the_alignment)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(u32, u32, Format) -> Option<Plane>)]
    pub fn surface(width: u32, height: u32, format: Format) -> Option<Plane> {
        Plane::aligned(width, height, format, 8)
    }

    /// 行の間に隙間の無い並び (ウィンドウの面)。
    ///
    /// # 契約
    /// - 拒む: 大きさが 0 か、全体のバイト数が 32 ビットに収まらなければ `None` @test(planes_address_each_pixel_once)
    /// - 後: 行の幅が一行のバイト数の面 @test(planes_address_each_pixel_once)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(u32, u32, Format) -> Option<Plane>)]
    pub fn packed(width: u32, height: u32, format: Format) -> Option<Plane> {
        Plane::with_pitch(width, height, format.row(width)?, format)
    }

    /// # 契約
    /// - 拒む: 大きさが 0 か、行の幅と高さの積が 32 ビットに収まらなければ `None`
    /// - 後: その大きさ・行の幅・形式の面
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(u32, u32, u32, Format) -> Option<Plane>)]
    fn with_pitch(width: u32, height: u32, pitch: u32, format: Format) -> Option<Plane> {
        if width == 0 || height == 0 {
            return None;
        }
        pitch.checked_mul(format.rows(height)?)?;
        Some(Plane { width, height, pitch, format })
    }

    /// 幅 (画素)。
    ///
    /// # 契約
    /// - 後: 幅 (画素) @test(planes_address_each_pixel_once)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn width(self) -> u32 {
        self.width
    }

    /// 高さ (行)。
    ///
    /// # 契約
    /// - 後: 高さ (行) @test(planes_address_each_pixel_once)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn height(self) -> u32 {
        self.height
    }

    /// 行の幅 (バイト)。
    ///
    /// # 契約
    /// - 後: 行の幅 (バイト) @test(pitches_round_rows_up_to_the_alignment)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn pitch(self) -> u32 {
        self.pitch
    }

    /// 画素の形式。
    ///
    /// # 契約
    /// - 後: 画素の形式 @test(planes_address_each_pixel_once)
    #[must_use]
    pub const fn format(self) -> Format {
        self.format
    }

    /// 全体のバイト数。
    ///
    /// # 契約
    /// - 後: 行の幅とメモリの行の数の積 (作るときに収まると確かめてある) @test(pitches_round_rows_up_to_the_alignment)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn bytes(self) -> u32 {
        match self.format.rows(self.height) {
            Some(rows) => self.pitch.wrapping_mul(rows),
            None => 0,
        }
    }

    /// 面の全体の矩形。
    ///
    /// # 契約
    /// - 後: 左上が原点で、面と同じ大きさの矩形 @test(planes_address_each_pixel_once)
    #[must_use]
    pub fn bounds(self) -> Rect {
        Rect::at(0, 0, self.width, self.height).unwrap_or(Rect { left: 0, top: 0, right: 0, bottom: 0 })
    }

    /// 矩形が空でなく、面の中に収まるか。
    ///
    /// # 契約
    /// - 後: 矩形が空でなく、四辺が面の中に収まれば真 @test(planes_address_each_pixel_once)
    #[must_use]
    pub fn contains(self, rect: Rect) -> bool {
        rect.width().is_some()
            && rect.height().is_some()
            && rect.left >= 0
            && rect.top >= 0
            && i64::from(rect.right) <= i64::from(self.width)
            && i64::from(rect.bottom) <= i64::from(self.height)
    }

    /// 画素 (x, y) を持つまとまりの、先頭からのバイトの位置。
    ///
    /// # 契約
    /// - 拒む: 面の外の画素なら `None` @test(planes_address_each_pixel_once)
    /// - 後: 画素ごとに異なり、画素のバイト数だけの余地を全体の中に残す位置 @test(planes_address_each_pixel_once)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self, u32, u32) -> Option<u32>)]
    pub fn offset(self, x: u32, y: u32) -> Option<u32> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let unit = self.format.unit();
        y.checked_div(unit.height)?.checked_mul(self.pitch)?.checked_add(x.checked_div(unit.width)?.checked_mul(unit.bytes)?)
    }

    /// 角 (x, y) の先頭からのバイトの位置。画素の間の角なので、右と下の端も含む。
    ///
    /// # 契約
    /// - 拒む: 面の外の角なら `None` @test(planes_address_each_pixel_once)
    /// - 後: 角が画素の左上ならその画素の位置。右端は行の画素の終わり、下端は次の行の位置 @test(planes_address_each_pixel_once)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self, u32, u32) -> Option<u32>)]
    pub fn corner(self, x: u32, y: u32) -> Option<u32> {
        if x > self.width || y > self.height {
            return None;
        }
        y.div_ceil(self.format.unit().height).checked_mul(self.pitch)?.checked_add(self.format.row(x)?)
    }

    /// 行 `top..bottom` の帯: 先頭からのバイトの位置と、帯だけの並び。
    ///
    /// # 契約
    /// - 拒む: 空の範囲か、下が面の高さを超えれば `None` @test(planes_address_each_pixel_once)
    /// - 後: 上の行の先頭の位置と、幅と行の幅を保って高さを範囲の行の数にした面 @test(planes_address_each_pixel_once)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self, u32, u32) -> Option<(u32, Plane)>)]
    pub fn band(self, top: u32, bottom: u32) -> Option<(u32, Plane)> {
        if top >= bottom || bottom > self.height {
            return None;
        }
        Some((self.corner(0, top)?, Plane { height: bottom.checked_sub(top)?, ..self }))
    }

    /// 画素の生の値を読む。
    ///
    /// # 契約
    /// - 拒む: 面の外の画素か、バイト列が足りなければ `None` @test(planes_address_each_pixel_once)
    /// - 後: その画素の生の値 (最後に `put` した値の形式のビット) @test(planes_address_each_pixel_once)
    #[must_use]
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(Self, &[u8], u32, u32) -> Option<u32>)]
    pub fn get(self, bytes: &[u8], x: u32, y: u32) -> Option<u32> {
        let at = usize::try_from(self.offset(x, y)?).ok()?;
        pixels::read_le(bytes, at, usize::try_from(self.format.bytes()).ok()?)
    }

    /// 画素の生の値を書く。
    ///
    /// # 契約
    /// - 拒む: 面の外の画素か、バイト列が足りなければ `None` (何も書かない) @test(planes_address_each_pixel_once)
    /// - 後: その画素のバイトだけに、値の形式のビットを書く @test(planes_address_each_pixel_once)
    /// - 変える: bytes
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self, &mut [u8], u32, u32, u32) -> Option<()>)]
    pub fn put(self, bytes: &mut [u8], x: u32, y: u32, raw: u32) -> Option<()> {
        let at = usize::try_from(self.offset(x, y)?).ok()?;
        pixels::write_le(bytes, at, usize::try_from(self.format.bytes()).ok()?, raw)
    }
}
