//! 描画先とビットマップの、画素の形式・大きさ・一インチの点の数の規則。オブジェクトに触れない純粋な関数だけを置く。

use sake_save::Save;
use crate::Refusal;
use crate::real::Real;

/// 画面の 1 インチの点の数。
pub const DPI: Real = Real::of(96.0);
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT。
const UNSUPPORTED_FORMAT: u32 = 0x8898_2F80;
/// D2DERR_EXCEEDS_MAX_BITMAP_SIZE。
pub const TOO_LARGE: u32 = 0x8899_001D;
/// 描画先とビットマップの一辺の画素の数の限り (ID2D1RenderTarget::GetMaximumBitmapSize)。
pub const LARGEST: u32 = 0x0080_0000;
/// DXGI_FORMAT_R8G8B8A8_UNORM。
pub const RGBA: u32 = 28;
/// DXGI_FORMAT_A8_UNORM。
const COVERAGE: u32 = 65;
/// DXGI_FORMAT_B8G8R8A8_UNORM。
pub const BGRA: u32 = 87;
/// 透けを掛けた色 (D2D1_ALPHA_MODE_PREMULTIPLIED)。
pub const PREMULTIPLIED: u32 = 1;
/// 透けを見ない色 (D2D1_ALPHA_MODE_IGNORE)。
pub const IGNORED: u32 = 3;
/// 4 画素四方ごとに圧縮した形式 (DXGI_FORMAT_BC1_UNORM)。
const BLOCKS: u32 = 71;
/// 最後の描画先の種類 (D2D1_RENDER_TARGET_TYPE_HARDWARE)。
const LAST_TYPE: u32 = 2;
/// 描画先の使い方 (D2D1_RENDER_TARGET_USAGE) の全ての印。
const USAGES: u32 = 3;
/// 見せ方 (D2D1_PRESENT_OPTIONS) の全ての印。
const PRESENTS: u32 = 3;
/// 画面の描画先の IsSupported と作り方で測った形式。
const WINDOW_MEASURED: [u32; 10] = [0, 2, 10, RGBA, 29, 61, COVERAGE, BGRA, 88, 91];
/// 合わせた描画先の作り方で測った形式。
const CHILD_MEASURED: [u32; 14] = [0, 2, 10, 11, 24, RGBA, 29, 49, 61, COVERAGE, BLOCKS, BGRA, 88, 91];

/// 画素の形式 (D2D1_PIXEL_FORMAT)。作れると決まった組だけを持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Format {
    /// DXGI_FORMAT。
    pub code: u32,
    /// D2D1_ALPHA_MODE。
    pub alpha: u32,
}

/// 作る方法の答え: 作れる値か、HRESULT。
pub type Answer<T> = Result<T, u32>;

/// ウィンドウの描画先の頼み (D2D1_RENDER_TARGET_PROPERTIES と HWND の性質)。
#[derive(Clone, Copy, Debug)]
pub struct Window {
    /// D2D1_RENDER_TARGET_TYPE。
    pub kind: u32,
    /// D2D1_RENDER_TARGET_USAGE。
    pub usage: u32,
    /// D2D1_FEATURE_LEVEL。
    pub level: u32,
    /// D2D1_PRESENT_OPTIONS。
    pub present: u32,
}

/// ウィンドウの描画先の記述の、形式の他の番号が正しいか。
///
/// # 契約
/// - 後: 種類が 0 から 2、使い方と見せ方が知っている印だけ、機能の度合いが 0 か Direct3D 9.1 か 10.0 なら `true` @kani(d2d_window_targets) @test(sake::guests d2dtarget::the_default_host_matches_windows)
#[must_use]
pub const fn known_window(asked: Window) -> bool {
    let Window { kind, usage, level, present } = asked;
    kind <= LAST_TYPE && usage & !USAGES == 0 && matches!(level, 0 | 0x9100 | 0xA000) && present & !PRESENTS == 0
}

/// 頼んだ画素の形式 (D2D1_PIXEL_FORMAT)。
#[derive(Clone, Copy, Debug)]
pub struct Requested {
    /// DXGI_FORMAT の番号。
    pub code: u32,
    /// D2D1_ALPHA_MODE。
    pub alpha: u32,
}

/// ウィンドウの描画先に `code` と `alpha` を頼んだときの形式。
///
/// # 契約
/// - 拒む: 測っていない形式の番号は `UnmeasuredFormat`
/// - 後: 知らない透けの扱いは E_INVALIDARG。形式は 0 (BGRA と見る)・RGBA・BGRA だけ、透けは 0 (見ないとする)・掛けた色・見ないだけで、他は WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT @kani(d2d_window_targets) @test(sake::guests d2dtarget::the_default_host_matches_windows)
pub const fn window_format(asked: Requested) -> Result<Answer<Format>, Refusal> {
    let Requested { code, alpha } = asked;
    let alpha = match alpha {
        0 | IGNORED => IGNORED,
        PREMULTIPLIED => PREMULTIPLIED,
        2 => return Ok(Err(UNSUPPORTED_FORMAT)),
        _ => return Ok(Err(E_INVALIDARG)),
    };
    match code {
        0 | BGRA => Ok(Ok(Format { code: BGRA, alpha })),
        RGBA => Ok(Ok(Format { code, alpha })),
        _ => if listed(&WINDOW_MEASURED, code) { Ok(Err(UNSUPPORTED_FORMAT)) } else { Err(Refusal::UnmeasuredFormat) },
    }
}

/// DC の描画先に `code` と `alpha` を頼んだときの形式 (guest/d2ddc.golden)。
///
/// # 契約
/// - 拒む: 測っていない形式の番号は `UnmeasuredFormat`
/// - 後: BGRA の掛けた色と透けを見ない色だけを受け、他の透けの扱いと形式は WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT @test(sake::guests d2ddc::the_default_host_matches_windows)
pub const fn dc_format(asked: Requested) -> Result<Answer<Format>, Refusal> {
    let Requested { code, alpha } = asked;
    match (code, alpha) {
        (BGRA, PREMULTIPLIED | IGNORED) => Ok(Ok(Format { code, alpha })),
        (BGRA, 0 | 2) | (0 | RGBA, _) => Ok(Err(UNSUPPORTED_FORMAT)),
        _ => Err(Refusal::UnmeasuredFormat),
    }
}

/// `codes` に `code` があるか。
const fn listed(codes: &[u32], code: u32) -> bool {
    let mut rest = codes;
    while let Some((first, more)) = rest.split_first() {
        if *first == code {
            return true;
        }
        rest = more;
    }
    false
}

/// 形式 `parent` の描画先に合わせた描画先に `code` と `alpha` を頼んだときの形式。
///
/// # 契約
/// - 拒む: 測っていない形式の番号は `UnmeasuredFormat`
/// - 後: 形式の 0 は親の形式、透けの 0 は掛けた色。色を持つ形式は掛けた色か透けを見ない色、覆いだけの形式は掛けた色か掛けない色で、他は WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT @kani(d2d_child_formats) @test(sake::guests d2dtarget::the_default_host_matches_windows)
pub const fn child_format(parent: Format, asked: Requested) -> Result<Answer<Format>, Refusal> {
    let Requested { code, alpha } = asked;
    if !listed(&CHILD_MEASURED, code) {
        return Err(Refusal::UnmeasuredFormat);
    }
    let code = if code == 0 { parent.code } else { code };
    let alpha = if alpha == 0 { PREMULTIPLIED } else { alpha };
    match (code, alpha) {
        (2 | 10 | 11 | RGBA | 29 | BGRA | 91, PREMULTIPLIED | IGNORED) | (COVERAGE, PREMULTIPLIED | 2) => Ok(Ok(Format { code, alpha })),
        _ => Ok(Err(UNSUPPORTED_FORMAT)),
    }
}

/// 大きさ `pixels` のビットマップに `code` と `alpha` を頼んだときの形式。
///
/// # 契約
/// - 拒む: 作れる大きさの圧縮した形式と、測っていない形式の番号は `UnmeasuredFormat`
/// - 後: 頼んだとおりの組。圧縮した形式 (BC1) は、色の形式と同じ透けの扱いで、辺が 4 の倍数でなければ E_INVALIDARG。色の形式は掛けた色か透けを見ない色、透けの無い形式は見ない色だけ、覆いだけの形式は掛けた色か掛けない色で、他は WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT @kani(d2d_bitmap_formats) @test(sake::guests d2dbitmap::the_default_host_matches_windows)
pub const fn bitmap_format(size: [u32; 2], asked: Requested) -> Result<Answer<Format>, Refusal> {
    let ([width, height], Requested { code, alpha }) = (size, asked);
    let fits = match code {
        0 => false,
        2 | 10 | 11 | 24 | RGBA | 29 | BGRA | 91 => matches!(alpha, PREMULTIPLIED | IGNORED),
        49 | 61 | 88 => alpha == IGNORED,
        COVERAGE => matches!(alpha, PREMULTIPLIED | 2),
        BLOCKS if !matches!(alpha, PREMULTIPLIED | IGNORED) => false,
        BLOCKS if !width.is_multiple_of(4) || !height.is_multiple_of(4) => return Ok(Err(E_INVALIDARG)),
        _ => return Err(Refusal::UnmeasuredFormat),
    };
    if fits { Ok(Ok(Format { code, alpha })) } else { Ok(Err(UNSUPPORTED_FORMAT)) }
}

impl Format {
    /// 一画素のバイト数。
    ///
    /// # 契約
    /// - 後: 作れる形式の一画素の大きさ @kani(d2d_bitmap_formats)
    #[flux_rs::spec(fn(Self) -> usize{n: 1 <= n && n <= 16})]
    #[must_use]
    pub const fn bytes(self) -> usize {
        match self.code {
            2 => 16,
            10 | 11 => 8,
            49 => 2,
            61 | COVERAGE => 1,
            _ => 4,
        }
    }

    /// 色を 1 バイトずつ持つ形式の、青・緑・赤・透けのある位置。
    ///
    /// # 契約
    /// - 拒む: 他の形式は `None`
    /// - 後: BGRA は 0 1 2 3、RGBA は 2 1 0 3 @kani(d2d_bitmap_formats)
    #[must_use]
    pub const fn order(self) -> Option<[usize; 4]> {
        match self.code {
            BGRA => Some([0, 1, 2, 3]),
            RGBA => Some([2, 1, 0, 3]),
            _ => None,
        }
    }

    /// ビットマップとして読める形式の、青・緑・赤・透けのある位置。透けを見ない BGRX は読めるが描く先にはしない。
    ///
    /// # 契約
    /// - 拒む: [`Format::order`] の形式と、透けを見ない BGRX の他は `None`
    /// - 後: BGRX は 0 1 2 3、他は [`Format::order`] @test(sake_vector::form::tests::only_opaque_bgrx_is_read_but_not_painted) @test(sake::guests d2dbgrx::the_default_host_matches_windows)
    #[must_use]
    pub const fn read_order(self) -> Option<[usize; 4]> {
        match (self.code, self.alpha) {
            (BGRX, IGNORED) => Some([0, 1, 2, 3]),
            _ => self.order(),
        }
    }
}

/// DXGI_FORMAT_B8G8R8X8_UNORM。
pub const BGRX: u32 = 88;

/// 頼んだ一インチの点の数 `asked` (横、縦) の値。
///
/// # 契約
/// - 拒む: 一方だけが 0 か、負か NaN なら `None`
/// - 後: どちらも 0 なら `default`、どちらも正 (無限大でもよい) ならそのまま @kani(d2d_dots) @test(sake::guests d2dtarget::the_default_host_matches_windows)
#[must_use]
pub const fn dots(asked: [Real; 2], default: [Real; 2]) -> Option<[Real; 2]> {
    let [across, down] = asked;
    if across.is_zero() && down.is_zero() {
        Some(default)
    } else if Real::ZERO.below(across) && Real::ZERO.below(down) {
        Some(asked)
    } else {
        None
    }
}

/// 画素の数の数。
#[must_use]
pub fn count(pixels: u32) -> Real {
    Real::from_int(pixels.cast_signed())
}

/// 一インチの点の数が `dots` の、`pixels` 個の画素の長さ (1/96 インチ)。
///
/// # 契約
/// - 後: 画素の数に 96 を掛けてから割った数 @test(sake::guests d2dtarget::the_default_host_matches_windows)
#[must_use]
pub fn dips(pixels: u32, dots: Real) -> Real {
    count(pixels) * DPI / dots
}

/// 合わせた描画先の、一方の向きの頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wish {
    /// 1/96 インチの長さ。
    pub dips: Option<Real>,
    /// 画素の数。
    pub pixels: Option<u32>,
}

/// 合わせた描画先の、一方の向きの大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent {
    /// 画素の数。
    pub pixels: u32,
    /// 1/96 インチあたりの画素の数。
    pub scale: Real,
    /// 一インチの点の数。
    pub dots: Real,
}

/// `value` 以上の最小の画素の数。
///
/// # 契約
/// - 拒む: 負か、NaN か、[`LARGEST`] より大きければ `None`
/// - 後: 切り上げた数 @kani(d2d_child_extents)
fn raised(value: Real) -> Option<u32> {
    (-value).floored().checked_neg().and_then(|whole| u32::try_from(whole).ok()).filter(|whole| *whole <= LARGEST)
}

/// 画素の数が `held`、一インチの点の数が `dots` の親に合わせた描画先の、一方の向きの大きさ。
///
/// # 契約
/// - 拒む: 画素の数が負か NaN か [`LARGEST`] より大きければ D2DERR_EXCEEDS_MAX_BITMAP_SIZE、長さか点の数が負か NaN なら E_INVALIDARG
/// - 後: 何も頼まなければ親と同じ。画素だけなら親の点の数。長さだけなら、親の点の数での画素を切り上げる。長さを頼んで画素が 0 でなければ、点の数は画素を長さで割って 96 を掛けた数 @kani(d2d_child_extents) @test(sake::guests d2dtarget::the_default_host_matches_windows)
pub fn extent(wish: Wish, held: u32, dots: Real) -> Answer<Extent> {
    let pixels = match (wish.pixels, wish.dips) {
        (Some(pixels), _) => Some(pixels).filter(|pixels| *pixels <= LARGEST),
        (None, Some(dips)) => raised(dips * dots / DPI),
        (None, None) => Some(held),
    };
    let pixels = pixels.ok_or(TOO_LARGE)?;
    let own = Extent { pixels, scale: dots / DPI, dots };
    let Some(dips) = wish.dips else { return Ok(own) };
    if !Real::ZERO.at_most(dips) {
        return Err(E_INVALIDARG);
    }
    if pixels == 0 {
        return Ok(own);
    }
    let scale = count(pixels) / dips;
    if Real::ZERO.below(scale) { Ok(Extent { pixels, scale, dots: scale * DPI }) } else { Err(E_INVALIDARG) }
}
