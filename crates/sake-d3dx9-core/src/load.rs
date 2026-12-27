//! D3DXLoadSurfaceFromMemory の画素の直し方: 形式の変換、色抜き、大きさの変え方、ディザ。
//!
//! 規則は、自作の面に読み込ませた Windows の d3dx9_35 の答えに合わせた (guest/d3dxload.golden)。
//!
//! 画素は A・R・G・B の単精度 (0 から 1) にして扱う。大きさを変える直し方は、軸ごとの「元の番と重み」の並び ([`kernel`]) で表し、
//! 二次元の重みは二つの軸の重みの積である。

use sake_geom::Size;
use sake_num::Clamped as _;
use sake_raster::single::{floor_i32, narrow, nearest_f32};

#[cfg(test)]
mod tests;

/// 画素の形式。直し方を実機で測ったもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// D3DFMT_R8G8B8。
    R8G8B8,
    /// D3DFMT_A8R8G8B8。
    A8R8G8B8,
    /// D3DFMT_X8R8G8B8。
    X8R8G8B8,
    /// D3DFMT_R5G6B5。
    R5G6B5,
    /// D3DFMT_X1R5G5B5。
    X1R5G5B5,
    /// D3DFMT_A1R5G5B5。
    A1R5G5B5,
    /// D3DFMT_A4R4G4B4。
    A4R4G4B4,
    /// D3DFMT_A8。
    A8,
    /// D3DFMT_X4R4G4B4。
    X4R4G4B4,
    /// D3DFMT_A8B8G8R8。
    A8B8G8R8,
    /// D3DFMT_X8B8G8R8。
    X8B8G8R8,
    /// D3DFMT_L8。
    L8,
    /// D3DFMT_A8L8。
    A8L8,
    /// D3DFMT_L16。
    L16,
    /// D3DFMT_A16B16G16R16。
    A16B16G16R16,
    /// D3DFMT_A2B10G10R10。
    A2B10G10R10,
    /// D3DFMT_A2R10G10B10。
    A2R10G10B10,
}

/// 段の数。`mips` が 0 なら `size` の長い辺が 1 になるまで。
///
/// # 契約
/// - 後: 上の通り @test(a_full_chain_ends_at_one_texel)
///
/// 篩型で絞らない: どの値でも (数えるだけ)
#[must_use]
pub const fn level_count(mips: u32, size: Size<u32>) -> u32 {
    if mips != 0 {
        return mips;
    }
    let longest = if size.width > size.height { size.width } else { size.height };
    u32::BITS.saturating_sub(longest.leading_zeros())
}

/// 成分の位置 (下の桁から何桁目か) と幅。幅が 0 の成分は形式に無い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Field {
    shift: u32,
    width: u32,
}

const fn field(shift: u32, width: u32) -> Field {
    Field { shift, width }
}

/// 無い成分。
const NONE: Field = field(0, 0);

/// 輝度の赤・緑・青の重み。
const LUMINANCE: [f32; 3] = [0.2125, 0.7154, 0.0721];

/// ディザの並び。`DITHER[y % 4][x % 4]` に 1/2 を足して 16 で割った値を、切り捨ての前に足す。x と y は書く矩形の左上から数える。
const DITHER: [[u8; 4]; 4] = [[15, 7, 13, 5], [9, 1, 11, 3], [12, 4, 14, 6], [10, 2, 8, 0]];

impl Format {
    /// 全ての形式。
    pub const ALL: [Format; 17] = [
        Format::R8G8B8,
        Format::A8R8G8B8,
        Format::X8R8G8B8,
        Format::R5G6B5,
        Format::X1R5G5B5,
        Format::A1R5G5B5,
        Format::A4R4G4B4,
        Format::A8,
        Format::X4R4G4B4,
        Format::A8B8G8R8,
        Format::X8B8G8R8,
        Format::L8,
        Format::A8L8,
        Format::L16,
        Format::A16B16G16R16,
        Format::A2B10G10R10,
        Format::A2R10G10B10,
    ];

    /// D3DFORMAT の値。
    ///
    /// # 契約
    /// - 後: [`Format::from_code`] の逆 @test(codes_round_trip)
    ///
    /// 篩型で絞らない: 形式はどれでも (表を引くだけ)
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Format::R8G8B8 => 20,
            Format::A8R8G8B8 => 21,
            Format::X8R8G8B8 => 22,
            Format::R5G6B5 => 23,
            Format::X1R5G5B5 => 24,
            Format::A1R5G5B5 => 25,
            Format::A4R4G4B4 => 26,
            Format::A8 => 28,
            Format::X4R4G4B4 => 30,
            Format::A8B8G8R8 => 32,
            Format::X8B8G8R8 => 33,
            Format::L8 => 50,
            Format::A8L8 => 51,
            Format::L16 => 81,
            Format::A16B16G16R16 => 36,
            Format::A2B10G10R10 => 31,
            Format::A2R10G10B10 => 35,
        }
    }

    /// D3DFORMAT の値の形式。直し方を測っていない形式は `None`。
    ///
    /// # 契約
    /// - 拒む: 測っていない値は `None`
    /// - 後: その値の形式 @test(codes_round_trip)
    ///
    /// 篩型で絞らない: 値はどの値でも (表を引くだけ)
    #[must_use]
    pub fn from_code(code: u32) -> Option<Format> {
        Format::ALL.into_iter().find(|format| format.code() == code)
    }

    /// 幅 `width` 画素の一行のバイト数。
    ///
    /// # 契約
    /// - 後: 幅掛ける [`Format::bytes`] (収まらなければ最大で止まる) @test(rows_hold_every_pixel)
    ///
    /// 篩型で絞らない: 幅はどの値でも (掛けるだけ)
    #[must_use]
    pub const fn row_bytes(self, width: u32) -> u32 {
        width.saturating_mul(self.bytes())
    }

    /// 一画素のバイト数。
    ///
    /// # 契約
    /// - 後: 1 から 8 @test(encoded_pixels_have_the_formats_size)
    ///
    /// 篩型で絞らない: 形式はどれでも (表を引くだけ)
    #[must_use]
    pub const fn bytes(self) -> u32 {
        match self {
            Format::A8 | Format::L8 => 1,
            Format::R5G6B5 | Format::X1R5G5B5 | Format::A1R5G5B5 | Format::A4R4G4B4 | Format::X4R4G4B4 | Format::A8L8 | Format::L16 => 2,
            Format::R8G8B8 => 3,
            Format::A8R8G8B8 | Format::X8R8G8B8 | Format::A8B8G8R8 | Format::X8B8G8R8 | Format::A2B10G10R10 | Format::A2R10G10B10 => 4,
            Format::A16B16G16R16 => 8,
        }
    }

    /// A・R・G・B の成分の位置。輝度の形式は赤の位置に輝度を置き、緑と青は無い。
    const fn fields(self) -> [Field; 4] {
        match self {
            Format::R8G8B8 | Format::X8R8G8B8 => [NONE, field(16, 8), field(8, 8), field(0, 8)],
            Format::A8R8G8B8 => [field(24, 8), field(16, 8), field(8, 8), field(0, 8)],
            Format::R5G6B5 => [NONE, field(11, 5), field(5, 6), field(0, 5)],
            Format::X1R5G5B5 => [NONE, field(10, 5), field(5, 5), field(0, 5)],
            Format::A1R5G5B5 => [field(15, 1), field(10, 5), field(5, 5), field(0, 5)],
            Format::A4R4G4B4 => [field(12, 4), field(8, 4), field(4, 4), field(0, 4)],
            Format::X4R4G4B4 => [NONE, field(8, 4), field(4, 4), field(0, 4)],
            Format::A8 => [field(0, 8), NONE, NONE, NONE],
            Format::A8B8G8R8 => [field(24, 8), field(0, 8), field(8, 8), field(16, 8)],
            Format::X8B8G8R8 => [NONE, field(0, 8), field(8, 8), field(16, 8)],
            Format::L8 => [NONE, field(0, 8), NONE, NONE],
            Format::A8L8 => [field(8, 8), field(0, 8), NONE, NONE],
            Format::L16 => [NONE, field(0, 16), NONE, NONE],
            Format::A16B16G16R16 => [field(48, 16), field(0, 16), field(16, 16), field(32, 16)],
            Format::A2B10G10R10 => [field(30, 2), field(0, 10), field(10, 10), field(20, 10)],
            Format::A2R10G10B10 => [field(30, 2), field(20, 10), field(10, 10), field(0, 10)],
        }
    }

    /// どの成分も 8 ビット以下か。
    fn narrow(self) -> bool {
        self.fields().iter().all(|at| at.width <= 8)
    }

    const fn luminance(self) -> bool {
        matches!(self, Format::L8 | Format::A8L8 | Format::L16)
    }

    /// この形式の画素の色 `color` が色抜きの色 `key` (A8R8G8B8) と同じか。16 ビットの成分は `key` の 8 ビットの値の 257 倍と
    /// 比べ、他の形式は画素を 8 ビットに丸めて比べる (guest/d3dxtexwide.golden の色抜き)。
    fn matches_key(self, color: [f32; 4], key: u32) -> bool {
        match self {
            Format::L16 | Format::A16B16G16R16 => {
                let [blue, green, red, alpha] = key.to_le_bytes();
                let widened: Vec<u8> = [red, green, blue, alpha].into_iter().flat_map(|value| [value, value]).collect();
                Format::A16B16G16R16.encode(color, 0.5, Precision::Double).as_slice() == widened
            }
            Format::R8G8B8
            | Format::A8R8G8B8
            | Format::X8R8G8B8
            | Format::R5G6B5
            | Format::X1R5G5B5
            | Format::A1R5G5B5
            | Format::A4R4G4B4
            | Format::A8
            | Format::X4R4G4B4
            | Format::A8B8G8R8
            | Format::X8B8G8R8
            | Format::L8
            | Format::A8L8
            | Format::A2B10G10R10
            | Format::A2R10G10B10 => {
                let [b0, b1, b2, b3, ..] = Format::A8R8G8B8.encode(color, 0.5, Precision::Double);
                u32::from_le_bytes([b0, b1, b2, b3]) == key
            }
        }
    }

    /// 一画素のバイトを A・R・G・B にする。無い成分は、アルファが 1、色が 0 (A8 の色は 0、輝度は三色とも同じ)。
    ///
    /// # 契約
    /// - 前: `pixel` は [`Format::bytes`] 個 @caller
    /// - 後: 各成分は 0 から 1 @test(decoded_colors_are_in_range)
    ///
    /// 篩型で絞らない: バイトはどの値でも (足りない分は 0 と読む)
    #[must_use]
    pub fn decode(self, pixel: &[u8]) -> [f32; 4] {
        let word = word_of(pixel);
        let [alpha, red, green, blue] = self.fields().map(|at| part(word, at));
        let color = if self.luminance() { [red, red, red] } else { [red, green, blue].map(|value| value.unwrap_or(0.0)).map(Some) };
        let [red, green, blue] = color.map(|value| value.unwrap_or(0.0));
        [alpha.unwrap_or(1.0), red, green, blue]
    }

    /// A・R・G・B の画素を、切り捨ての前に `bias` を足してこの形式のバイトにする。`precision` は掛けて足す計算の幅。
    ///
    /// # 契約
    /// - 後: [`Format::bytes`] 個が有効な八バイト。成分は `floor(値 * 最大 + bias)` を 0 と最大の間に止めたもの。無い成分の桁は 0 @test(encoded_pixels_have_the_formats_size) @test(decoding_an_encoded_pixel_keeps_it)
    ///
    /// 篩型で絞らない: 値はどの値でも (0 と最大の間に止める)
    #[must_use]
    pub fn encode(self, [alpha, red, green, blue]: [f32; 4], bias: f32, precision: Precision) -> [u8; 8] {
        let [red_weight, green_weight, blue_weight] = LUMINANCE;
        let red = if self.luminance() { red * red_weight + green * green_weight + blue * blue_weight } else { red };
        let word = self.fields().into_iter().zip([alpha, red, green, blue]).fold(0u64, |word, (at, value)| {
            if at.width == 0 {
                return word;
            }
            word | (u64::from(quantized(value, at.width, bias, precision)) << at.shift)
        });
        word.to_le_bytes()
    }
}

/// 段を切り捨てる前の計算の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precision {
    /// 倍精度。
    Double,
    /// 単精度。ちょうど半分に縮める BOX の丸め方 (guest/d3dxtexfile.golden の 565 の段)。8 ビットより広い成分は倍精度
    /// (guest/d3dxtexwide.golden の "rgb mips")。
    Single,
}

/// 語の成分の値 (0 から 1)。成分が無ければ `None`。
fn part(word: u64, at: Field) -> Option<f32> {
    let top = largest(at.width)?;
    let [b0, b1, b2, b3, ..] = (word >> at.shift).to_le_bytes();
    let value = u32::from_le_bytes([b0, b1, b2, b3]) & top;
    Some(real(value) * (1.0 / real(top)))
}

/// `width` 桁の最大の値。0 桁は `None`。
fn largest(width: u32) -> Option<u32> {
    (width != 0).then(|| (1u32 << width.min(31)).saturating_sub(1))
}

fn real(value: u32) -> f32 {
    nearest_f32(i64::from(value))
}

/// `floor(value * 最大 + bias)` を 0 と最大の間に止めた値。
fn quantized(value: f32, width: u32, bias: f32, precision: Precision) -> u32 {
    let top = largest(width).unwrap_or(0);
    let scaled = floor_i32(match precision {
        Precision::Single if width <= 8 => f64::from(value * real(top) + bias),
        Precision::Single | Precision::Double => f64::from(value) * f64::from(top) + f64::from(bias),
    });
    u32::try_from(scaled.max(0)).map_or(top, |scaled| scaled.min(top))
}

/// ディザの有無で、幅 `width` の書く矩形の `at` の画素の切り捨ての前に足す値。
/// 奇数の行は、並びの横の位置が幅を四で割った余りだけ左にずれる。立体の面は、偶数の行は面の番号だけ右に、奇数の行は左にずれる。
///
/// # 契約
/// - 後: ディザ無しは 1/2、有りは (並びの値 + 1/2) / 16 @test(dithering_keeps_exact_values)
///
/// 篩型で絞らない: 位置はどの値でも (四で割った余りを使う)
#[must_use]
pub fn bias(dither: bool, At { x, y, z }: At, width: u32) -> f32 {
    if !dither {
        return 0.5;
    }
    let index = |at: u32| usize::from(at.to_le_bytes()[0] % 4);
    let column = if y % 2 == 0 { x.wrapping_add(z) } else { x.wrapping_sub(width).wrapping_sub(z) };
    let rank = DITHER.get(index(y)).and_then(|row| row.get(index(column))).copied().unwrap_or(0);
    (f32::from(rank) + 0.5) / 16.0
}

/// 大きさの変え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// D3DX_FILTER_NONE: 左上から写し、足りない所は透明な黒。
    None,
    /// D3DX_FILTER_POINT。
    Point,
    /// D3DX_FILTER_LINEAR。
    Linear,
    /// D3DX_FILTER_TRIANGLE。
    Triangle,
    /// D3DX_FILTER_BOX: どの軸もちょうど半分 (か 1 から 1) なら 2x2 の平均、そうでなければ三角。
    Box,
}

/// フィルタの旗の意味。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Filter {
    /// 大きさの変え方。
    pub kind: Kind,
    /// 左右の端を折り返す (D3DX_FILTER_MIRROR_U)。折り返さなければ反対の端につながる。
    pub mirror_u: bool,
    /// 上下の端を折り返す (D3DX_FILTER_MIRROR_V)。
    pub mirror_v: bool,
    /// 奥行きの端を折り返す (D3DX_FILTER_MIRROR_W)。
    pub mirror_w: bool,
    /// ディザ (D3DX_FILTER_DITHER)。
    pub dither: bool,
}

/// フィルタの旗を読めない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 変え方の番号が 1 から 5 の外か、知らない旗: D3DERR_INVALIDCALL。
    Invalid,
    /// 直し方を実機で測っていない旗 (誤差拡散と sRGB)。
    Unmeasured,
}

/// D3DX_DEFAULT: TRIANGLE | DITHER。
const DEFAULT: u32 = u32::MAX;

impl Filter {
    /// 立体を `from` から `to` にするときに、和を取る順の丸めを実機で決められていないか。
    ///
    /// # 契約
    /// - 後: 大きさが変わり、ディザが無く、POINT と NONE と、ちょうど半分の BOX でないとき @test(dithered_and_point_solids_are_pinned) @test(sake::guests d3dxtexcube::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: どの値でも (比べるだけ)
    #[must_use]
    pub fn unpinned(self, from: Cells, to: Cells) -> bool {
        let boxed = self.kind == Kind::Box && halved_solid(from, to);
        from != to && !self.dither && !boxed && matches!(self.kind, Kind::Linear | Kind::Triangle | Kind::Box)
    }

    /// 立方体の面を `from` から `to` にするときに、和を取る順の丸めを実機で決められていないか。
    ///
    /// # 契約
    /// - 後: ディザの無い TRIANGLE か半分でない BOX で、どちらかの辺が縮むとき @test(a_shrunk_cube_face_is_unpinned) @test(sake::guests d3dxtexcube::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: どの値でも (比べるだけ)
    #[must_use]
    pub fn unpinned_on_face(self, from: Size<u32>, to: Size<u32>) -> bool {
        let halved = from.width == to.width.saturating_mul(2) && from.height == to.height.saturating_mul(2);
        let shrunk = to.width < from.width || to.height < from.height;
        shrunk && !self.dither && (self.kind == Kind::Triangle || self.kind == Kind::Box && !halved)
    }

    /// 立方体の面を画像から読むときのフィルタ: 面の端はつながず折り返す。
    ///
    /// # 契約
    /// - 後: 左右も上下も折り返す @test(a_cube_face_mirrors_its_edges) @test(sake::guests d3dxtexcube::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: どの値でも (旗を立てるだけ)
    #[must_use]
    pub const fn on_cube_face(self) -> Filter {
        Filter { mirror_u: true, mirror_v: true, ..self }
    }

    /// 旗の値を読む。
    ///
    /// # 契約
    /// - 拒む: 上の [`Refused`]
    /// - 後: D3DX_DEFAULT は TRIANGLE | DITHER @test(the_default_filter_is_a_dithered_triangle)
    ///
    /// 篩型で絞らない: 値はどの値でも (読めなければ理由を返す)
    pub const fn read(flags: u32) -> Result<Filter, Refused> {
        let flags = if flags == DEFAULT { 4 | 0x8_0000 } else { flags };
        let kind = match flags & 0xFFFF {
            1 => Kind::None,
            2 => Kind::Point,
            3 => Kind::Linear,
            4 => Kind::Triangle,
            5 => Kind::Box,
            _ => return Err(Refused::Invalid),
        };
        if flags & 0x70_0000 != 0 {
            return Err(Refused::Unmeasured);
        }
        if flags & !0x7F_FFFF != 0 {
            return Err(Refused::Invalid);
        }
        Ok(Filter { kind, mirror_u: flags & 0x1_0000 != 0, mirror_v: flags & 0x2_0000 != 0, mirror_w: flags & 0x4_0000 != 0, dither: flags & 0x8_0000 != 0 })
    }
}

/// 一つの軸の、書く位置ごとの (元の番, 重み) の並び。
pub type Taps = Vec<Vec<(u32, f32)>>;

/// 一つの軸の大きさの変え方。
#[derive(Clone, Copy, Debug)]
pub struct Axis {
    /// 元の個数。
    pub from: u32,
    /// 書く個数。
    pub to: u32,
    /// 端で折り返すか。
    pub mirror: bool,
    /// どの軸もちょうど半分 (か 1 から 1) か。
    pub halved: bool,
}

/// 元の `from` 個を書く `to` 個にする軸の重み。
///
/// # 契約
/// - 後: `to` 個。元の番は `from` より小さい @test(kernels_stay_inside_the_source) 重みの和は、NONE の範囲の外を除いて 1 @test(kernel_weights_add_up_to_one)
///
/// 篩型で絞らない: 大きさはどの値でも (0 なら空の並び)
#[must_use]
pub fn kernel(kind: Kind, Axis { from, to, mirror, halved }: Axis) -> Taps {
    if from == 0 {
        return (0..to).map(|_| Vec::new()).collect();
    }
    (0..to)
        .map(|at| match kind {
            Kind::None => (at < from).then_some((at, 1.0)).into_iter().collect(),
            Kind::Point => point(at, from, to),
            Kind::Linear => linear(at, from, to, mirror),
            Kind::Box if halved => boxed(at, from, to),
            Kind::Triangle | Kind::Box => triangle(at, from, to, mirror),
        })
        .collect()
}

/// どの軸もちょうど半分 (か 1 から 1) か。
///
/// # 契約
/// - 後: 上の通り @test(only_exact_halves_use_the_box)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[must_use]
pub fn halved(from: Size<u32>, to: Size<u32>) -> bool {
    <[u32; 2]>::from(from).into_iter().zip(<[u32; 2]>::from(to)).all(|(from, to)| (from == 1 && to == 1) || to.checked_mul(2) == Some(from))
}

/// 元の番 `at` を、範囲の中へ折り返すか回して入れる。
fn wrapped(at: i64, from: u32, mirror: bool) -> u32 {
    let from = i64::from(from).max(1);
    let inside = if mirror {
        let span = from.saturating_mul(2);
        let at = at.rem_euclid(span);
        if at < from { at } else { span.saturating_sub(1).saturating_sub(at) }
    } else {
        at.rem_euclid(from)
    };
    u32::clamped(inside)
}

/// 点: 16.16 の固定小数の刻みの、切り捨ての番。
fn point(at: u32, from: u32, to: u32) -> Vec<(u32, f32)> {
    let step = (u64::from(from) << 16).checked_div(u64::from(to)).unwrap_or(0);
    let index = u32::clamped(u64::from(at).saturating_mul(step) >> 16);
    vec![(index.min(from.saturating_sub(1)), 1.0)]
}

/// 線形: 書く画素の中心の元の位置 `(at + 1/2) * from / to - 1/2` を単精度で丸めた両隣。
fn linear(at: u32, from: u32, to: u32, mirror: bool) -> Vec<(u32, f32)> {
    let twice = i64::from(at).saturating_mul(2).saturating_add(1);
    let above = twice.saturating_mul(i64::from(from));
    let below = i64::from(to).saturating_mul(2);
    // 正確な位置の床。単精度で丸めた位置は、整数から 1 / (2 * to) より近づかないので、床は変わらない。
    let first = above.saturating_sub(i64::from(to)).div_euclid(below.max(1));
    let center = narrow(f64::from(nearest_f32(above)) / f64::from(nearest_f32(below.max(1))));
    let part = narrow(f64::from(center) - 0.5 - f64::from(nearest_f32(first)));
    vec![(wrapped(first, from, mirror), 1.0 - part), (wrapped(first.saturating_add(1), from, mirror), part)]
}

/// 箱: 隣り合う二つの平均。1 から 1 はそのまま。
fn boxed(at: u32, from: u32, to: u32) -> Vec<(u32, f32)> {
    if from == to {
        return vec![(at, 1.0)];
    }
    let first = at.saturating_mul(2);
    vec![(first.min(from.saturating_sub(1)), 0.5), (first.saturating_add(1).min(from.saturating_sub(1)), 0.5)]
}

/// 三角: 書く画素が元で覆う範囲 `[at * from / to, (at + 1) * from / to]` に、元の画素 `u` の中心 `u + 1/2` を頂とする半幅 1 の三角が
/// 重なる面積を、範囲の幅で割った重み。
fn triangle(at: u32, from: u32, to: u32, mirror: bool) -> Vec<(u32, f32)> {
    // 長さは 2 * to 倍した整数で数える。
    let (from_long, to_long) = (i64::from(from), i64::from(to));
    let start = i64::from(at).saturating_mul(from_long).saturating_mul(2);
    let end = start.saturating_add(from_long.saturating_mul(2));
    let half = to_long.saturating_mul(2);
    let below = i64::from(at).saturating_mul(from_long).div_euclid(to_long.max(1)).saturating_sub(2);
    let above = i64::from(at).saturating_add(1).saturating_mul(from_long).div_euclid(to_long.max(1)).saturating_add(2);
    let whole = nearest_f32(to_long.saturating_mul(from_long).saturating_mul(8));
    let mut taps: Vec<(u32, f32)> = Vec::new();
    for texel in below..=above {
        let center = texel.saturating_mul(2).saturating_add(1).saturating_mul(to_long);
        let area = covered(end.saturating_sub(center), half).saturating_sub(covered(start.saturating_sub(center), half));
        if area <= 0 {
            continue;
        }
        let weight = narrow(f64::from(nearest_f32(area)) / f64::from(whole));
        let index = wrapped(texel, from, mirror);
        match taps.iter_mut().find(|(seen, _)| *seen == index) {
            Some((_, sum)) => *sum += weight,
            None => taps.push((index, weight)),
        }
    }
    taps
}

/// 半幅 `half` の三角の、頂から `at` の位置より左の面積の `2 * half^2` 倍。
const fn covered(at: i64, half: i64) -> i64 {
    let all = half.saturating_mul(half).saturating_mul(2);
    if at <= half.saturating_neg() {
        0
    } else if at <= 0 {
        let from = at.saturating_add(half);
        from.saturating_mul(from)
    } else if at < half {
        let left = half.saturating_sub(at);
        all.saturating_sub(left.saturating_mul(left))
    } else {
        all
    }
}

/// 読み込む元か書く先の画素の並び。
#[derive(Clone, Copy, Debug)]
pub struct Image<'a> {
    /// 形式。
    pub format: Format,
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
    /// 行の始まりの間のバイト数。
    pub pitch: u32,
    /// 画素。
    pub bytes: &'a [u8],
}

/// 色を読める画素の並び。
trait Texels {
    /// 大きさ。
    fn cells(&self) -> Cells;
    /// 色抜きをした `at` の画素。並びの外なら `None`。
    fn texel(&self, at: At, key: u32) -> Option<[f32; 4]>;
}

/// 画素の位置。
#[derive(Clone, Copy, Debug)]
pub struct At {
    /// 横。
    pub x: u32,
    /// 縦。
    pub y: u32,
    /// 奥行きの面。
    pub z: u32,
}

/// 大きさと奥行き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cells {
    /// 面の大きさ。
    pub size: Size<u32>,
    /// 奥行き。
    pub depth: u32,
}

impl Cells {
    /// 奥行きの無い一枚。
    const fn flat(size: Size<u32>) -> Cells {
        Cells { size, depth: 1 }
    }
}

/// 奥行きのある読み込む元の画素の並び。
#[derive(Clone, Copy, Debug)]
pub struct Solid<'a> {
    /// 先頭の面 (`bytes` は全部の面)。
    pub slice: Image<'a>,
    /// 奥行き。
    pub depth: u32,
    /// 面の始まりの間のバイト数。
    pub slice_pitch: u32,
}

impl Texels for Image<'_> {
    fn cells(&self) -> Cells {
        Cells::flat(Size { width: self.width, height: self.height })
    }

    fn texel(&self, At { x, y, z }: At, key: u32) -> Option<[f32; 4]> {
        let color = self.format.decode(self.pixel(x, y).filter(|_| z == 0)?);
        Some(keyed(self.format, color, key))
    }
}

impl Texels for Solid<'_> {
    fn cells(&self) -> Cells {
        Cells { size: Size { width: self.slice.width, height: self.slice.height }, depth: self.depth }
    }

    fn texel(&self, At { x, y, z }: At, key: u32) -> Option<[f32; 4]> {
        self.face(z)?.texel(At { x, y, z: 0 }, key)
    }
}

impl<'a> Solid<'a> {
    /// `z` 番目の面。奥行きの外か並びに無ければ `None`。
    fn face(&self, z: u32) -> Option<Image<'a>> {
        let from = u64::from(z).checked_mul(u64::from(self.slice_pitch))?;
        let bytes = self.slice.bytes.get(usize::try_from(from).ok()?..)?;
        (z < self.depth).then_some(Image { bytes, ..self.slice })
    }
}

/// 塊から展開した色の並び (行の順の A・R・G・B)。
#[derive(Clone, Copy, Debug)]
pub struct Colors<'a> {
    /// 大きさ。
    pub size: Size<u32>,
    /// 画素。
    pub colors: &'a [[f32; 4]],
}

impl Texels for Colors<'_> {
    fn cells(&self) -> Cells {
        Cells::flat(self.size)
    }

    fn texel(&self, At { x, y, z }: At, key: u32) -> Option<[f32; 4]> {
        let at = u64::from(y).checked_mul(u64::from(self.size.width))?.checked_add(u64::from(x))?;
        let color = *self.colors.get(usize::try_from(at).ok().filter(|_| z == 0)?)?;
        Some(keyed(Format::A8R8G8B8, color, key))
    }
}

/// 色抜きの色 `key` と同じ色は透明な黒。
fn keyed(format: Format, color: [f32; 4], key: u32) -> [f32; 4] {
    if key != 0 && format.matches_key(color, key) { [0.0; 4] } else { color }
}

impl Image<'_> {
    /// `(x, y)` の画素のバイト。並びの外なら `None`。
    fn pixel(&self, x: u32, y: u32) -> Option<&[u8]> {
        let size = self.format.bytes();
        let start = u64::from(y).checked_mul(u64::from(self.pitch))?.checked_add(u64::from(x).checked_mul(u64::from(size))?)?;
        let start = usize::try_from(start).ok()?;
        self.bytes.get(start..start.checked_add(usize::try_from(size).ok()?)?)
    }
}

/// 同じ形式のままちょうど半分に縮める BOX。成分ごとの整数の平均で、半分は切り上げる。X8R8G8B8 の使わないバイトも平均する
/// (guest/d3dxtexdds.golden の 1555 と X8R8G8B8 の段)。
fn averaged(source: Image<'_>, Size { width, height }: Size<u32>) -> Option<Vec<u8>> {
    let format = source.format;
    let fields = if format == Format::X8R8G8B8 { Format::A8R8G8B8.fields() } else { format.fields() };
    let near = |at: u32, from: u32, to: u32| {
        let first = if from == to { at } else { at.saturating_mul(2) };
        first..if from == to { at.saturating_add(1) } else { first.saturating_add(2) }
    };
    let stride = usize::try_from(format.bytes()).ok()?;
    let mut made = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let mut sums = [0u64; 4];
            let mut count = 0u64;
            for row in near(y, source.height, height) {
                for column in near(x, source.width, width) {
                    let word = word_of(source.pixel(column, row)?);
                    for (sum, at) in sums.iter_mut().zip(fields) {
                        *sum = sum.saturating_add(word >> at.shift & (1u64 << at.width.min(8)).saturating_sub(1));
                    }
                    count = count.saturating_add(1);
                }
            }
            let mut word = 0u64;
            for (sum, at) in sums.into_iter().zip(fields) {
                word |= sum.saturating_add(count / 2).checked_div(count)? << at.shift;
            }
            made.extend_from_slice(word.to_le_bytes().get(..stride)?);
        }
    }
    Some(made)
}

/// 画素のバイトを下の桁から並べた語。
fn word_of(pixel: &[u8]) -> u64 {
    pixel.iter().take(8).rev().fold(0u64, |word, byte| (word << 8) | u64::from(*byte))
}

/// `source` を `to` の形式の `width`×`height` 画素にする。色抜きの色 `key` (A8R8G8B8、0 は無し) の元の画素は透明な黒にする。
///
/// 返すのは行の間に詰め物の無いバイト。形式も大きさも同じで色抜きが無ければ、バイトをそのまま写す。
///
/// # 契約
/// - 拒む: `source` の画素が並びに足りなければ `None`
/// - 後: `width * height` 画素のバイト @test(loads_have_the_targets_size) 同じ形式と大きさは写し @test(the_same_shape_is_copied)
///
/// 篩型で絞らない: 大きさと形式はどの値でも (足りなければ `None`)
#[must_use]
pub fn load(source: Image<'_>, to: Format, size: Size<u32>, filter: Filter, key: u32) -> Option<Vec<u8>> {
    let Size { width, height } = size;
    let empty = source.width == 0 || source.height == 0;
    if !empty && key == 0 && to == source.format && size == (Size { width: source.width, height: source.height }) {
        let mut made = Vec::new();
        for y in 0..height {
            for x in 0..width {
                made.extend_from_slice(source.pixel(x, y)?);
            }
        }
        return Some(made);
    }
    // 大きさが同じなら、どのフィルタでも画素を一つずつ直す (ディザは残る)。
    let same = size == (Size { width: source.width, height: source.height });
    let filter = if same { Filter { kind: Kind::None, ..filter } } else { filter };
    let halved = halved(Size { width: source.width, height: source.height }, size);
    if halved && filter.kind == Kind::Box && !filter.dither && key == 0 && to == source.format && to.narrow() {
        return averaged(source, size);
    }
    packed(&source, to, Cells::flat(size), filter, key)
}

/// `source` を [`load`] と同じ規則で `to` の形式の `cells` の画素にする。奥行きの軸は面の軸と同じに扱い、返すのは面も行も詰めたバイト。
///
/// # 契約
/// - 拒む: `source` の画素が並びに足りなければ `None`
/// - 後: `width * height * depth` 画素のバイト @test(solids_have_the_targets_size) 同じ形式と大きさは写し @test(the_same_solid_is_copied)
///
/// 篩型で絞らない: 大きさと形式はどの値でも (足りなければ `None`)
#[must_use]
pub fn load_solid(source: Solid<'_>, to: Format, cells: Cells, filter: Filter, key: u32) -> Option<Vec<u8>> {
    let same = cells == source.cells();
    if same && key == 0 && to == source.slice.format && source.depth != 0 && source.slice.width != 0 && source.slice.height != 0 {
        let mut made = Vec::new();
        for z in 0..cells.depth {
            made.extend_from_slice(&load(source.face(z)?, to, cells.size, filter, key)?);
        }
        return Some(made);
    }
    let filter = if same { Filter { kind: Kind::None, ..filter } } else { filter };
    packed(&source, to, cells, filter, key)
}

/// `source` を [`load`] と同じ規則で `to` の形式の `size` の画素にする。
///
/// # 契約
/// - 拒む: `source` の画素が並びに足りなければ `None`
/// - 後: `width * height` 画素のバイト @test(colors_load_like_packed_pixels)
///
/// 篩型で絞らない: 大きさと形式はどの値でも (足りなければ `None`)
#[must_use]
pub fn load_colors(source: Colors<'_>, to: Format, size: Size<u32>, filter: Filter, key: u32) -> Option<Vec<u8>> {
    let filter = if size == source.size { Filter { kind: Kind::None, ..filter } } else { filter };
    packed(&source, to, Cells::flat(size), filter, key)
}

/// 立体のどの軸もちょうど半分 (か 1 から 1) か。
fn halved_solid(from: Cells, to: Cells) -> bool {
    halved(from.size, to.size) && ((from.depth == 1 && to.depth == 1) || to.depth.checked_mul(2) == Some(from.depth))
}

fn packed(source: &impl Texels, to: Format, cells: Cells, filter: Filter, key: u32) -> Option<Vec<u8>> {
    let Cells { size: Size { width, height }, depth } = cells;
    let stride = usize::try_from(to.bytes()).ok()?;
    let pixels = u64::from(width).checked_mul(u64::from(height))?.checked_mul(u64::from(depth))?;
    let count = usize::try_from(pixels.checked_mul(u64::from(to.bytes()))?).ok()?;
    let mut made = Vec::with_capacity(count);
    let from = source.cells();
    let halved = halved_solid(from, cells);
    let precision = if filter.kind == Kind::Box && halved && from.depth == 1 { Precision::Single } else { Precision::Double };
    let across = kernel(filter.kind, Axis { from: from.size.width, to: width, mirror: filter.mirror_u, halved });
    let down = kernel(filter.kind, Axis { from: from.size.height, to: height, mirror: filter.mirror_v, halved });
    let deep = kernel(filter.kind, Axis { from: from.depth, to: depth, mirror: filter.mirror_w, halved });
    // ちょうど半分の BOX は画素を順に足し、他は軸ごとの和を先に取る (どちらも実機の丸めと同じ順)。
    let sequential = filter.kind == Kind::Box && halved;
    for (slice, planes) in (0..depth).zip(&deep) {
        for (y, rows) in (0..height).zip(&down) {
            for (x, columns) in (0..width).zip(&across) {
                // 和は内側から横、奥行き、縦の順に取る (guest/d3dxtexcube.golden の丸め)。
                let mut color = [0.0f32; 4];
                for &(row, row_weight) in rows {
                    let mut slab = if sequential { color } else { [0.0f32; 4] };
                    let scale = if sequential { row_weight } else { 1.0 };
                    for &(z, plane_weight) in planes {
                        let mut line = if sequential { slab } else { [0.0f32; 4] };
                        let scale = if sequential { plane_weight * scale } else { 1.0 };
                        for &(column, column_weight) in columns {
                            let texel = source.texel(At { x: column, y: row, z }, key)?;
                            for (sum, value) in line.iter_mut().zip(texel) {
                                *sum += value * (column_weight * scale);
                            }
                        }
                        if sequential {
                            slab = line;
                        } else {
                            for (sum, value) in slab.iter_mut().zip(line) {
                                *sum += value * plane_weight;
                            }
                        }
                    }
                    if sequential {
                        color = slab;
                    } else {
                        for (sum, value) in color.iter_mut().zip(slab) {
                            *sum += value * row_weight;
                        }
                    }
                }
                made.extend_from_slice(to.encode(color, bias(filter.dither, At { x, y, z: slice }, width), precision).get(..stride)?);
            }
        }
    }
    Some(made)
}
