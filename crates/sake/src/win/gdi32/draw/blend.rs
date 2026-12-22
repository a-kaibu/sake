//! アルファとキーの転送 (gdi32 の GdiAlphaBlend・GdiTransparentBlt と、同じ答えの msimg32 の AlphaBlend・TransparentBlt)。
//!
//! 全て Windows 実機 (guest/msimg.golden・guest/gdiblend.golden・guest/gditrans.golden) で測った。
//! - 転送先は DC の原点と clip に従う。転送元は DC の原点に従い、clip は見ない。
//! - 転送元の矩形が転送元のビットマップからはみ出れば、何も描かずに ERROR_INVALID_PARAMETER。転送先は clip で切るだけ。
//! - 大きさが違えば、転送先の画素の真ん中に最も近い転送元の画素を選ぶ。
//! - 32 ビットの画素は上の 8 ビットも混ぜる。24 ビットと 16 ビットの画素は 8 ビットへ広げて混ぜ、書くときに切り捨てる。

#[cfg(kani)]
mod proofs;

use super::*;
use crate::win::error::WinError;
use crate::win::gdi32::colorref::ColorRef;

/// 転送先と転送元の大きさの読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sizes {
    /// 負の大きさがある。
    Negative,
    /// 負の大きさは無く、0 がある。
    Empty,
    /// 全て正。
    Full,
}

/// 転送先と転送元の大きさ (`target` と `source` の幅と高さ) の読み方。
///
/// # 契約
/// - 後: どれかが負なら `Negative`、負が無くて 0 があれば `Empty`、全て正なら `Full` @kani(gdi_blend_sizes) @test(sake::guests msimg::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 語はどの値でも (証明 gdi_blend_sizes が確かめる)
#[flux_rs::spec(fn([u32; 2], [u32; 2]) -> Sizes)]
const fn sizes([a, b]: [u32; 2], [c, d]: [u32; 2]) -> Sizes {
    if (a | b | c | d).cast_signed() < 0 {
        Sizes::Negative
    } else if a == 0 || b == 0 || c == 0 || d == 0 {
        Sizes::Empty
    } else {
        Sizes::Full
    }
}

/// `(value * scale + 127) / 255`。
///
/// # 契約
/// - 後: 0 から 255 どうしの積を 255 で割った、半分までを切り捨てる値 (255 以下) @kani(gdi_blend_channels)
/// - 変える: なし
///
/// 篩型で絞らない: バイトはどの値でも (証明 gdi_blend_channels が全ての値を確かめる)
#[flux_rs::spec(fn(u8, u8) -> u32)]
fn scaled(value: u8, scale: u8) -> u32 {
    u32::from(value).wrapping_mul(u32::from(scale)).wrapping_add(127) / 255
}

/// 値の下の 8 ビット。
///
/// # 契約
/// - 後: 256 で割った余り
/// - 変える: なし
///
/// 篩型で絞らない: 値はどれでも (下の 8 ビットを取るだけ)
#[flux_rs::spec(fn(u32) -> u8)]
const fn low(value: u32) -> u8 {
    let [byte, ..] = value.to_le_bytes();
    byte
}

/// 定数のアルファ `constant` で混ぜた一つのチャンネル: `(source * c + target * (255 - c) + 127) / 255`。
///
/// # 契約
/// - 後: 二つの値の間の値で、0 なら転送先、255 なら転送元 @kani(gdi_blend_channels) @test(sake::guests gdiblend::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: バイトはどの値でも (証明 gdi_blend_channels が全ての値を確かめる)
#[flux_rs::spec(fn(u8, u8, u8) -> u8)]
fn faded(source: u8, target: u8, constant: u8) -> u8 {
    let mixed = u32::from(source).wrapping_mul(u32::from(constant)).wrapping_add(u32::from(target).wrapping_mul(u32::from(!constant)));
    low(mixed.wrapping_add(127) / 255)
}

/// 画素ごとのアルファ (AC_SRC_ALPHA) で混ぜた画素 (青・緑・赤・上の 8 ビット)。
///
/// # 契約
/// - 後: 転送元を定数で縮めてから、チャンネルごとに転送元 + 縮めた転送先 (和の下の 8 ビット)。縮めたアルファが 0 なら転送先のまま @kani(gdi_blend_pixel) @test(sake::guests gdiblend::the_default_host_matches_windows)
/// - 変える: なし
#[flux_rs::spec(fn([u8; 4], [u8; 4], u8) -> [u8; 4])]
fn covered(source: [u8; 4], target: [u8; 4], constant: u8) -> [u8; 4] {
    let [.., alpha] = source;
    let alpha = low(scaled(alpha, constant));
    if alpha == 0 {
        return target;
    }
    let mut out = target;
    for (slot, value) in out.iter_mut().zip(source) {
        *slot = low(scaled(value, constant).wrapping_add(scaled(*slot, !alpha)));
    }
    out
}

/// 面の画素が、測った形式 (32・24 ビット、16 ビットの 5-5-5、画面と互換のビットマップ、ウィンドウ) か。
///
/// # 契約
/// - 拒む: 白黒・色表・5-6-5 の面 (Windows で測っていない) なら `End`
/// - 後: 上の 8 ビットのある 32 ビットの面なら真
/// - 失敗: 何も変えない
fn has_top(api: &'static str, pixels: &Pixels) -> Result<bool, End> {
    if matches!(pixels, Pixels::Device { format: Format::Mono, .. }) {
        return Err(unsupported(api, Gdi32Case::BlendSurface));
    }
    match pixels.layout().depth() {
        Depth::Rgb32 => Ok(true),
        Depth::Rgb24 | Depth::Rgb555 => Ok(false),
        Depth::Rgb565 | Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 => Err(unsupported(api, Gdi32Case::BlendSurface)),
    }
}

/// 転送先の DC `dc` と転送元の DC `source_dc` の、測った形式の面。
///
/// # 契約
/// - 拒む: `draw_target` か [`has_top`] の拒むもの
/// - 後: 転送先と転送元の面と、転送元に上の 8 ビットがあるか
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (`draw_target` が確かめる)
#[flux_rs::spec(fn(&Ctx<Gdi>, &str, u32, u32) -> Result<(Target, Target, bool), End>)]
fn surfaces(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, source_dc: u32) -> Result<(Target, Target, bool), End> {
    let target = draw_target(ctx, api, dc)?;
    let source = draw_target(ctx, api, source_dc)?;
    has_top(api, &target.pixels)?;
    let has_alpha = has_top(api, &source.pixels)?;
    Ok((target, source, has_alpha))
}

/// 形式 `depth` の生の値の、青・緑・赤・上の 8 ビット (上の 8 ビットの無い形式は 0xFF)。
///
/// # 契約
/// - 拒む: 色表の形式なら `End` (内部の不変条件の違反)
/// - 後: 8 ビットへ広げた色と、32 ビットなら上の 8 ビット、他は 0xFF
///
/// 篩型で絞らない: 値はどれでも (写すだけ)
#[flux_rs::spec(fn(u32, Depth) -> Result<[u8; 4], End>)]
fn channels(raw: u32, depth: Depth) -> Result<[u8; 4], End> {
    if depth == Depth::Rgb32 {
        return Ok(raw.to_le_bytes());
    }
    let color = from_raw(raw, depth, &[]).ok_or(state("直接の色の画素"))?;
    Ok([color.blue, color.green, color.red, 0xFF])
}

/// 青・緑・赤・上の 8 ビットの、形式 `depth` の生の値。
///
/// # 契約
/// - 拒む: 色表の形式なら `End` (内部の不変条件の違反)
/// - 後: 32 ビットなら 4 バイトのまま、他は色を切り捨てた値
///
/// 篩型で絞らない: 値はどれでも (写すだけ)
#[flux_rs::spec(fn([u8; 4], Depth) -> Result<u32, End>)]
fn packed([blue, green, red, top]: [u8; 4], depth: Depth) -> Result<u32, End> {
    if depth == Depth::Rgb32 {
        return Ok(u32::from_le_bytes([blue, green, red, top]));
    }
    to_raw(Rgb { red, green, blue }, depth, &[]).ok_or(state("直接の色の画素"))
}

/// 転送の注文: 描く先と、装置の座標の矩形と、転送元の矩形の画素。
struct Job {
    target: Target,
    /// 転送先の矩形。
    area: Area,
    /// 転送元の矩形の、行の順の画素。
    pixels: Vec<[u8; 4]>,
    /// 転送元の矩形の幅と高さ。
    size: [u32; 2],
}

/// 転送先の矩形の `at` 番目 (幅か高さ `wide`) に写る、転送元 (幅か高さ `from`) の番号。
///
/// # 契約
/// - 後: 画素の真ん中に最も近い番号 `(2 * at + 1) * from / (2 * wide)`。`at < wide` で `wide` と `from` が 0 でなければ `from` より小さい @kani(gdi_blend_nearest) @test(sake::guests gditrans::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 語はどの値でも (0 の幅は 0 番)
#[flux_rs::spec(fn(u32, u32, u32) -> u64)]
fn nearest_index(at: u32, wide: u32, from: u32) -> u64 {
    let middle = u64::from(at).wrapping_mul(2).wrapping_add(1).wrapping_mul(u64::from(from));
    middle.checked_div(u64::from(wide).wrapping_mul(2)).unwrap_or(0)
}

/// 転送元の矩形を全て読んで、注文を作る。
///
/// # 契約
/// - 前: 大きさは全て正。`args` は [x, y, 幅, 高さ, 転送元の x, y, 幅, 高さ]
/// - 拒む: 帯を読めなければ `End`
/// - 後: 転送元の矩形 (転送元の DC の原点に従う) がビットマップからはみ出れば `None` @test(sake::guests msimg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 転送元を読むために借りる
///
/// 篩型で絞らない: 語はどの値でも (はみ出れば None)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (Target, &Target), [u32; 8]) -> Result<Option<Job>, End>)]
fn job(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, (target, source): (Target, &Target), [x, y, width, height, sx, sy, swidth, sheight]: [u32; 8]) -> Result<Option<Job>, End> {
    let area = area(api, &target.dc, x, y, width, height)?;
    let (left, top) = source.dc.device(sx.cast_signed(), sy.cast_signed());
    let from = Area::at(left, top, i64::from(swidth), i64::from(sheight));
    if from.intersect(source.pixels.layout().bounds()) != from {
        return Ok(None);
    }
    let depth = source.pixels.layout().depth();
    let raws = source_pixels(ctx, api, &source.pixels, from, (&source.pixels, Mix::Same, Placing::Copied))?;
    let mut pixels = Vec::with_capacity(raws.len());
    for raw in raws {
        pixels.push(channels(raw, depth)?);
    }
    Ok(Some(Job { target, area, pixels, size: [swidth, sheight] }))
}

/// 転送元と転送先の画素の合わせ方。
#[derive(Clone, Copy)]
enum Formula {
    /// 転送元の画素のアルファと、一定のアルファで重ねる。
    Covered(u8),
    /// 一定のアルファだけで混ぜる。
    Faded(u8),
    /// この青・緑・赤でない画素だけを、上の 8 ビットを 0 にして写す。
    Except([u8; 3]),
}

impl Formula {
    /// 転送元の画素 `source` を転送先の画素 `target` に合わせた画素 (青・緑・赤・上の 8 ビット)。
    ///
    /// # 契約
    /// - 拒む: なし (`None` は元の値のままの答え)
    /// - 後: 転送先に書く画素。元の値のままなら `None` @test(sake::guests msimg::the_default_host_matches_windows) @test(sake::guests gditrans::the_default_host_matches_windows)
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 画素の値はどれでも (合わせるだけ)
    #[flux_rs::spec(fn(Self, [u8; 4], [u8; 4]) -> Option<[u8; 4]>)]
    fn mixed(self, source: [u8; 4], target: [u8; 4]) -> Option<[u8; 4]> {
        match self {
            Self::Covered(constant) => Some(covered(source, target, constant)),
            Self::Faded(constant) => {
                let mut out = target;
                for (slot, value) in out.iter_mut().zip(source) {
                    *slot = faded(value, *slot, constant);
                }
                Some(out)
            }
            Self::Except(key) => {
                let [blue, green, red, _] = source;
                if [blue, green, red] == key { None } else { Some([blue, green, red, 0]) }
            }
        }
    }
}

/// 注文の転送先の clip の中の画素ごとに、転送元と転送先の画素を `formula` で合わせて書く。
///
/// # 契約
/// - 拒む: 帯を読み書きできなければ `End`
/// - 後: 転送先の画素 (青・緑・赤・上の 8 ビット) を [`Formula::mixed`] の値にする。`None` なら元の値のまま @test(sake::guests msimg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の矩形を書いた後で止まる
///
/// 篩型で絞らない: 画素の値はどれでも (合わせた値をそのまま書く)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Job, Formula) -> Result<(), End>)]
fn combine(ctx: &mut Ctx<'_, '_, Gdi>, job: &Job, formula: Formula) -> Result<(), End> {
    let depth = job.target.pixels.layout().depth();
    let [swidth, sheight] = job.size;
    let bounds = job.area;
    let count = |value: i64| u32::try_from(value).map_err(|_| state("転送先の画素の位置"));
    let (width, height) = (count(bounds.right.wrapping_sub(bounds.left))?, count(bounds.bottom.wrapping_sub(bounds.top))?);
    let clipped = job.target.clip.intersect(bounds);
    for part in clipped.areas() {
        paint(ctx, &job.target.pixels, *part, |px, py, old| {
            let column = nearest_index(count(i64::from(px).wrapping_sub(bounds.left))?, width, swidth);
            let row = nearest_index(count(i64::from(py).wrapping_sub(bounds.top))?, height, sheight);
            let index = usize::try_from(row.wrapping_mul(u64::from(swidth)).wrapping_add(column)).map_err(|_| state("転送元の画素の位置"))?;
            let source = *job.pixels.get(index).ok_or(state("転送元の画素の位置"))?;
            match formula.mixed(source, channels(old, depth)?) {
                Some(mixed) => packed(mixed, depth),
                None => Ok(old),
            }
        })?;
    }
    Ok(())
}

/// 転送元の矩形を読み、[`combine`] で転送先へ書く。
///
/// # 契約
/// - 拒む: [`job`] と [`combine`] の拒むもの
/// - 後: 転送元の矩形が面をはみ出れば何も描かずに ERROR_INVALID_PARAMETER で FALSE。他は `formula` の値を書いて TRUE @test(sake::guests msimg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 転送元を読むために借りるか、前の矩形を書いた後で止まる
///
/// 篩型で絞らない: 位置と大きさはどの値でも ([`job`] が確かめる)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (Target, &Target), [u32; 8], Formula) -> Result<Reply, End>)]
fn transfer(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, surfaces: (Target, &Target), place: [u32; 8], formula: Formula) -> Result<Reply, End> {
    let Some(job) = job(ctx, api, surfaces, place)? else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    combine(ctx, &job, formula)?;
    Ok(Reply::Return(TRUE))
}

/// AlphaBlend と GdiAlphaBlend: 転送元の画素をアルファで転送先に混ぜる。`blend` は BLENDFUNCTION の 4 バイト。
///
/// # 契約
/// - 拒む: NULL でない DC でないハンドル、[`has_top`] の拒む面、ウィンドウの画素ごとのアルファ (Windows で測っていない)、帯を読み書きできなければ `End`
/// - 後: NULL の転送先は ERROR_INVALID_HANDLE、NULL の転送元は最後のエラーを変えずに FALSE。AC_SRC_OVER でない演算、AC_SRC_ALPHA と 0 でない形式、負の大きさ、はみ出た転送元の矩形、32 ビットでない転送元の画素ごとのアルファは、何も描かずに ERROR_INVALID_PARAMETER で FALSE。0 の大きさは何も描かずに TRUE。他は混ぜて TRUE @test(sake::guests msimg::the_default_host_matches_windows) @test(sake::guests gdiblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 転送元を読むために借りるか、前の矩形を書いた後で止まる
/// - 順序: 転送元の矩形を全て読んでから転送先を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win) fn alpha_blend(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, (dc, x, y, width, height, source_dc, sx, sy, swidth, sheight, blend): (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    if dc == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    if source_dc == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let [operation, _, constant, format] = blend.to_le_bytes();
    let sizes = sizes([width, height], [swidth, sheight]);
    if operation != 0 || format > 1 || sizes == Sizes::Negative {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    if sizes == Sizes::Empty {
        return Ok(Reply::Return(TRUE));
    }
    let (target, source, has_alpha) = surfaces(ctx, api, dc, source_dc)?;
    let per_pixel = format == 1;
    if per_pixel && !has_alpha {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    if per_pixel && matches!(source.pixels, Pixels::Window { .. }) {
        return Err(unsupported(api, Gdi32Case::WindowAlpha));
    }
    let place = [x, y, width, height, sx, sy, swidth, sheight];
    let formula = if per_pixel { Formula::Covered(constant) } else { Formula::Faded(constant) };
    transfer(ctx, api, (target, &source), place, formula)
}

/// TransparentBlt と GdiTransparentBlt: キーの色 `key` でない画素だけを写す。
///
/// # 契約
/// - 拒む: NULL でない DC でないハンドル、[`has_top`] の拒む面、帯を読み書きできなければ `End`
/// - 後: NULL の転送先は ERROR_INVALID_HANDLE。NULL の転送元と、0 か負の大きさは最後のエラーを変えずに FALSE。はみ出た転送元の矩形は ERROR_INVALID_PARAMETER で FALSE。他は、赤・緑・青が、キーを転送元の DC のパレットの [`colorref::drawn`] で読んだ色と違う画素だけを、上の 8 ビットを 0 にして写して TRUE @test(sake::guests msimg::the_default_host_matches_windows) @test(sake::guests gditrans::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 転送元を読むために借りるか、前の矩形を書いた後で止まる
/// - 順序: 転送元の矩形を全て読んでから転送先を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win) fn transparent_blt(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, (dc, x, y, width, height, source_dc, sx, sy, swidth, sheight, key): (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    if dc == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    if source_dc == 0 || sizes([width, height], [swidth, sheight]) != Sizes::Full {
        return Ok(Reply::Return(FALSE));
    }
    let (target, source, _) = surfaces(ctx, api, dc, source_dc)?;
    let entries = ctx.dll().palette(source.dc.palette).unwrap_or(&[]);
    let Rgb { red, green, blue } = ColorRef(key).color(entries, &[]).map_err(|case| unsupported(api, case))?;
    transfer(ctx, api, (target, &source), [x, y, width, height, sx, sy, swidth, sheight], Formula::Except([blue, green, red]))
}

/// # 契約
/// - 拒む: [`alpha_blend`] の拒むもの
/// - 後: [`alpha_blend`] の答え @test(sake::guests gdiblend::the_default_host_matches_windows) @test(sake::guests msimg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `alpha_blend` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn gdi_alpha_blend(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    alpha_blend(ctx, "GdiAlphaBlend", args)
}

/// # 契約
/// - 拒む: [`transparent_blt`] の拒むもの
/// - 後: [`transparent_blt`] の答え @test(sake::guests gditrans::the_default_host_matches_windows) @test(sake::guests msimg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `transparent_blt` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn gdi_transparent_blt(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    transparent_blt(ctx, "GdiTransparentBlt", args)
}
