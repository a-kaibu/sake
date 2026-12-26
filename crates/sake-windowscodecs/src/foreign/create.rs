//! ゲストの作った源からのビットマップ (今すぐ写す CreateBitmapFromSource と CreateBitmapFromSourceRect)。
//!
//! 全て Windows 実機 (guest/wicguestbmp.golden) で測った。
//! - 聞く順は GetPixelFormat、QueryInterface({7543696A-BC8D-46B0-5F81-8D95728972BE})、GetSize、(矩形なら) もう一度 GetSize、
//!   GetPixelFormat、GetResolution、(索引の形式なら) CopyPalette、CopyPixels。
//! - 画素の形式は二度目の GetPixelFormat の答え、大きさと矩形の切り方は一度目の GetSize の答え。
//! - 写しは、ビットマップのブロックへの一回の CopyPixels。源の参照は増やさない。

use sake_windowscodecs_core::grid::Grid;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::series::{self, Method};
use sake::win::state;
use sake_image::{Format, Palette, Rect, Size};
use sake_save::Save;

use sake_windowscodecs_core::turned;
use super::lazy::{self, Fill, Lazy};
use super::{COPY_PALETTE, COPY_PIXELS, GET_PIXEL_FORMAT, GET_RESOLUTION, IID_CONVERTING, RELEASE};
use super::{asked, failed, format_in, queried, rect_bytes, size_in, sized};
use crate::Windowscodecs;
use crate::bitmap::{self, Bitmap, Held, Pixels};
use crate::cases::WindowscodecsCase;
use crate::objects::{Halt, Object, drop_reference, hand_out, made, object_mut, palette_at, retain, write};
use sake_windowscodecs_core::buffer::aligned;
use sake_windowscodecs_core::lock::Locks;
use sake_windowscodecs_core::rect::{Wish, cut};
use sake_windowscodecs_core::refusal::Refusal;

/// 呼んでいる方法の名前。
const API: &str = "IWICImagingFactory::CreateBitmapFromSource";

/// 作り方。
#[derive(Clone, Copy, Debug, Save)]
pub enum Part {
    /// CreateBitmapFromSource の 2 以上の作り方 (3 以上は聞いた後で断る)。
    #[save(1)]
    Whole(#[save(1)] u32),
    /// CreateBitmapFromSourceRect の矩形の引数。
    #[save(2)]
    Cut {
        /// 左。
        #[save(1)]
        x: u32,
        /// 上。
        #[save(2)]
        y: u32,
        /// 幅。
        #[save(3)]
        width: u32,
        /// 高さ。
        #[save(4)]
        height: u32,
    },
    /// 写していないビットマップの、全体の写し。
    #[save(3)]
    Fill(#[save(1)] Fill),
}

/// 呼び出しの引数。
#[derive(Clone, Copy, Debug, Save)]
pub struct Start {
    /// 源。
    #[save(1)]
    source: u32,
    /// 出力先。
    #[save(2)]
    out: u32,
    /// 作り方。
    #[save(3)]
    part: Part,
}

impl Start {
    /// 写していないビットマップ `fill.this` のための、源 `source` の全体の写しの引数。
    ///
    /// # 契約
    /// - 後: 出力先の無い全体の写し @test(sake::guests wiclazy::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[must_use]
    pub(super) const fn filling(source: u32, fill: Fill) -> Start {
        Start { source, out: 0, part: Part::Fill(fill) }
    }
}

/// 一度目の大きさを聞いた後で決まったもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Chosen {
    /// 引数。
    #[save(1)]
    start: Start,
    /// 写す矩形。終わりが 0x7fffffff を超える矩形は `None` で、二度目の形式を聞いた後で断る。
    #[save(2)]
    rect: Option<Rect>,
}

/// 写しの前に聞き終えたもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Copying {
    /// 源。
    #[save(1)]
    source: u32,
    /// 出力先。
    #[save(6)]
    out: u32,
    /// 写す矩形。
    #[save(2)]
    rect: Rect,
    /// 画素の形式。
    #[save(3)]
    format: Format,
    /// 解像度。
    #[save(4)]
    resolution: [u32; 4],
    /// 源に渡したパレットの物 (索引の形式でなければ 0)。
    #[save(5)]
    palette: u32,
    /// 写していないビットマップのための写しなら、その後で行うこと。
    #[save(7, absent = None)]
    fill: Option<Fill>,
    /// 源を毎回読むビットマップを作る (画素は写さない)。
    #[save(8, absent = false)]
    view: bool,
}

/// 源を呼んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Step {
    /// 一度目の形式を聞いた。
    #[save(1)]
    Format(#[save(1)] Start),
    /// 変換の元のインターフェイスを尋ねた。
    #[save(2)]
    Query(#[save(1)] Start),
    /// 一度目の大きさを聞いた。
    #[save(3)]
    Size(#[save(1)] Start),
    /// 矩形の二度目の大きさを聞いた。
    #[save(4)]
    Resized(#[save(1)] Chosen),
    /// 二度目の形式を聞いた。
    #[save(5)]
    Again(#[save(1)] Chosen),
    /// 解像度を聞いた。
    #[save(6)]
    Resolution(
        #[save(1)] Chosen,
        /// 画素の形式。
        #[save(2)]
        Format,
    ),
    /// パレットを聞いた。
    #[save(7)]
    Palette(#[save(1)] Copying),
    /// 画素を写した。
    #[save(8)]
    Pixels(
        #[save(1)] Copying,
        /// ビットマップのブロック。
        #[save(2)]
        Held,
    ),
    /// 写した後で源を離した。
    #[save(9)]
    Released(#[save(1)] Fill),
}

/// 源に聞き始める。
///
/// # 契約
/// - 前: 工場と出力先と源は確かめた後 @caller
/// - 拒む: 源の表を読めなければ access violation
/// - 後: GetPixelFormat の呼び出し @test(sake::guests wicguestbmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(crate) fn start(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, out: Va, part: Part) -> Result<Reply, Halt> {
    formatted(ctx, source, Step::Format(Start { source, out: out.get(), part }))
}

/// GetPixelFormat を聞く。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: GetPixelFormat の呼び出し @test(sake::guests wicguestbmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも
fn formatted(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, step: Step) -> Result<Reply, Halt> {
    asked(ctx, source, GET_PIXEL_FORMAT, vec![Arg::Block(vec![0; 16])], super::Step::Create(step))
}

/// 大きさ `under` の源から写す矩形。
///
/// # 契約
/// - 拒む: 源の外か空の矩形は `InvalidArgument`
/// - 後: 全体の作り方は源の全体、矩形の作り方は [`sake_windowscodecs_core::rect::cut`]。終わりが大きすぎる矩形は `None` @test(sake::guests wicguestbmp::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
fn chosen(part: Part, under: Size) -> Result<Option<Rect>, Refusal> {
    let Part::Cut { x, y, width, height } = part else { return Ok(Some(under.full())) };
    match (cut(Wish { start: x, count: width }, under.width), cut(Wish { start: y, count: height }, under.height)) {
        (Err(Refusal::InvalidArgument), _) | (_, Err(Refusal::InvalidArgument)) => Err(Refusal::InvalidArgument),
        (Ok((x, width)), Ok((y, height))) => Ok(Some(Rect { x, y, size: Size { width, height } })),
        _ => Ok(None),
    }
}

/// 源を呼んで戻った続き。
///
/// # 契約
/// - 前: `contents` は渡した場所の今の中身 @caller
/// - 拒む: 源の答えの失敗はそのまま返す。源がほかのインターフェイスに答えれば `ForeignInterface`、知らない形式なら `UnmeasuredFormat` で止まる
/// - 後: 次の呼び出しか、作る方法の答え @test(sake::guests wicguestbmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: ゲストの答えはどの値でも
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    match step {
        Step::Format(start) => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            // 写していないビットマップは、0 の作り方では形式を聞いた後でそのまま返す。
            if matches!(start.part, Part::Whole(0)) && lazy::source_of(ctx, start.source).is_some() {
                retain(ctx, API, start.source)?;
                write(ctx, Va::new(start.out), &start.source.to_le_bytes())?;
                return Ok(Reply::Return(S_OK));
            }
            if matches!(start.part, Part::Whole(1)) {
                hand_out(ctx, Object::GuestBitmap(Lazy { source: start.source }), Va::new(start.out))?;
                return Ok(series::methods(ctx, vec![Method::add_ref(start.source)], S_OK)?);
            }
            queried(ctx, start.source, IID_CONVERTING, super::Step::Create(Step::Query(start)))
        }
        Step::Query(start) => {
            if !failed(result) {
                // 成功の答えで何も渡さない源は E_INVALIDARG。
                return match contents.get(1).map(|got| got.iter().all(|&byte| byte == 0)) {
                    Some(true) => Err(Refusal::InvalidArgument.into()),
                    Some(false) => Err(unsupported(API, WindowscodecsCase::ForeignInterface).into()),
                    None => Err(state("QueryInterface に渡した場所").into()),
                };
            }
            if matches!(start.part, Part::Whole(option) if option > 2) {
                return Err(Refusal::InvalidArgument.into());
            }
            sized(ctx, start.source, super::Step::Create(Step::Size(start)))
        }
        Step::Size(start) => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            let chosen = Chosen { start, rect: chosen(start.part, size_in(contents)?)? };
            match start.part {
                Part::Whole(_) | Part::Fill(_) => formatted(ctx, start.source, Step::Again(chosen)),
                Part::Cut { .. } => sized(ctx, start.source, super::Step::Create(Step::Resized(chosen))),
            }
        }
        Step::Resized(chosen) => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            formatted(ctx, chosen.start.source, Step::Again(chosen))
        }
        Step::Again(chosen) => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            let format = format_in(API, contents)?;
            let rect = chosen.rect.ok_or(Refusal::ValueOverflow)?;
            let stride = aligned(format.row_bytes(rect.size.width))?;
            turned::bounded(format, rect.size, stride)?;
            let args = vec![Arg::Block(vec![0; 8]), Arg::Block(vec![0; 8])];
            asked(ctx, chosen.start.source, GET_RESOLUTION, args, super::Step::Create(Step::Resolution(chosen, format)))
        }
        Step::Resolution(chosen, format) => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            let Chosen { start, rect } = chosen;
            let rect = rect.ok_or(state("ビットマップの矩形"))?;
            if rect.size.width == 0 || rect.size.height == 0 {
                return Err(Refusal::InvalidArgument.into());
            }
            let fill = match start.part {
                Part::Fill(fill) => Some(fill),
                Part::Whole(_) | Part::Cut { .. } => None,
            };
            let copying = Copying { source: start.source, out: start.out, rect, format, resolution: resolution_in(contents)?, palette: 0, fill, view: matches!(start.part, Part::Whole(0)) };
            if !matches!(format, Format::Index(_)) {
                return copy(ctx, copying);
            }
            let palette = made(ctx, Object::Palette(Palette::default()))?;
            let step = Step::Palette(Copying { palette, ..copying });
            asked(ctx, start.source, COPY_PALETTE, vec![Arg::Value(palette)], super::Step::Create(step))
        }
        Step::Palette(copying) => {
            if failed(result) {
                dropped(ctx, copying.palette)?;
                return Ok(Reply::Return(result));
            }
            copy(ctx, copying)
        }
        Step::Pixels(copying, held) => finished(ctx, copying, held, result),
        Step::Released(fill) => lazy::used(ctx, fill),
    }
}

/// GetResolution の答え。
///
/// # 契約
/// - 拒む: 渡した場所が無ければ `End`
/// - 後: 横と縦の double の語 @test(sake::guests wicguestbmp::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイト列はどれでも (拒む)
fn resolution_in(contents: &[Vec<u8>]) -> Result<[u32; 4], Halt> {
    let [across, down] = contents else { return Err(state("GetResolution に渡した場所").into()) };
    let words = |bytes: &[u8]| -> Result<[u32; 2], End> {
        let (words, _) = bytes.as_chunks::<4>();
        let [low, high] = words else { return Err(state("GetResolution に渡した場所")) };
        Ok([u32::from_le_bytes(*low), u32::from_le_bytes(*high)])
    };
    let [x0, x1] = words(across)?;
    let [y0, y1] = words(down)?;
    Ok([x0, x1, y0, y1])
}

/// 源に渡したパレットの物を離す。
///
/// # 契約
/// - 拒む: WIC の物でなければ `End`
/// - 後: 0 は何もしない @test(sake::guests wicguestbmp::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
pub(super) fn dropped(ctx: &mut Ctx<'_, '_, Windowscodecs>, palette: u32) -> Result<(), Halt> {
    if palette != 0 {
        drop_reference(ctx, API, palette)?;
    }
    Ok(())
}

/// ビットマップのブロックを取って、源の CopyPixels を呼ぶ。
///
/// # 契約
/// - 拒む: ブロックを取れなければ `OutOfMemory`、源の表を読めなければ access violation
/// - 後: CopyPixels の呼び出し @test(sake::guests wicguestbmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取る途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
fn copy(ctx: &mut Ctx<'_, '_, Windowscodecs>, copying: Copying) -> Result<Reply, Halt> {
    let Copying { source, rect, format, .. } = copying;
    if copying.view {
        return viewed(ctx, copying);
    }
    let held = match bitmap::placed(ctx, format, rect.size) {
        Ok(held) => held,
        Err(halt) => {
            dropped(ctx, copying.palette)?;
            return Err(halt);
        }
    };
    let bytes = Grid { at: held.at, stride: held.stride }.wrapped_area(rect.size.height);
    let args = vec![Arg::Block(rect_bytes([rect.x, rect.y, rect.size.width, rect.size.height])), Arg::Value(held.stride), Arg::Value(bytes), Arg::Value(held.at)];
    asked(ctx, source, COPY_PIXELS, args, super::Step::Create(Step::Pixels(copying, held)))
}

/// 源を毎回読むビットマップを作り、源の参照を一つ持つ。
///
/// # 契約
/// - 拒む: 出力先に書けなければ access violation
/// - 後: 出力先に新しいビットマップと S_OK @test(sake::guests wicview::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: 引数はどの値でも
fn viewed(ctx: &mut Ctx<'_, '_, Windowscodecs>, copying: Copying) -> Result<Reply, Halt> {
    let Copying { source, rect, format, resolution, palette, out, .. } = copying;
    let colors = if palette == 0 { None } else { Some(palette_at(ctx, API, palette)?) };
    dropped(ctx, palette)?;
    let bitmap = Bitmap { size: rect.size, format, resolution, palette: colors, locks: Locks::Free, pixels: Pixels::Guest(source) };
    hand_out(ctx, Object::Bitmap(bitmap), Va::new(out))?;
    Ok(series::methods(ctx, vec![Method::add_ref(source)], S_OK)?)
}

/// 画素を写した後でビットマップを作る。
///
/// # 契約
/// - 拒む: 源の失敗はそのまま返してブロックを返す。出力先に書けなければ access violation
/// - 後: 出力先に新しいビットマップと S_OK @test(sake::guests wicguestbmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの答えはどの値でも
fn finished(ctx: &mut Ctx<'_, '_, Windowscodecs>, copying: Copying, held: Held, result: u32) -> Result<Reply, Halt> {
    let Copying { source, rect, format, resolution, palette, out, fill, view: _ } = copying;
    if failed(result) {
        dropped(ctx, palette)?;
        ctx.heap_return(held.at, "ビットマップの置き場")?;
        return Ok(Reply::Return(result));
    }
    let colors = if palette == 0 { None } else { Some(palette_at(ctx, API, palette)?) };
    dropped(ctx, palette)?;
    let bitmap = Bitmap { size: rect.size, format, resolution, palette: colors, locks: Locks::Free, pixels: Pixels::Held(held) };
    if let Some(fill) = fill {
        // 写しの間に源がこのビットマップを使って写し終えていれば、後の写しは捨てる。
        if lazy::source_of(ctx, fill.this).is_none() {
            bitmap::discard(ctx, &bitmap)?;
            return lazy::used(ctx, fill);
        }
        *object_mut(ctx, API, fill.this)? = Object::Bitmap(bitmap);
        return asked(ctx, source, RELEASE, Vec::new(), super::Step::Create(Step::Released(fill)));
    }
    hand_out(ctx, Object::Bitmap(bitmap), Va::new(out))?;
    Ok(Reply::Return(S_OK))
}
