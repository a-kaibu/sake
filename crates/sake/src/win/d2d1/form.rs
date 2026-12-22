//! 描画先とビットマップの、画素の形式・大きさ・一インチの点の数の規則。オブジェクトに触れない純粋な関数だけを置く。

use super::factory::{DPI, E_INVALIDARG};
use crate::win::cases::D2d1Case;
use crate::win::real::Real;

#[cfg(kani)]
mod proofs;

/// WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT。
const UNSUPPORTED_FORMAT: u32 = 0x8898_2F80;
/// D2DERR_EXCEEDS_MAX_BITMAP_SIZE。
pub(super) const TOO_LARGE: u32 = 0x8899_001D;
/// 描画先とビットマップの一辺の画素の数の限り (ID2D1RenderTarget::GetMaximumBitmapSize)。
pub(super) const LARGEST: u32 = 0x0080_0000;
/// DXGI_FORMAT_R8G8B8A8_UNORM。
pub(super) const RGBA: u32 = 28;
/// DXGI_FORMAT_A8_UNORM。
const COVERAGE: u32 = 65;
/// DXGI_FORMAT_B8G8R8A8_UNORM。
pub(super) const BGRA: u32 = 87;
/// 透けを掛けた色 (D2D1_ALPHA_MODE_PREMULTIPLIED)。
pub(super) const PREMULTIPLIED: u32 = 1;
/// 透けを見ない色 (D2D1_ALPHA_MODE_IGNORE)。
pub(super) const IGNORED: u32 = 3;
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Format {
    /// DXGI_FORMAT。
    pub(super) code: u32,
    /// D2D1_ALPHA_MODE。
    pub(super) alpha: u32,
}

/// 作る方法の答え: 作れる値か、HRESULT。
pub(super) type Answer<T> = Result<T, u32>;

/// ウィンドウの描画先の記述の、形式の他の番号が正しいか。
///
/// # 契約
/// - 後: 種類が 0 から 2、使い方と見せ方が知っている印だけ、機能の度合いが 0 か Direct3D 9.1 か 10.0 なら `true` @kani(d2d_window_targets) @test(sake::guests d2dtarget::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32, u32, u32) -> bool)]
pub(super) const fn known_window(kind: u32, usage: u32, level: u32, present: u32) -> bool {
    kind <= LAST_TYPE && usage & !USAGES == 0 && matches!(level, 0 | 0x9100 | 0xA000) && present & !PRESENTS == 0
}

/// ウィンドウの描画先に `code` と `alpha` を頼んだときの形式。
///
/// # 契約
/// - 拒む: 測っていない形式の番号は `UnmeasuredFormat`
/// - 後: 知らない透けの扱いは E_INVALIDARG。形式は 0 (BGRA と見る)・RGBA・BGRA だけ、透けは 0 (見ないとする)・掛けた色・見ないだけで、他は WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT @kani(d2d_window_targets) @test(sake::guests d2dtarget::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> Result<Result<Format, u32>, D2d1Case>)]
pub(super) const fn window_format(code: u32, alpha: u32) -> Result<Answer<Format>, D2d1Case> {
    let alpha = match alpha {
        0 | IGNORED => IGNORED,
        PREMULTIPLIED => PREMULTIPLIED,
        2 => return Ok(Err(UNSUPPORTED_FORMAT)),
        _ => return Ok(Err(E_INVALIDARG)),
    };
    match code {
        0 | BGRA => Ok(Ok(Format { code: BGRA, alpha })),
        RGBA => Ok(Ok(Format { code, alpha })),
        _ => if listed(&WINDOW_MEASURED, code) { Ok(Err(UNSUPPORTED_FORMAT)) } else { Err(D2d1Case::UnmeasuredFormat) },
    }
}

/// `codes` に `code` があるか。
///
/// # 契約
/// - 後: 並びにあれば `true`
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&[u32], u32) -> bool)]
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
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Format, u32, u32) -> Result<Result<Format, u32>, D2d1Case>)]
pub(super) const fn child_format(parent: Format, code: u32, alpha: u32) -> Result<Answer<Format>, D2d1Case> {
    if !listed(&CHILD_MEASURED, code) {
        return Err(D2d1Case::UnmeasuredFormat);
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
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn([u32; 2], u32, u32) -> Result<Result<Format, u32>, D2d1Case>)]
pub(super) const fn bitmap_format([width, height]: [u32; 2], code: u32, alpha: u32) -> Result<Answer<Format>, D2d1Case> {
    let fits = match code {
        0 => false,
        2 | 10 | 11 | 24 | RGBA | 29 | BGRA | 91 => matches!(alpha, PREMULTIPLIED | IGNORED),
        49 | 61 | 88 => alpha == IGNORED,
        COVERAGE => matches!(alpha, PREMULTIPLIED | 2),
        BLOCKS if !matches!(alpha, PREMULTIPLIED | IGNORED) => false,
        BLOCKS if !width.is_multiple_of(4) || !height.is_multiple_of(4) => return Ok(Err(E_INVALIDARG)),
        _ => return Err(D2d1Case::UnmeasuredFormat),
    };
    if fits { Ok(Ok(Format { code, alpha })) } else { Ok(Err(UNSUPPORTED_FORMAT)) }
}

impl Format {
    /// 一画素のバイト数。
    ///
    /// # 契約
    /// - 後: 作れる形式の一画素の大きさ @kani(d2d_bitmap_formats)
    #[flux_rs::spec(fn(Self) -> usize{n: 1 <= n && n <= 16})]
    pub(super) const fn bytes(self) -> usize {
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
    #[flux_rs::spec(fn(Self) -> Option<[usize; 4]>)]
    pub(super) const fn order(self) -> Option<[usize; 4]> {
        match self.code {
            BGRA => Some([0, 1, 2, 3]),
            RGBA => Some([2, 1, 0, 3]),
            _ => None,
        }
    }
}

/// 頼んだ一インチの点の数 `asked` (横、縦) の値。
///
/// # 契約
/// - 拒む: 一方だけが 0 か、負か NaN なら `None`
/// - 後: どちらも 0 なら `default`、どちらも正 (無限大でもよい) ならそのまま @kani(d2d_dots) @test(sake::guests d2dtarget::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[flux_rs::spec(fn([Real; 2], [Real; 2]) -> Option<[Real; 2]>)]
pub(super) const fn dots(asked: [Real; 2], default: [Real; 2]) -> Option<[Real; 2]> {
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
///
/// # 契約
/// - 後: 同じ数を単精度に丸めた数
///
/// 篩型で絞らない: 数はどの値でも (変えるだけ)
#[flux_rs::spec(fn(u32) -> Real)]
pub(super) fn count(pixels: u32) -> Real {
    Real::from_int(pixels.cast_signed())
}

/// 一インチの点の数が `dots` の、`pixels` 個の画素の長さ (1/96 インチ)。
///
/// # 契約
/// - 後: 画素の数に 96 を掛けてから割った数 @test(sake::guests d2dtarget::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn(u32, Real) -> Real)]
pub(super) fn dips(pixels: u32, dots: Real) -> Real {
    count(pixels) * DPI / dots
}

/// 合わせた描画先の、一方の向きの頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Wish {
    /// 1/96 インチの長さ。
    pub(super) dips: Option<Real>,
    /// 画素の数。
    pub(super) pixels: Option<u32>,
}

/// 合わせた描画先の、一方の向きの大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Extent {
    /// 画素の数。
    pub(super) pixels: u32,
    /// 1/96 インチあたりの画素の数。
    pub(super) scale: Real,
    /// 一インチの点の数。
    pub(super) dots: Real,
}

/// `value` 以上の最小の画素の数。
///
/// # 契約
/// - 拒む: 負か、NaN か、[`LARGEST`] より大きければ `None`
/// - 後: 切り上げた数 @kani(d2d_child_extents)
///
/// 篩型で絞らない: 数はどの値でも (範囲の外は `None`)
#[flux_rs::spec(fn(Real) -> Option<u32>)]
fn raised(value: Real) -> Option<u32> {
    (-value).floored().checked_neg().and_then(|whole| u32::try_from(whole).ok()).filter(|whole| *whole <= LARGEST)
}

/// 画素の数が `held`、一インチの点の数が `dots` の親に合わせた描画先の、一方の向きの大きさ。
///
/// # 契約
/// - 拒む: 画素の数が負か NaN か [`LARGEST`] より大きければ D2DERR_EXCEEDS_MAX_BITMAP_SIZE、長さか点の数が負か NaN なら E_INVALIDARG
/// - 後: 何も頼まなければ親と同じ。画素だけなら親の点の数。長さだけなら、親の点の数での画素を切り上げる。長さを頼んで画素が 0 でなければ、点の数は画素を長さで割って 96 を掛けた数 @kani(d2d_child_extents) @test(sake::guests d2dtarget::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (範囲の外は HRESULT)
#[flux_rs::spec(fn(Wish, u32, Real) -> Result<Extent, u32>)]
pub(super) fn extent(wish: Wish, held: u32, dots: Real) -> Answer<Extent> {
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
