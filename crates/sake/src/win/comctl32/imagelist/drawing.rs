//! 画像の並びの画像を DC に描く関数。
//!
//! 日本語版の Windows 実機 (comctl32 5.82、guest/imageops.golden・guest/imageextra.golden) で測った決まり:
//! - 背景の色が無ければ、マスクとの論理積の後に画像との論理和で描く (描く先の上の 8 ビットも同じ演算で変わる)。
//!   背景の色があれば、帯の透ける画素をその色にしてから写し、元へ戻す (戻した画素の上の 8 ビットは 0)。
//! - マスクのある並びを前の色なし (CLR_NONE) で混ぜて描くと、背景の色を使わず、一つおきの画素を透けさせる。
//!   透けさせたマスクは、終わりの画像の次の枠に、帯の左上から数えて横と縦の和が奇数の画素を白くして作る。16 ビットの帯は、マスクを描く (ILD_MASK) のでなければ、描く先の画素と混ぜる。
//! - マスクの無い並びはいつもそのまま写す。写す範囲は画像の枠で切らない。
//! - 24・32 ビットの帯を混ぜて描く (ILD_BLEND25・ILD_BLEND50) と、枠の中で横と縦の和が偶数の画素と、帯の外の画素の色が前の色になる。
//!   16 ビット以下の帯では全ての画素が前の色と混ざり (ILD_BLEND50 だけなら半分ずつ、ILD_BLEND25 があれば画像が 3、前の色が 1)、
//!   16 ビットの帯では混ぜた画像が終わりの画像の次の枠に残る。画像の枠かその枠から始まる描く大きさの矩形が帯に入らなければ、混ぜずに黒を描く。
//! - 16 色の帯は色表を混ぜて描く。並びは混ぜた色表を覚え、前の色が前と同じなら割合が違っても作り直さない。始めの色表は、前の色なしの黒。
//! - 背景の色が帯の形式でそのままの色にならなければ、帯を変えずに、透ける画素を背景の色にした写しを描く。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::comctl32::{Comctl32, needs};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::gdi32::Hgdi;
use crate::win::gdi32::draw::{Grain, Place, Share, Side, Stamp};
use crate::win::gdi32::surface::{Depth, Rgb};

use super::making::{CLR_NONE, frame, solid_width, tint, touch_corner, under};
use super::{Blend, List, list_of};

/// 画像を描く関数。
pub static APIS: [Api; 2] = [
    api!(Comctl32, "ImageList_Draw", image_list_draw),
    api!(Comctl32, "ImageList_DrawEx", image_list_draw_ex),
];

/// 並びの背景の色・選んだ項目の色を使う印。
const CLR_DEFAULT: u32 = 0xFF00_0000;
/// 選んだ項目の背景の色の番号 (COLOR_HIGHLIGHT)。
const HIGHLIGHT: u8 = 13;
/// 背景の色を使わない (ILD_TRANSPARENT)。
const TRANSPARENT: u32 = 1;
/// 前の色と混ぜる (ILD_BLEND25・ILD_BLEND50)。
const BLEND: u32 = 6;
/// 前の色と半分ずつ混ぜる (ILD_BLEND50。ILD_BLEND25 もあれば四分の一)。
const BLEND50: u32 = 4;
/// マスクを描く (ILD_MASK)。
const MASK: u32 = 0x10;
/// 帯の画素をそのまま写す (ILD_IMAGE)。
const IMAGE: u32 = 0x20;
/// 混ぜる色なしで色表を混ぜる色。
const WHITE: Rgb = Rgb { red: 0xFF, green: 0xFF, blue: 0xFF };
/// 画素の上の 8 ビット。
const TOP: u32 = 0xFF00_0000;

/// 描き方 (マスクを使うものは、そのビットマップ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Way {
    /// 帯の画素をそのまま写す。
    Whole,
    /// マスクの白黒を写す。
    MaskCopy(Hgdi),
    /// マスクの黒い所を黒くする。
    MaskOnly(Hgdi),
    /// 透ける所を残して描く。
    Clear(Hgdi),
    /// 透ける所をこの色にして写す。
    Back(Hgdi, Rgb),
}

/// 印 `style` と背景の色 `back` (CLR_DEFAULT は解いた後) での、マスク `mask` の並びの描き方。
///
/// # 契約
/// - 後: マスクの無い並びと ILD_IMAGE は `Whole`、ILD_MASK は背景の色が無ければ `MaskOnly`、あれば `MaskCopy`、他は背景の色の有無で `Clear` か `Back`。ILD_TRANSPARENT は背景の色を無いものにする @kani(imagelist_ways) @test(sake::guests imageops::the_default_host_matches_windows)
///
/// 篩型で絞らない: 印はどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(u32, u32, Option<Hgdi>) -> Way)]
pub(super) const fn way_of(style: u32, back: u32, mask: Option<Hgdi>) -> Way {
    let clear = back == CLR_NONE || style & TRANSPARENT != 0;
    let Some(mask) = mask else { return Way::Whole };
    if style & (MASK | IMAGE) == IMAGE {
        return Way::Whole;
    }
    match (style & MASK != 0, clear) {
        (true, true) => Way::MaskOnly(mask),
        (true, false) => Way::MaskCopy(mask),
        (false, true) => Way::Clear(mask),
        (false, false) => Way::Back(mask, under(back)),
    }
}

/// 画像を描く頼み。
#[derive(Clone, Copy, Debug)]
struct Job {
    /// 画像の番号。
    index: u32,
    /// 描く先の DC。
    dc: u32,
    /// 描く先の左上。
    at: (i32, i32),
    /// 描く大きさ (0 なら画像の大きさ)。
    size: (u32, u32),
    /// 背景の色。
    back: u32,
    /// 前の色。
    fore: u32,
    /// ILD_* の印。
    style: u32,
}

/// 枠の中の位置 (`x`, `y`) の画素 `image` (帯の外は `None`) に前の色 `fore` を混ぜた値。`veiled` はマスクが白い画素。
///
/// # 契約
/// - 後: 帯の外は前の色 (上の 8 ビットは 0)。マスクが黒く、横と縦の和が偶数なら、上の 8 ビットは画像のままで前の色。他は画像のまま @kani(imagelist_speckled) @test(sake::guests imageextra::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置と画素はどの値でも (ビットを替えるだけ)
#[flux_rs::spec(fn((u32, u32), Option<u32>, bool, Rgb) -> u32)]
pub(super) const fn speckled((x, y): (u32, u32), image: Option<u32>, veiled: bool, fore: Rgb) -> u32 {
    let color = u32::from_le_bytes([fore.blue, fore.green, fore.red, 0]);
    match image {
        None => color,
        Some(image) if !veiled && (x ^ y) & 1 == 0 => image & TOP | color,
        Some(image) => image,
    }
}

/// 描く画像のある所。
#[derive(Clone, Copy, Debug)]
struct Picture {
    /// ビットマップ。
    bitmap: Hgdi,
    /// 左上。
    at: (i32, i32),
    /// どう用意したか。
    made: Made,
}

/// 描く画像の用意の仕方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Made {
    /// 並びの帯の画像そのもの。
    Strip,
    /// 全ての画素を混ぜて、帯の空いた枠に置いた (透ける画素も黒でない。帯の外は黒)。
    Spare,
    /// 全ての画素を混ぜた、描いた後に消すビットマップ (透ける画素も黒でない)。
    Mixed,
    /// 一つおきの画素を前の色にした、描いた後に消すビットマップ。
    Speckled,
}

/// 印 `style` の混ぜる割合。
///
/// # 契約
/// - 後: ILD_BLEND50 があって ILD_BLEND25 が無ければ `Half`、他は `Quarter` @kani(imagelist_ways) @test(sake::guests imagemix::the_default_host_matches_windows)
///
/// 篩型で絞らない: 印はどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(u32) -> Share)]
pub(super) const fn share_of(style: u32) -> Share {
    if style & BLEND == BLEND50 { Share::Half } else { Share::Quarter }
}

/// 大きさ `bench` の作業用のビットマップに大きさ `size` が入らず、作り直すときの新しい大きさ。
///
/// # 契約
/// - 拒む: 幅も高さも `bench` 以下なら `None` (作り直さない)
/// - 後: 他は `size` そのもの (前の大きさは囲まない) @kani(imagelist_bench_grown) @test(sake::guests imagework::the_default_host_matches_windows) @test(sake::guests imagestale::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[flux_rs::spec(fn((i32, i32), (i32, i32)) -> Option<(i32, i32)>)]
pub(super) const fn bench_grown(bench: (i32, i32), size: (i32, i32)) -> Option<(i32, i32)> {
    if size.0 > bench.0 || size.1 > bench.1 { Some(size) } else { None }
}

/// 作業用のビットマップに大きさ `size` を入れ、作り直したかを返す。
///
/// # 契約
/// - 変える: ctx
/// - 後: [`bench_grown`] なら大きさを覚えて真 @test(sake::guests imagework::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (i32, i32)) -> bool)]
fn benched(ctx: &mut Ctx<'_, '_, Comctl32>, size: (i32, i32)) -> bool {
    let grown = bench_grown(ctx.dll().bench, size);
    if let Some(size) = grown {
        ctx.dll_mut().bench = size;
    }
    grown.is_some()
}

/// 16 ビットの帯の画像 `job` を、終わりの画像の次の枠で混ぜる。
///
/// # 契約
/// - 拒む: 読み書きできない帯と描けない DC は `End`
/// - 後: 前の色があればその色と、無ければマスクのある並びは描く先の画素と、無い並びは枠に残っていた画素と、いつも半分ずつ混ぜる。画像の枠か空いた枠から始まる描く大きさの矩形が帯に入らなければ、混ぜない (前の色が無ければ、マスクのある並びは描く先を写し、無い並びは作業用のビットマップを作り直した (`fresh`) ときだけ枠を黒にする) @test(sake::guests imagemix::the_default_host_matches_windows) @test(sake::guests imageramp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 枠を書く途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (帯の外は変えない)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, (&List, bool), &Job, (i32, i32), u32) -> Result<Picture, End>)]
fn spared(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, (list, fresh): (&List, bool), job: &Job, size: (i32, i32), fore: u32) -> Result<Picture, End> {
    let (from, _) = frame(job.index, list.size);
    let (to, _) = frame(list.count, list.size);
    let (width, height) = needs::strip_size(ctx, api, list.image)?;
    let within = |at: i32, length: i32, limit: u32| i64::from(at).saturating_add(i64::from(length)) <= i64::from(limit);
    let fits = [from, to].into_iter().all(|at| within(at.0, size.0, width) && within(at.1, size.1, height));
    if !fits && fore == CLR_NONE && fresh {
        needs::edit_strip(ctx, api, list.image, [to.0, to.1, size.0, size.1], |_, _, _| 0)?;
    }
    if fore == CLR_NONE && let Some(mask) = list.mask {
        needs::tint_strip(ctx, api, list.image, mask, Place { to, size, from }, under(CLR_NONE))?;
        needs::stamp_strip(ctx, api, Side::Bitmap(list.image), Side::Dc(job.dc), Place { to, size, from: job.at }, Stamp::Copy)?;
    }
    if fits {
        let (other, share) = if fore == CLR_NONE { (None, Share::Half) } else { (Some(under(fore)), share_of(job.style)) };
        needs::mix_strip(ctx, api, list.image, Place { to, size, from }, other, share)?;
    }
    Ok(Picture { bitmap: list.image, at: to, made: Made::Spare })
}

/// 並び `list` の混ぜた色表を、前の色 `fore` と割合 `share` で使うもの。
///
/// # 契約
/// - 拒む: 一度も混ぜていない (`blend` が `None`) 並びの前の色が CLR_NONE なら `None`
/// - 後: 前の色が覚えたもの (始めは CLR_NONE の黒) と同じなら覚えたまま、違えば新しい前の色と割合 @kani(imagelist_blend_kept) @test(sake::guests imagemix::the_default_host_matches_windows)
///
/// 篩型で絞らない: 色はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Option<Blend>, u32, Share) -> Option<Blend>)]
pub(super) const fn blend_kept(blend: Option<Blend>, fore: u32, share: Share) -> Option<Blend> {
    let known = match blend {
        Some(blend) => blend.fore,
        None => CLR_NONE,
    };
    if fore == known { blend } else { Some(Blend { fore, share }) }
}

/// 帯の中の位置 `at` から始まる大きさ `size` の矩形の、帯の大きさ `strip` に入る部分の大きさ。
///
/// # 契約
/// - 後: 幅と高さは 0 以上、頼まれた大きさ以下で、帯の右と下を超えない (頼まれた大きさが負なら 0) @kani(imagelist_inside) @test(sake::guests imageramp::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置と大きさはどの値でも (切り詰めるだけ)
#[flux_rs::spec(fn((i32, i32), (i32, i32), (u32, u32)) -> (i32, i32))]
pub(super) fn inside(at: (i32, i32), size: (i32, i32), strip: (u32, u32)) -> (i32, i32) {
    let left = |at: i32, length: i32, limit: u32| length.min(limit.saturating_sub_signed(at).min(i32::MAX.cast_unsigned()).cast_signed()).max(0);
    (left(at.0, size.0, strip.0), left(at.1, size.1, strip.1))
}

/// 色表のある帯の画像 `job` を、色表を混ぜて新しいビットマップに描く。
///
/// # 契約
/// - 拒む: ビットマップを作れないか写せなければ `End`
/// - 後: 帯の中の画素は、覚えた前の色 (CLR_NONE は白) と割合で混ぜた色、一度も混ぜていない色表と帯の外は黒。並びは [`blend_kept`] を覚える @test(sake::guests imagemix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ビットマップを作った後で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (作れなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, (u32, &List), &Job, (i32, i32), u32) -> Result<Picture, End>)]
fn tabled(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, (handle, list): (u32, &List), job: &Job, size: (i32, i32), fore: u32) -> Result<Picture, End> {
    let blend = blend_kept(list.blend, fore, share_of(job.style));
    if let Some(list) = ctx.dll_mut().lists.get_mut(&handle) {
        list.blend = blend;
    }
    let (from, _) = frame(job.index, list.size);
    let side = |value: i32| value.max(0).cast_unsigned();
    let bitmap = needs::make_strip(ctx, api, Grain::Screen, (side(size.0), side(size.1)))?;
    if let Some(Blend { fore, share }) = blend {
        let part = Place { to: (0, 0), size: inside(from, size, needs::strip_size(ctx, api, list.image)?), from };
        let color = if fore == CLR_NONE { WHITE } else { under(fore) };
        needs::stamp_strip(ctx, api, Side::Bitmap(bitmap), Side::Bitmap(list.image), part, Stamp::Copy)?;
        needs::mix_strip(ctx, api, bitmap, Place { from: (0, 0), ..part }, Some(color), share)?;
    }
    Ok(Picture { bitmap, at: (0, 0), made: Made::Mixed })
}

/// 画像 `job` を前の色 `fore` (CLR_NONE なら無し) と混ぜた画像を作る。
///
/// # 契約
/// - 拒む: ビットマップを作れなければ `End`
/// - 後: 16 ビットの帯は [`spared`]、色表のある帯は [`tabled`]、他は大きさ `size` の新しいビットマップに [`speckled`] の画像がある @test(sake::guests imageextra::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ビットマップを作った後で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (作れなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, (u32, &List, bool), &Job, (i32, i32), u32) -> Result<Picture, End>)]
fn blended(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, (handle, list, fresh): (u32, &List, bool), job: &Job, size: (i32, i32), fore: u32) -> Result<Picture, End> {
    match list.grain {
        Grain::Section(Depth::Rgb555) => return spared(ctx, api, (list, fresh), job, size, fore),
        Grain::Section(Depth::Indexed4 | Depth::Indexed8) => return tabled(ctx, api, (handle, list), job, size, fore),
        Grain::Section(Depth::Indexed1 | Depth::Rgb565 | Depth::Rgb24 | Depth::Rgb32) | Grain::Screen | Grain::Mono => {}
    }
    let (from, _) = frame(job.index, list.size);
    // 前の色が無ければ、並びの背景の色 (無ければ黒) を置く。
    let color = under(if fore == CLR_NONE { list.background } else { fore });
    let side = |value: i32| value.max(0).cast_unsigned();
    let bitmap = needs::make_strip(ctx, api, list.grain, (side(size.0), side(size.1)))?;
    let area = [from.0, from.1, size.0, size.1];
    let image = needs::strip_pixels(ctx, api, list.image, area)?;
    let mask = match list.mask {
        Some(mask) => needs::strip_pixels(ctx, api, mask, area)?,
        None => Vec::new(),
    };
    let mut masks = mask.into_iter();
    let mut pixels = image.into_iter();
    needs::edit_strip(ctx, api, bitmap, [0, 0, size.0, size.1], |x, y, _| {
        let covers = masks.next().flatten().is_some_and(|mask| mask & !TOP != 0);
        speckled((x, y), pixels.next().flatten(), covers, color)
    })?;
    Ok(Picture { bitmap, at: (0, 0), made: Made::Speckled })
}

/// 画像 `index` のマスクの写しを、帯の中の横と縦の和が奇数の画素を白くして、終わりの画像の次の枠に作る。
///
/// # 契約
/// - 拒む: 読み書きできない帯は `End`
/// - 後: マスクの帯の中の、枠の左上から大きさ `size` の矩形が、画像のマスクに、帯の左上から数えて横と縦の和が奇数の画素の白を足したもの (画像の枠からの矩形が帯の外に出る部分は変えない)。答えはその枠の左上 @test(sake::guests imageveil::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (帯の外は変えない)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, &List, Hgdi, u32, (i32, i32)) -> Result<(i32, i32), End>)]
fn screened(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, list: &List, mask: Hgdi, index: u32, size: (i32, i32)) -> Result<(i32, i32), End> {
    let (from, _) = frame(index, list.size);
    let (to, _) = frame(list.count, list.size);
    let size = inside(from, size, needs::strip_size(ctx, api, mask)?);
    needs::stamp_strip(ctx, api, Side::Bitmap(mask), Side::Bitmap(mask), Place { to, size, from }, Stamp::Copy)?;
    needs::edit_strip(ctx, api, mask, [to.0, to.1, size.0, size.1], |x, y, old| if (x ^ y) & 1 == 0 { old } else { !TOP })?;
    Ok(to)
}

/// 並び `list` の画像を `job` のとおりに描く。
///
/// # 契約
/// - 拒む: 描けない DC、大きさが 0 以下の並びは `Unsupported`、`blended` の拒むもの
/// - 後: [`way_of`] の描き方で描いた @test(sake::guests imageops::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
///
/// 篩型で絞らない: 番号と印はどの値でも (外の番号は FALSE)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, u32, Job) -> Result<Reply, End>)]
fn draw(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, handle: u32, job: Job) -> Result<Reply, End> {
    let Some(list) = list_of(ctx, api, handle)? else { return Ok(Reply::Return(FALSE)) };
    if job.index >= list.count {
        return Ok(Reply::Return(FALSE));
    }
    if job.dc == 0 {
        ctx.set_last_error(WinError::INVALID_HANDLE)?;
        return Ok(Reply::Return(TRUE));
    }
    solid_width(api, &list)?;
    let (cell, whole) = frame(job.index, list.size);
    let side = |asked: u32, own: i32| if asked == 0 { own } else { asked.cast_signed() };
    let size = (side(job.size.0, whole.0), side(job.size.1, whole.1));
    let back = if job.back == CLR_DEFAULT { list.background } else { job.back };
    let fore = if job.fore == CLR_DEFAULT { needs::system_color(HIGHLIGHT) } else { job.fore };
    let masked = list.mask.is_some();
    let mixes = job.style & BLEND != 0;
    // マスクのある並びの前の色の無い混ぜ方は、背景の色を使わない。描く先と混ぜるのは 16 ビットの帯の画像だけで、他は一つおきに透けさせる。
    let through = masked && fore == CLR_NONE && mixes;
    let blends = mixes && (!through || (list.grain == Grain::Section(Depth::Rgb555) && job.style & MASK == 0));
    let back = if through { CLR_NONE } else { back };
    let way = way_of(job.style, back, list.mask);
    let fresh = mixes && benched(ctx, size);
    let onto = Side::Dc(job.dc);
    let picture = if blends { blended(ctx, api, (handle, &list, fresh), &job, size, fore)? } else { Picture { bitmap: list.image, at: cell, made: Made::Strip } };
    if masked && back != CLR_NONE && job.style & TRANSPARENT == 0 {
        touch_corner(ctx, api, &list)?;
    }
    let source = Side::Bitmap(picture.bitmap);
    let drawn = Place { to: job.at, size, from: picture.at };
    let sieved = through && !blends;
    let hole = match list.mask {
        Some(mask) if sieved => screened(ctx, api, &list, mask, job.index, size)?,
        Some(_) | None => cell,
    };
    let veil = Place { to: job.at, size, from: hole };
    match way {
        Way::Whole => {
            if picture.made == Made::Spare {
                let canvas = canvas_of(ctx, api, picture, None, size)?;
                show(ctx, api, onto, canvas, drawn, Stamp::Copy)?;
            } else {
                needs::stamp_strip(ctx, api, onto, source, drawn, Stamp::Copy)?;
            }
        }
        Way::MaskCopy(mask) => needs::stamp_strip(ctx, api, onto, Side::Bitmap(mask), veil, Stamp::Copy)?,
        Way::MaskOnly(mask) => needs::stamp_strip(ctx, api, onto, Side::Bitmap(mask), veil, Stamp::And)?,
        Way::Clear(mask) => match picture.made {
            Made::Strip | Made::Speckled => {
                let tinted = list.background != CLR_NONE && picture.made == Made::Strip;
                if tinted {
                    tint(ctx, api, &list, job.index, under(CLR_NONE))?;
                }
                needs::stamp_strip(ctx, api, onto, Side::Bitmap(mask), veil, Stamp::And)?;
                if sieved {
                    let canvas = canvas_of(ctx, api, picture, None, size)?;
                    needs::stamp_strip(ctx, api, Side::Bitmap(canvas), Side::Bitmap(mask), Place { to: (0, 0), ..veil }, Stamp::Without)?;
                    show(ctx, api, onto, canvas, drawn, Stamp::Or)?;
                } else {
                    needs::stamp_strip(ctx, api, onto, source, drawn, Stamp::Or)?;
                }
                if tinted {
                    tint(ctx, api, &list, job.index, under(list.background))?;
                }
            }
            Made::Spare | Made::Mixed => {
                let ground = if through { Some(&job) } else { None };
                let canvas = veiled(ctx, api, picture, (mask, ground), veil, under(CLR_NONE))?;
                needs::stamp_strip(ctx, api, onto, Side::Bitmap(mask), veil, Stamp::And)?;
                show(ctx, api, onto, canvas, drawn, Stamp::Or)?;
            }
        },
        Way::Back(mask, color) => {
            if picture.made != Made::Spare && needs::holds_color(ctx, api, list.image, color)? {
                needs::tint_strip(ctx, api, picture.bitmap, mask, Place { to: picture.at, size, from: cell }, color)?;
                needs::stamp_strip(ctx, api, onto, source, drawn, Stamp::Copy)?;
                if picture.made == Made::Strip {
                    tint(ctx, api, &list, job.index, under(list.background))?;
                }
            } else {
                benched(ctx, size);
                let canvas = veiled(ctx, api, picture, (mask, None), veil, color)?;
                show(ctx, api, onto, canvas, drawn, Stamp::Copy)?;
            }
        }
    }
    match picture.made {
        Made::Strip | Made::Spare => {}
        Made::Mixed | Made::Speckled => needs::delete_bitmap(ctx, picture.bitmap)?,
    }
    Ok(Reply::Return(TRUE))
}

/// 写し `canvas` の左上からを、`drawn` の描く先と大きさで `onto` に描き、写しを消す。
///
/// # 契約
/// - 拒む: 描けない DC と写せないビットマップは `End`
/// - 後: `stamp` で描き、`canvas` のビットマップは無い @test(sake::guests imageextra::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
///
/// 篩型で絞らない: 座標はどの値でも (外は写さない)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, Side, Hgdi, Place, Stamp) -> Result<(), End>)]
fn show(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, onto: Side, canvas: Hgdi, drawn: Place, stamp: Stamp) -> Result<(), End> {
    needs::stamp_strip(ctx, api, onto, Side::Bitmap(canvas), Place { from: (0, 0), ..drawn }, stamp)?;
    needs::delete_bitmap(ctx, canvas)
}

/// 画像 `picture` の写しで、マスク `mask` の白い画素を `color` にしたもの (使う側が消す)。
///
/// # 契約
/// - 拒む: ビットマップを作れないか写せなければ `End`
/// - 後: 大きさが `veil` と同じ新しいビットマップ。画像のビットマップの外は、`ground` があればその描く先の画素、無ければ黒 @test(sake::guests imageextra::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ビットマップを作った後で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (作れなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, Picture, (Hgdi, Option<&Job>), Place, Rgb) -> Result<Hgdi, End>)]
fn veiled(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, picture: Picture, (mask, ground): (Hgdi, Option<&Job>), veil: Place, color: Rgb) -> Result<Hgdi, End> {
    let canvas = canvas_of(ctx, api, picture, ground, veil.size)?;
    needs::tint_strip(ctx, api, canvas, mask, Place { to: (0, 0), ..veil }, color)?;
    Ok(canvas)
}

/// 画像 `picture` の、大きさ `size` の写し (使う側が消す)。
///
/// # 契約
/// - 拒む: ビットマップを作れないか写せなければ `End`
/// - 後: 画面と同じ形の新しいビットマップで、画像のビットマップの外は、`ground` があればその描く先の画素、無ければ黒 @test(sake::guests imagemix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ビットマップを作った後で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (作れなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, Picture, Option<&Job>, (i32, i32)) -> Result<Hgdi, End>)]
fn canvas_of(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, picture: Picture, ground: Option<&Job>, size: (i32, i32)) -> Result<Hgdi, End> {
    let positive = |value: i32| value.max(0).cast_unsigned();
    let canvas = needs::make_strip(ctx, api, Grain::Screen, (positive(size.0), positive(size.1)))?;
    if let Some(job) = ground {
        needs::stamp_strip(ctx, api, Side::Bitmap(canvas), Side::Dc(job.dc), Place { to: (0, 0), size, from: job.at }, Stamp::Copy)?;
    }
    needs::stamp_strip(ctx, api, Side::Bitmap(canvas), Side::Bitmap(picture.bitmap), Place { to: (0, 0), size, from: picture.at }, Stamp::Copy)?;
    Ok(canvas)
}

/// `ImageList_Draw(並び, 番号, DC, x, y, 印)`。
///
/// # 契約
/// - 拒む: [`draw`] の拒むもの
/// - 後: 画像の大きさ、並びの背景の色、選んだ項目の色の ImageList_DrawEx と同じ @test(sake::guests imageops::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn image_list_draw(ctx: &mut Ctx<'_, '_, Comctl32>, (list, index, dc, x, y, style): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    draw(ctx, "ImageList_Draw", list, Job { index, dc, at: (x.cast_signed(), y.cast_signed()), size: (0, 0), back: CLR_DEFAULT, fore: CLR_DEFAULT, style })
}

/// `ImageList_DrawEx(並び, 番号, DC, x, y, 幅, 高さ, 背景の色, 前の色, 印)`。
///
/// # 契約
/// - 拒む: [`draw`] の拒むもの
/// - 後: 並びが NULL か番号が数の外なら FALSE。DC が NULL なら TRUE で最後のエラーが ERROR_INVALID_HANDLE。他は描いて TRUE @test(sake::guests imageops::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn image_list_draw_ex(ctx: &mut Ctx<'_, '_, Comctl32>, (list, index, dc, x, y, width, height, back, fore, style): (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    draw(ctx, "ImageList_DrawEx", list, Job { index, dc, at: (x.cast_signed(), y.cast_signed()), size: (width, height), back, fore, style })
}
