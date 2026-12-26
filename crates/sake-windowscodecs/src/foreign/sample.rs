//! ゲストの作った源の色からパレットを選ぶ (IWICPalette::InitializeFromBitmap)。
//!
//! 全て Windows 実機 (guest/wicguestpal.golden) で測った。F は GetPixelFormat、T は QueryInterface(IWICBitmapSourceTransform)、
//! U は QueryInterface([`IID_CONVERTING`])、S は GetSize、R は GetResolution、P は CopyPalette。一度目の F が道を決める。
//! - 24bppBGR: F U F [P] S S F R [P] の後、一度目の S の大きさの全体を一回の CopyPixels で写す (形式は三度目の F)。
//! - 他: F T F S を聞き、二度目の F が
//!   - 24bppBGR なら F [P] F R [P] の後、全体を一回で写す (そのまま通る変換器)。
//!   - CMYK なら F S T R の後、一行ずつ写す (三度目の F は CMYK か 32bppBGRA)。
//!   - 他なら U F S [P] R の後、一行ずつ写す (三度目の F は CMYK でない)。
//! - 一行ずつの写しの行の幅は、二度目の S の幅で数える。
//! - F・S・R・P・CopyPixels の失敗はそのまま返す。成功の答え (S_FALSE) は成功と扱う。QueryInterface の失敗は無視する。

use sake_windowscodecs_core::grid::Grid;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::state;
use sake_image::{Format, Palette, Size};
use sake_save::Save;

use super::convert;
use super::create::dropped;
use sake_windowscodecs_core::turned;
use super::{COPY_PALETTE, COPY_PIXELS, GET_PIXEL_FORMAT, GET_RESOLUTION, IID_CONVERTING, IID_TRANSFORM};
use super::{asked, failed, format_in, queried, rect_bytes, size_in, sized};
use crate::Windowscodecs;
use crate::cases::WindowscodecsCase;
use crate::loads::{self, inked};
use crate::objects::{Halt, Object, made, palette_at, read_many, set_palette_at};
use crate::palette::picked;
use sake_windowscodecs_core::buffer::aligned;
use sake_windowscodecs_core::refusal::Refusal;

/// 呼んでいる方法の名前。
const API: &str = "IWICPalette::InitializeFromBitmap";

/// 呼び出しの引数。
#[derive(Clone, Copy, Debug, Save)]
pub struct Start {
    /// 中身を入れるパレット。
    #[save(1)]
    pub(crate) this: u32,
    /// 源。
    #[save(2)]
    pub(crate) source: u32,
    /// 色の数。
    #[save(3)]
    pub(crate) count: u32,
    /// 透明な黒を含めるか。
    #[save(4)]
    pub(crate) transparent: bool,
    /// 形式の変換器の初期化のための読みなら、読み終えた後で続けるもの。
    #[save(5, absent = None)]
    pub(crate) converting: Option<convert::Resume>,
}

/// 写しの道。
#[derive(Clone, Copy, Debug, Save)]
pub enum Path {
    /// 一度目の形式が 24bppBGR。
    #[save(1)]
    Direct,
    /// 二度目の形式が 24bppBGR。
    #[save(2)]
    Through,
    /// 二度目の形式が CMYK。
    #[save(3)]
    Inked,
    /// 他。
    #[save(4)]
    Converted,
}

/// 源に聞いている間に持つもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Asking {
    /// 引数。
    #[save(1)]
    start: Start,
    /// 写しの道。
    #[save(2)]
    path: Path,
    /// 一度目の大きさ (写す大きさ)。聞く前は 0。
    #[save(3)]
    size: Size,
    /// 二度目の大きさの幅 (一行ずつの写しの行の幅を数える)。
    #[save(4)]
    wide: u32,
    /// 二度目の大きさの高さ。
    #[save(5)]
    high: u32,
    /// 画素の形式 (最後に聞いた答え)。
    #[save(6)]
    format: Format,
    /// 源に渡したパレットの物 (渡していなければ 0)。
    #[save(7)]
    palette: u32,
    /// 二度目の形式が索引か (作るビットマップがパレットを持つか)。
    #[save(8)]
    indexed: bool,
}

/// 写しの途中で持つもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Reading {
    /// 聞き終えたもの。
    #[save(1)]
    asking: Asking,
    /// 画素を写すブロック。
    #[save(2)]
    block: u32,
    /// ブロックの中の一行の間隔。
    #[save(3)]
    step: u32,
    /// 次に写す行 (全体を一回で写す道では 0)。
    #[save(4)]
    row: u32,
}

/// 源を呼んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Step {
    /// 一度目の形式を聞いた。
    #[save(1)]
    First(#[save(1)] Start),
    /// 道を決める前にインターフェイスを尋ねた。
    #[save(2)]
    Asked(
        #[save(1)] Start,
        /// 一度目の形式が 24bppBGR か。
        #[save(2)]
        bool,
    ),
    /// 二度目の形式を聞いた。
    #[save(3)]
    Second(
        #[save(1)] Start,
        /// 一度目の形式が 24bppBGR か。
        #[save(2)]
        bool,
    ),
    /// 二度目の形式の索引のパレットを聞いた。
    #[save(4)]
    Early(#[save(1)] Asking),
    /// 一度目の大きさを聞いた。
    #[save(5)]
    Size(#[save(1)] Asking),
    /// [`IID_CONVERTING`] を尋ねた。
    #[save(6)]
    Converting(#[save(1)] Asking),
    /// 二度目の大きさを聞いた (24bppBGR の道では三度目の形式の前)。
    #[save(7)]
    Resized(#[save(1)] Asking),
    /// 三度目の形式を聞いた。
    #[save(8)]
    Third(#[save(1)] Asking),
    /// 三度目の形式の索引のパレットを、大きさか解像度の後で聞いた。
    #[save(9)]
    Palette(#[save(1)] Asking),
    /// そのまま通る道の、三度目の形式のパレットを聞いた。
    #[save(10)]
    Passed(#[save(1)] Asking),
    /// そのまま通る道の四度目の形式を聞いた。
    #[save(11)]
    Fourth(#[save(1)] Asking),
    /// CMYK の道で、もう一度インターフェイスを尋ねた。
    #[save(12)]
    Again(#[save(1)] Asking),
    /// 解像度を聞いた。
    #[save(13)]
    Resolution(#[save(1)] Asking),
    /// 全体か一行を写した。
    #[save(14)]
    Copied(#[save(1)] Reading),
}

/// 源に聞き始める。
///
/// # 契約
/// - 前: 引数とパレットは確かめた後 @caller
/// - 拒む: 源の表を読めなければ access violation
/// - 後: GetPixelFormat の呼び出し @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(crate) fn start(ctx: &mut Ctx<'_, '_, Windowscodecs>, start: Start) -> Result<Reply, Halt> {
    formatted(ctx, start.source, Step::First(start))
}

/// 大きさ `size` の CMYK の源を、形式・大きさ・インターフェイスを聞き終えた所から読む。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: GetResolution の呼び出し @test(sake::guests wicguestcut::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 大きさはどの値でも
pub(super) fn inked_from(ctx: &mut Ctx<'_, '_, Windowscodecs>, start: Start, size: Size) -> Result<Reply, Halt> {
    let asking = Asking { start, path: Path::Inked, size, wide: size.width, high: size.height, format: Format::Cmyk32, palette: 0, indexed: false };
    resolved(ctx, asking)
}

/// 続き `step` を付けて呼ぶ。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: GetPixelFormat の呼び出し @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも
fn formatted(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, step: Step) -> Result<Reply, Halt> {
    asked(ctx, source, GET_PIXEL_FORMAT, vec![Arg::Block(vec![0; 16])], super::Step::Sample(step))
}

/// GetSize を聞く。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: GetSize の呼び出し @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも
fn measured(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, step: Step) -> Result<Reply, Halt> {
    sized(ctx, source, super::Step::Sample(step))
}

/// インターフェイス `iid` を尋ねる。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: QueryInterface の呼び出し @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも
fn inquired(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, iid: [u8; 16], step: Step) -> Result<Reply, Halt> {
    queried(ctx, source, iid, super::Step::Sample(step))
}

/// 源に新しいパレットの物を渡して CopyPalette を呼ぶ。渡したことのある物はもう一度渡す。
///
/// # 契約
/// - 拒む: 物を作れないか、源の表を読めなければ止まる
/// - 後: CopyPalette の呼び出し @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作る途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも
fn colored(ctx: &mut Ctx<'_, '_, Windowscodecs>, asking: Asking, step: fn(Asking) -> Step) -> Result<Reply, Halt> {
    let palette = if asking.palette == 0 { made(ctx, Object::Palette(Palette::default()))? } else { asking.palette };
    let asking = Asking { palette, ..asking };
    asked(ctx, asking.start.source, COPY_PALETTE, vec![Arg::Value(palette)], super::Step::Sample(step(asking)))
}

/// 解像度を聞く。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: GetResolution の呼び出し @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも
fn resolved(ctx: &mut Ctx<'_, '_, Windowscodecs>, asking: Asking) -> Result<Reply, Halt> {
    let args = vec![Arg::Block(vec![0; 8]), Arg::Block(vec![0; 8])];
    asked(ctx, asking.start.source, GET_RESOLUTION, args, super::Step::Sample(Step::Resolution(asking)))
}

/// QueryInterface の成功の答えを断る。何も渡さない源には E_INVALIDARG。
///
/// # 契約
/// - 拒む: 源がほかのインターフェイスに答えれば `ForeignInterface` で止まる
/// - 後: 失敗の答えなら続ける @test(sake::guests wicguestpal::the_default_host_matches_windows)
///
/// 篩型で絞らない: 答えはどの値でも
fn declined(result: u32, contents: &[Vec<u8>]) -> Result<(), Halt> {
    if failed(result) {
        return Ok(());
    }
    match contents.get(1).map(|got| got.iter().all(|&byte| byte == 0)) {
        Some(true) => Err(Refusal::InvalidArgument.into()),
        Some(false) => Err(unsupported(API, WindowscodecsCase::ForeignInterface).into()),
        None => Err(state("QueryInterface に渡した場所").into()),
    }
}

/// 源を呼んで戻った続き。
///
/// # 契約
/// - 前: `contents` は渡した場所の今の中身 @caller
/// - 拒む: 源の答えの失敗はそのまま返す。源がほかのインターフェイスに答えれば `ForeignInterface`、知らない形式なら `UnmeasuredFormat` で止まる
/// - 後: 次の呼び出しか、始めの方法の答え @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる。源に渡したパレットと写しのブロックは返す
///
/// 篩型で絞らない: ゲストの答えはどの値でも
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    let Some(resume) = step.start().converting else { return advanced(ctx, step, result, contents) };
    match advanced(ctx, step, result, contents) {
        Ok(Reply::Return(code)) | Err(Halt::Answer(Reply::Return(code))) => convert::colors_read(ctx, resume, code),
        other => other,
    }
}

impl Step {
    /// 呼び出しの引数。
    ///
    /// # 契約
    /// - 後: どの続きも持つ引数 @test(sake::guests wicguestcut::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 物はどれでも (写すだけ)
    const fn start(&self) -> Start {
        match self {
            Step::First(start) | Step::Asked(start, _) | Step::Second(start, _) => *start,
            Step::Early(asking) | Step::Size(asking) | Step::Converting(asking) | Step::Resized(asking) | Step::Third(asking) | Step::Palette(asking) | Step::Passed(asking) | Step::Fourth(asking) | Step::Again(asking) | Step::Resolution(asking) => asking.start,
            Step::Copied(reading) => reading.asking.start,
        }
    }
}

/// [`returned`] の、読みの一歩。
///
/// # 契約
/// - 前: [`returned`] のもの @caller
/// - 拒む: [`returned`] の拒むもの
/// - 後: 次の呼び出しか、読みの答え @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる。源に渡したパレットと写しのブロックは返す
///
/// 篩型で絞らない: ゲストの答えはどの値でも
fn advanced(ctx: &mut Ctx<'_, '_, Windowscodecs>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    match step {
        Step::Asked(start, direct) => {
            declined(result, contents)?;
            formatted(ctx, start.source, Step::Second(start, direct))
        }
        Step::Converting(asking) => {
            if let Err(halt) = declined(result, contents) {
                dropped(ctx, asking.palette)?;
                return Err(halt);
            }
            formatted(ctx, asking.start.source, Step::Third(asking))
        }
        Step::Again(asking) => {
            if let Err(halt) = declined(result, contents) {
                dropped(ctx, asking.palette)?;
                return Err(halt);
            }
            resolved(ctx, asking)
        }
        Step::Copied(reading) => copied(ctx, reading, result),
        Step::First(start) => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            let direct = format_in(API, contents)? == Format::Bgr24;
            let iid = if direct { IID_CONVERTING } else { IID_TRANSFORM };
            inquired(ctx, start.source, iid, Step::Asked(start, direct))
        }
        Step::Second(start, direct) => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            let format = format_in(API, contents)?;
            let path = match format {
                _ if direct => Path::Direct,
                Format::Bgr24 => Path::Through,
                Format::Cmyk32 => Path::Inked,
                Format::Bgr32 | Format::Bgra32 | Format::Pbgra32 | Format::Rgb32 | Format::Rgba32 | Format::Prgba32 | Format::Rgb24 | Format::BlackWhite | Format::Gray2 | Format::Gray4 | Format::Gray8 | Format::Gray16 | Format::Bgr555 | Format::Bgr565 | Format::Rgb48 | Format::Rgba64 | Format::Alpha8 | Format::Index(_) => Path::Converted,
            };
            let asking = Asking { start, path, size: Size { width: 0, height: 0 }, wide: 0, high: 0, format, palette: 0, indexed: matches!(format, Format::Index(_)) };
            if direct && matches!(format, Format::Index(_)) {
                return colored(ctx, asking, Step::Early);
            }
            measured(ctx, start.source, Step::Size(asking))
        }
        Step::Early(asking) | Step::Size(asking) | Step::Resized(asking) | Step::Third(asking) | Step::Palette(asking) | Step::Passed(asking) | Step::Fourth(asking) | Step::Resolution(asking) => {
            if failed(result) {
                dropped(ctx, asking.palette)?;
                return Ok(Reply::Return(result));
            }
            answered(ctx, step, asking, contents).or_else(|halt| {
                dropped(ctx, asking.palette)?;
                Err(halt)
            })
        }
    }
}

/// パレットを持つ前の呼び出しを終えた後の、成功の答えの続き。
///
/// # 契約
/// - 前: `asking` は `step` の持つもの @caller
/// - 拒む: 知らない形式は `UnmeasuredFormat` で止まる。形式と大きさの拒みは [`returned`] のもの
/// - 後: 次の呼び出し @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取る途中で止まる
///
/// 篩型で絞らない: ゲストの答えはどの値でも
fn answered(ctx: &mut Ctx<'_, '_, Windowscodecs>, step: Step, asking: Asking, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    let source = asking.start.source;
    match step {
        Step::Early(_) => measured(ctx, source, Step::Size(asking)),
        Step::Size(_) => {
            let asking = Asking { size: size_in(contents)?, ..asking };
            match asking.path {
                Path::Direct => measured(ctx, source, Step::Resized(asking)),
                Path::Through | Path::Inked => formatted(ctx, source, Step::Third(asking)),
                Path::Converted => inquired(ctx, source, IID_CONVERTING, Step::Converting(asking)),
            }
        }
        Step::Resized(_) => {
            let Size { width: wide, height: high } = size_in(contents)?;
            let asking = Asking { wide, high, ..asking };
            match asking.path {
                Path::Direct => formatted(ctx, source, Step::Third(asking)),
                Path::Inked => inquired(ctx, source, IID_TRANSFORM, Step::Again(asking)),
                Path::Converted => {
                    fits(asking.format, asking.size, asking.wide)?;
                    if matches!(asking.format, Format::Index(_)) { colored(ctx, asking, Step::Palette) } else { resolved(ctx, asking) }
                }
                Path::Through => Err(state("そのまま通る道の二度目の大きさ").into()),
            }
        }
        Step::Third(_) => third(ctx, asking, format_in(API, contents)?),
        Step::Palette(_) => {
            let colors = palette_at(ctx, API, asking.palette)?;
            match asking.path {
                Path::Converted | Path::Inked => {
                    if colors.colors().is_empty() {
                        return Err(Refusal::PaletteUnavailable.into());
                    }
                    resolved(ctx, asking)
                }
                Path::Direct | Path::Through => whole(ctx, asking),
            }
        }
        Step::Passed(_) => formatted(ctx, source, Step::Fourth(asking)),
        Step::Fourth(_) => {
            let format = format_in(API, contents)?;
            fits(format, asking.size, asking.size.width)?;
            resolved(ctx, Asking { format, ..asking })
        }
        Step::Resolution(_) => {
            let Size { width, height } = asking.size;
            let inside = match asking.path {
                Path::Direct => width <= asking.wide && height <= asking.high,
                Path::Through | Path::Inked | Path::Converted => true,
            };
            if width == 0 || height == 0 || !inside {
                return Err(Refusal::InvalidArgument.into());
            }
            match asking.path {
                Path::Direct | Path::Through => {
                    if matches!(asking.format, Format::Index(_)) { colored(ctx, asking, Step::Palette) } else { whole(ctx, asking) }
                }
                Path::Inked | Path::Converted => {
                    if crate::source::locks(ctx, asking.start.source) { whole(ctx, asking) } else { rows(ctx, asking) }
                }
            }
        }
        Step::First(_) | Step::Asked(..) | Step::Second(..) | Step::Converting(_) | Step::Again(_) | Step::Copied(_) => Err(state("パレットの源の続き").into()),
    }
}

/// 三度目の形式の後。
///
/// # 契約
/// - 拒む: CMYK の道と他の道で、色の空間の合わない形式は `UnsupportedPixelFormat`。大きすぎる大きさは `ValueOverflow`
/// - 後: 次の呼び出し @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 形式はどれでも (拒む)
fn third(ctx: &mut Ctx<'_, '_, Windowscodecs>, asking: Asking, format: Format) -> Result<Reply, Halt> {
    let source = asking.start.source;
    let asking = Asking { format, ..asking };
    match asking.path {
        Path::Direct => {
            fits(format, Size { width: asking.wide, height: asking.high }, asking.wide)?;
            resolved(ctx, asking)
        }
        Path::Through => {
            if matches!(format, Format::Index(_)) {
                colored(ctx, asking, Step::Passed)
            } else {
                formatted(ctx, source, Step::Fourth(asking))
            }
        }
        Path::Inked => {
            if !matches!(format, Format::Cmyk32 | Format::Bgra32) {
                return Err(Refusal::UnsupportedPixelFormat.into());
            }
            measured(ctx, source, Step::Resized(asking))
        }
        Path::Converted => {
            if format == Format::Cmyk32 {
                return Err(Refusal::UnsupportedPixelFormat.into());
            }
            measured(ctx, source, Step::Resized(asking))
        }
    }
}

/// `size` の絵を、幅 `wide` の行の幅で写せること。
///
/// # 契約
/// - 拒む: 行の幅か絵の大きさが 32 ビットに収まらなければ `ValueOverflow`
/// - 後: 収まる @test(sake::guests wicguestpal::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
fn fits(format: Format, size: Size, wide: u32) -> Result<(), Refusal> {
    let stride = aligned(format.row_bytes(wide))?;
    turned::bounded(format, Size { width: wide, height: size.height.min(1) }, stride)?;
    turned::bounded(format, size, aligned(format.row_bytes(size.width))?)?;
    Ok(())
}

/// 全体を一回の CopyPixels で写す。
///
/// # 契約
/// - 拒む: ブロックを取れなければ `OutOfMemory`
/// - 後: CopyPixels の呼び出し @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取る途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
fn whole(ctx: &mut Ctx<'_, '_, Windowscodecs>, asking: Asking) -> Result<Reply, Halt> {
    let Size { width, height } = asking.size;
    let step = aligned(asking.format.row_bytes(width))?;
    let bytes = Grid { at: 0, stride: step }.size(height).ok_or(Refusal::ValueOverflow)?;
    let block = ctx.heap_alloc_zeroed(bytes)?.ok_or(Refusal::OutOfMemory)?;
    let args = vec![Arg::Block(rect_bytes([0, 0, width, height])), Arg::Value(step), Arg::Value(bytes), Arg::Value(block)];
    let reading = Reading { asking, block, step, row: 0 };
    asked(ctx, asking.start.source, COPY_PIXELS, args, super::Step::Sample(Step::Copied(reading)))
}

/// 一行ずつの写しを始める。
///
/// # 契約
/// - 拒む: ブロックを取れなければ `OutOfMemory`
/// - 後: 始めの行の CopyPixels の呼び出し @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取る途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
fn rows(ctx: &mut Ctx<'_, '_, Windowscodecs>, asking: Asking) -> Result<Reply, Halt> {
    let step = aligned(asking.format.row_bytes(asking.size.width))?;
    // 源が渡した行の幅の全てに書いても収まるように、最後の行の後ろにその分を空ける。
    let asked_stride = aligned(asking.format.row_bytes(asking.wide))?;
    let bytes = Grid { at: 0, stride: step }.size_before(asking.size.height, Grid { at: 0, stride: asked_stride }).ok_or(Refusal::ValueOverflow)?;
    let block = ctx.heap_alloc_zeroed(bytes)?.ok_or(Refusal::OutOfMemory)?;
    row(ctx, Reading { asking, block, step, row: 0 })
}

/// 次の行の CopyPixels。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: CopyPixels の呼び出し @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 行の番号はどの値でも
fn row(ctx: &mut Ctx<'_, '_, Windowscodecs>, reading: Reading) -> Result<Reply, Halt> {
    let Reading { asking, block, step, row } = reading;
    let stride = aligned(asking.format.row_bytes(asking.wide))?;
    let at = Grid { at: block, stride: step }.row(row);
    let args = vec![Arg::Block(rect_bytes([0, row, asking.size.width, 1])), Arg::Value(stride), Arg::Value(stride), Arg::Value(at)];
    asked(ctx, asking.start.source, COPY_PIXELS, args, super::Step::Sample(Step::Copied(reading)))
}

/// CopyPixels の後: 次の行を読むか、色を選ぶ。
///
/// # 契約
/// - 拒む: 源の失敗はそのまま返し、パレットは前のまま
/// - 後: 次の行か、パレットの中身を絵の色から選んで S_OK @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 絵を読む途中で止まる
///
/// 篩型で絞らない: ゲストの答えはどの値でも
fn copied(ctx: &mut Ctx<'_, '_, Windowscodecs>, reading: Reading, result: u32) -> Result<Reply, Halt> {
    let Reading { asking, block, .. } = reading;
    let by_row = matches!(asking.path, Path::Inked | Path::Converted) && !crate::source::locks(ctx, asking.start.source);
    let rows_left = by_row && reading.row.saturating_add(1) < asking.size.height;
    if !failed(result) && rows_left {
        return row(ctx, Reading { row: reading.row.saturating_add(1), ..reading });
    }
    let chosen = if failed(result) { Ok(Reply::Return(result)) } else { built(ctx, reading).map(|()| Reply::Return(S_OK)) };
    dropped(ctx, asking.palette)?;
    ctx.heap_return(block, "パレットの源の置き場")?;
    chosen
}

/// 写した画素から色を選んで、パレットの中身にする。
///
/// # 契約
/// - 拒む: 索引の絵が色を持たなければ `PaletteUnavailable`。二度目の形式が索引でない 24bppBGR の道の索引の絵は `OutOfMemory`
/// - 後: パレットの中身は写した画素の色 @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 絵を読む途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも
fn built(ctx: &mut Ctx<'_, '_, Windowscodecs>, reading: Reading) -> Result<(), Halt> {
    let Reading { asking, block, step, .. } = reading;
    let Asking { start, path, size, format, palette, indexed, .. } = asking;
    let colors = if matches!(format, Format::Index(_)) {
        // 作るビットマップがパレットを持たない形式で始まったとき、Windows は E_OUTOFMEMORY を返す。
        if matches!(path, Path::Direct) && !indexed {
            return Err(Refusal::OutOfMemory.into());
        }
        let colors = palette_at(ctx, API, palette)?;
        if colors.colors().is_empty() {
            return Err(Refusal::PaletteUnavailable.into());
        }
        Some(colors)
    } else {
        None
    };
    if format == Format::Cmyk32 && matches!(path, Path::Direct | Path::Through) {
        // CMYK でない形式を答えた後で CMYK と答える源。Windows がこの画素を色にする式は測れていない。
        return Err(unsupported(API, WindowscodecsCase::UnmeasuredFormat).into());
    }
    if matches!(path, Path::Inked) {
        inked(ctx)?;
    }
    let row = crate::source::row_len(format, size.width)?;
    let mut bytes = Vec::new();
    let held = Grid { at: block, stride: step };
    for y in 0..size.height {
        bytes.extend(read_many(ctx, Va::new(held.row(y)), row)?);
    }
    let count = sake::guest::host_len(start.count);
    let found = picked(format, colors.as_ref(), size.width, &bytes, count, start.transparent)?;
    loads::bitmap(ctx)?;
    set_palette_at(ctx, API, start.this, found)
}
