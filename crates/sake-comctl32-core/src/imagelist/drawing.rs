//! 画像の並びの画像を DC に描く関数。
//!
//! 日本語版の Windows 実機 (comctl32 5.82、guest/imageops.golden・guest/imageextra.golden) で測った決まり:
//! - 背景の色が無ければ、マスクとの論理積の後に画像との論理和で描く (描く先の上の 8 ビットも同じ演算で変わる)。
//!   背景の色があれば、帯の透ける画素をその色にしてから写し、元へ戻す (戻した画素の上の 8 ビットは 0)。
//! - マスクのある並びを前の色なし (CLR_NONE) で混ぜて描くと、背景の色を使わず、一つおきの画素を透けさせる。
//!   透けさせたマスクは、終わりの画像の次の枠に、帯の左上から数えて横と縦の和が奇数の画素を白くして作る。16 ビットの帯は、
//!   マスクを描く (ILD_MASK) のでなければ、描く先の画素と混ぜる。
//! - マスクの無い並びはいつもそのまま写す。写す範囲は画像の枠で切らない。
//! - 24・32 ビットの帯を混ぜて描く (ILD_BLEND25・ILD_BLEND50) と、枠の中で横と縦の和が偶数の画素と、帯の外の画素の色が前の色になる。
//!   16 ビット以下の帯では全ての画素が前の色と混ざり (ILD_BLEND50 だけなら半分ずつ、ILD_BLEND25 があれば画像が 3、前の色が 1)、
//!   16 ビットの帯では混ぜた画像が終わりの画像の次の枠に残る。画像の枠かその枠から始まる描く大きさの矩形が帯に入らなければ、
//!   混ぜずに黒を描く。
//! - 16 色の帯は色表を混ぜて描く。並びは混ぜた色表を覚え、前の色が前と同じなら割合が違っても作り直さない。始めの色表は、前の色なしの黒。
//! - 背景の色が帯の形式でそのままの色にならなければ、帯を変えずに、透ける画素を背景の色にした写しを描く。

use sake_core::end::Broken;
use sake_gdi32_core::dc::Hgdi;
use sake_gdi32_core::strip::Share;
use sake_save::Save;
use sake_winapi::args::{Color, Coord, Extent, Flags, Hdc, ImageList, Index};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::imagelist::ink::{Request, Survey, Told};
use crate::imagelist::making::solid_width;
use crate::imagelist::{List, Lists};
use crate::layout::{Bench, frame};
use crate::pixels::{CLR_NONE, under};

mod indirect;
mod picture;
mod plan;
#[cfg(test)]
mod tests;

pub use indirect::DrawIndirect;
pub use picture::blend_kept;

/// 並びの背景の色・選んだ項目の色を使う印。
const CLR_DEFAULT: u32 = 0xFF00_0000;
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
/// Win32 の TRUE。
const TRUE: u32 = 1;
/// Win32 の FALSE。
const FALSE: u32 = 0;

/// 描き方 (マスクを使うものは、そのビットマップ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// 帯の画素をそのまま写す。
    Whole,
    /// マスクの白黒を写す。
    MaskCopy(Hgdi),
    /// マスクの黒い所を黒くする。
    MaskOnly(Hgdi),
    /// 透ける所を残して描く。
    Clear(Hgdi),
    /// 透ける所をこの色にして写す。
    Back(Hgdi, sake_gdi32_core::surface::Rgb),
}

/// 描き方を決める印と背景の色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paint {
    /// ILD_* の印。
    pub style: u32,
    /// 背景の色。
    pub back: u32,
}

/// 印 `style` と背景の色 `back` (CLR_DEFAULT は解いた後) での、マスク `mask` の並びの描き方。
///
/// # 契約
/// - 後: マスクの無い並びと ILD_IMAGE は `Whole`、ILD_MASK は背景の色が無ければ `MaskOnly`、あれば `MaskCopy`、他は背景の色の有無で `Clear` か `Back`。ILD_TRANSPARENT は背景の色を無いものにする @kani(imagelist_ways) @test(sake::guests imageops::the_default_host_matches_windows)
#[must_use]
pub const fn way_of(Paint { style, back }: Paint, mask: Option<Hgdi>) -> Way {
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

/// 印 `style` の混ぜる割合。
///
/// # 契約
/// - 後: ILD_BLEND50 があって ILD_BLEND25 が無ければ `Half`、他は `Quarter` @kani(imagelist_ways) @test(sake::guests imagemix::the_default_host_matches_windows)
#[must_use]
pub const fn share_of(style: u32) -> Share {
    if style & BLEND == BLEND50 { Share::Half } else { Share::Quarter }
}

/// 画像の形 (透けず白くもない画素)。`colors` は帯から行の順に読んだ色、`masks` はマスクの画素 (マスクが無ければ `None`)。
#[must_use]
pub fn silhouette(colors: &[Option<u32>], masks: Option<&[Option<u32>]>) -> Vec<bool> {
    let solid = |at: usize| masks.is_none_or(|masks| masks.get(at).copied().flatten().is_some_and(|mask| mask.trailing_zeros() >= 24));
    colors.iter().enumerate().map(|(at, color)| solid(at) && color.is_some_and(|color| color.trailing_ones() < 24)).collect()
}

/// 画像を描く頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 画像の番号。
    pub index: u32,
    /// 描く先の DC。
    pub dc: u32,
    /// 描く先の左上。
    pub at: sake_geom::Point<i32>,
    /// 描く大きさ (0 なら画像の左上からの残り)。
    pub size: sake_geom::Size<u32>,
    /// 描き始める、画像の中の左上。
    pub from: sake_geom::Point<i32>,
    /// 背景の色。
    pub back: u32,
    /// 前の色。
    pub fore: u32,
    /// ILD_* の印。
    pub style: u32,
    /// ILD_ROP の転送の方法 (ROP3)。
    pub rop: u32,
}

/// 描く先の DC とその中の左上。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    /// 描く先の DC。
    pub dc: u32,
    /// 描く先の左上。
    pub at: sake_geom::Point<i32>,
}

impl Job {
    /// 描き始める、帯の中の左上。
    fn corner(&self, list: &List) -> sake_geom::Point<i32> {
        let (at, _) = frame(self.index, list.size);
        shifted(at, self.from)
    }

    /// 背景の色を使わずに、画像を DC の `at` に描く頼み。
    #[must_use]
    pub const fn clear(index: u32, Spot { dc, at }: Spot) -> Self {
        Self { index, dc, at, size: sake_geom::Size { width: 0, height: 0 }, from: sake_geom::Point { x: 0, y: 0 }, back: CLR_NONE, fore: CLR_DEFAULT, style: TRANSPARENT, rop: 0 }
    }
}

/// 途中の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 帯の大きさと色を尋ねた。
    Surveyed(u32, Job),
    /// 描いた。
    Drawn,
}

/// 起こらないはずの状態。
const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// `at` から `by` だけ動かした点 (端で止まる)。
const fn shifted(at: sake_geom::Point<i32>, by: sake_geom::Point<i32>) -> sake_geom::Point<i32> {
    sake_geom::Point { x: at.x.saturating_add(by.x), y: at.y.saturating_add(by.y) }
}

/// 並び `list` の描く大きさ。
fn extent(list: &List, job: &Job) -> sake_geom::Size<i32> {
    let (_, whole) = frame(job.index, list.size);
    let side = |asked: u32, own: i32, cut: i32| if asked == 0 { own.saturating_sub(cut) } else { asked.cast_signed() };
    sake_geom::Size { width: side(job.size.width, whole.width, job.from.x), height: side(job.size.height, whole.height, job.from.y) }
}

/// 背景の色。
const fn back_of(list: &List, job: &Job) -> u32 {
    if job.back == CLR_DEFAULT { list.background } else { job.back }
}

/// 描き始め: 描けない頼みはここで答え、他は帯の大きさと色を尋ねる。`api` は呼ばれた関数の名前。
///
/// # Errors
///
/// [`Lists::list`] の拒むもの、大きさが 0 以下の並び。
pub fn begin(state: &Lists<'_>, api: &'static str, handle: ImageList, job: Job) -> Result<Step<Request, Next>, Halt> {
    let Some(list) = state.list(handle)? else { return Ok(Step::Done(Answer::new(FALSE))) };
    if job.index >= list.count {
        return Ok(Step::Done(Answer::new(FALSE)));
    }
    if job.dc == 0 {
        return Ok(Step::Done(Answer::fail(WinError::INVALID_HANDLE, TRUE)));
    }
    solid_width(list)?;
    let ask = Request::Survey { api, image: list.image, mask: list.mask, color: under(back_of(list, &job)) };
    Ok(Step::Ask(ask, Next::Surveyed(handle.0, job)))
}

/// 尋ねた答えから、描く手順を組む。
///
/// # Errors
///
/// 続きと答えが合わなければ、起こらないはずの状態。
pub fn advance(state: Lists<'_>, api: &'static str, rest: Next, told: Told) -> Result<Step<Request, Next>, Halt> {
    match (rest, told) {
        (Next::Surveyed(handle, job), Told::Surveyed(survey)) => render(state, api, handle, (job, survey)),
        (Next::Drawn, Told::Ran(_)) => Ok(Step::Done(Answer::new(TRUE))),
        _ => Err(broken("画像の並びの描画の続きと答え")),
    }
}

/// 作業用のビットマップに大きさ `size` を入れ、作り直したかを返す。
const fn benched(bench: &mut [i32; 2], size: sake_geom::Size<i32>) -> bool {
    let [wide, high] = *bench;
    let grown = Bench(sake_geom::Size { width: wide, height: high }).grown(size);
    if let Some(sake_geom::Size { width, height }) = grown {
        *bench = [width, height];
    }
    grown.is_some()
}

/// 描く手順を組み、覚えを直す。
fn render(state: Lists<'_>, api: &'static str, handle: u32, (job, survey): (Job, Survey)) -> Result<Step<Request, Next>, Halt> {
    let list = state.lists.get(&handle).ok_or(broken("描く並び"))?.clone();
    let size = extent(&list, &job);
    let fresh = job.style & BLEND != 0 && benched(state.bench, size);
    let plan = plan::Plan { list: &list, job: &job, size, survey, fresh };
    let drawn = plan.draw()?;
    if drawn.rebench {
        benched(state.bench, size);
    }
    if let (Some(blend), Some(kept)) = (drawn.blend, state.lists.get_mut(&handle)) {
        kept.blend = Some(blend);
    }
    Ok(Step::Ask(drawn.script.run(api), Next::Drawn))
}

/// `ImageList_Draw(並び, 番号, DC, x, y, 印)`。
///
/// 画像の大きさ、並びの背景の色、選んだ項目の色の ImageList_DrawEx と同じ。
pub struct Draw;

impl Operation for Draw {
    type Args = (ImageList, Index, Hdc, Coord, Coord, Flags);
    type State<'a> = Lists<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(state: Lists<'_>, (list, index, dc, x, y, style): Self::Args) -> Result<Step<Request, Next>, Halt> {
        let job = Job { index: index.0, dc: dc.0, at: sake_geom::Point { x: x.0, y: y.0 }, size: sake_geom::Size { width: 0, height: 0 }, from: sake_geom::Point { x: 0, y: 0 }, back: CLR_DEFAULT, fore: CLR_DEFAULT, style: style.0, rop: 0 };
        begin(&state, "ImageList_Draw", list, job)
    }

    fn resume(state: Lists<'_>, rest: Next, told: Told) -> Result<Step<Request, Next>, Halt> {
        advance(state, "ImageList_Draw", rest, told)
    }
}

/// `ImageList_DrawEx(並び, 番号, DC, x, y, 幅, 高さ, 背景の色, 前の色, 印)`。
///
/// 並びが NULL か番号が数の外なら FALSE。DC が NULL なら TRUE で最後のエラーが ERROR_INVALID_HANDLE。他は描いて TRUE。
pub struct DrawEx;

impl Operation for DrawEx {
    type Args = (ImageList, Index, Hdc, Coord, Coord, Extent, Extent, Color, Color, Flags);
    type State<'a> = Lists<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(state: Lists<'_>, (list, index, dc, x, y, width, height, back, fore, style): Self::Args) -> Result<Step<Request, Next>, Halt> {
        let size = sake_geom::Size { width: width.0.cast_unsigned(), height: height.0.cast_unsigned() };
        let job = Job { index: index.0, dc: dc.0, at: sake_geom::Point { x: x.0, y: y.0 }, size, from: sake_geom::Point { x: 0, y: 0 }, back: back.0, fore: fore.0, style: style.0, rop: 0 };
        begin(&state, "ImageList_DrawEx", list, job)
    }

    fn resume(state: Lists<'_>, rest: Next, told: Told) -> Result<Step<Request, Next>, Halt> {
        advance(state, "ImageList_DrawEx", rest, told)
    }
}
