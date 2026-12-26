//! ゲストの作った源の上の、形式の変換器。
//!
//! 全て Windows 実機 (guest/wicguestconv.golden) で測った。
//! - 初期化は QueryInterface(IWICBitmapSourceTransform)、GetPixelFormat、GetSize の順に聞く。変換があれば、続けて
//!   QueryInterface({7543696A-BC8D-46B0-5F81-8D95728972BE})、GetPixelFormat、GetSize、(索引の源なら) CopyPalette を聞く。大きさはこのとき決まる。
//! - 初めの形式か大きさで断れば、源の参照を一つ持って、もう一度初期化できる。後で断れば、参照を二つ持ったまま使えない。
//!   できた変換器は源の参照を三つ持つ。
//! - 同じ形式への変換は、大きさの他は源の方法そのもの。
//! - 変換のある写しは、矩形の位置を確かめずに、源を 1 行ずつ、源の全体の幅の行 (4 バイトに揃える) の置き場に読む。

use sake_num::{Absent, OrAbsent};
use sake::guest::Va;
use sake::win::Reply;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::series::{self, Method};
use sake::win::state;
use sake_image::{Converting, Dither, Errors, Format, Order, Palette, Size, clear_below};
use sake_save::Save;

use std::rc::Rc;

use super::{COPY_PALETTE, COPY_PIXELS, GET_PIXEL_FORMAT, GET_RESOLUTION, IID_CONVERTING, IID_TRANSFORM};
use sake_windowscodecs_core::turned;
use super::create::dropped;
use super::sample;
use super::{Call, alone, asked, failed, format_in, passed, queried, rect_bytes, size_in, sized, told_size};
use crate::Windowscodecs;
use crate::cases::WindowscodecsCase;
use crate::converter::{self, Asked, Converter, Ready, Shown};
use crate::factory::format_at;
use crate::format::guid_of;
use crate::objects::{Halt, Object, drop_reference, given, made, object, object_mut, palette_at, write};
use sake_windowscodecs_core::buffer::{long_enough, wide_enough};
use sake_windowscodecs_core::holds::Kind;
use sake_windowscodecs_core::rect::extent;
use sake_windowscodecs_core::refusal::Refusal;
use crate::source::{self, Buffer};
use sake::win::api::unsupported;

/// 呼んでいる方法の名前。
const API: &str = "IWICFormatConverter::Initialize";

/// 初期化の引数。
#[derive(Clone, Copy, Debug, Save)]
pub struct Init {
    /// 変換器。
    #[save(1)]
    this: u32,
    /// 源。
    #[save(2)]
    source: u32,
    /// 頼まれた形式の GUID の番地。
    #[save(3)]
    format: Va,
    /// 他の引数。
    #[save(4)]
    asked: Asked,
    /// 源の色から選ぶパレットを入れる物 (源の色を読まなければ 0)。
    #[save(5, absent = 0)]
    chosen: u32,
}

/// 源の色を読み終えた後で、変換器の初期化を続けるもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Resume {
    /// 引数。
    #[save(1)]
    init: Init,
    /// 大きさ。
    #[save(2)]
    size: Size,
    /// 始めの形式。
    #[save(3)]
    first: Format,
    /// 頼まれた形式。
    #[save(4)]
    to: Format,
    /// 透明な黒を足すか ([`converter::clears`])。
    #[save(5)]
    clear: bool,
}

/// 変換を決めた後で、もう一度聞くもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Plan {
    /// 引数。
    #[save(1)]
    init: Init,
    /// 頼まれた形式。
    #[save(2)]
    to: Format,
}

/// 写しの途中。
#[derive(Clone, Copy, Debug, Save)]
pub struct Run {
    /// 変換器。
    #[save(1)]
    this: u32,
    /// 呼んだ側の矩形の位置。
    #[save(2)]
    at: (u32, u32),
    /// 呼んだ側の矩形の幅。
    #[save(3)]
    width: u32,
    /// 呼んだ側の置き場。
    #[save(4)]
    out: u32,
    /// 呼んだ側の行の幅。
    #[save(5)]
    stride: u32,
    /// 源の 1 行の置き場のブロック。
    #[save(6)]
    block: u32,
    /// 源の行の幅。
    #[save(7)]
    row: u32,
    /// 次に読む行。
    #[save(8)]
    down: u32,
    /// 残りの行の数。
    #[save(9)]
    left: u32,
    /// 源が WIC のビットマップか。そのビットマップは、前の行と頼んだ行をそれぞれ一度の CopyPixels で読む。
    #[save(10, absent = false)]
    at_once: bool,
}

/// 源を呼んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Step {
    /// IWICBitmapSourceTransform を尋ねた。
    #[save(1)]
    Transform(#[save(1)] Init),
    /// 始めの形式を聞いた。
    #[save(2)]
    Format(#[save(1)] Init),
    /// 始めの大きさを聞いた。
    #[save(3)]
    Size(
        #[save(1)] Init,
        /// 始めの形式。
        #[save(2)]
        Format,
    ),
    /// 変換の元のインターフェイスを尋ねた。
    #[save(4)]
    Bitmap(
        #[save(1)] Init,
        /// 始めの形式。
        #[save(2)]
        Format,
        /// 頼まれた形式。
        #[save(3)]
        Format,
    ),
    /// 変換の元の形式を聞いた。
    #[save(5)]
    Again(#[save(1)] Plan),
    /// 変換の元の大きさを聞いた。
    #[save(6)]
    Sized(
        #[save(1)] Plan,
        /// 変換の元の形式。
        #[save(2)]
        Format,
    ),
    /// 索引の源のパレットを聞いた。
    #[save(7)]
    Palette {
        /// 変換。
        #[save(1)]
        plan: Plan,
        /// 変換の元の形式。
        #[save(2)]
        from: Format,
        /// 大きさ。
        #[save(3)]
        size: Size,
        /// 源に渡したパレットの物。
        #[save(4)]
        palette: u32,
    },
    /// 源の 1 行を読んだ。
    #[save(8)]
    Row(#[save(1)] Run),
    /// 透明な色を含むパレットを選ぶ前に、形式を聞いた。
    #[save(9)]
    Clear(
        #[save(1)] Init,
        /// 始めの形式。
        #[save(2)]
        Format,
        /// 頼まれた形式。
        #[save(3)]
        Format,
    ),
    /// CMYK の源の形式を聞いた。
    #[save(10)]
    Inked(
        #[save(1)] Init,
        /// 頼まれた形式。
        #[save(2)]
        Format,
    ),
    /// CMYK の源の大きさを聞いた。
    #[save(11)]
    Measured(
        #[save(1)] Init,
        /// 聞き直した形式。
        #[save(2)]
        Format,
        /// 頼まれた形式。
        #[save(3)]
        Format,
    ),
    /// CMYK の源に IWICBitmapSourceTransform を尋ねた。
    #[save(12)]
    Turned(#[save(1)] Resume),
}

/// 初期化を始める。
///
/// # 契約
/// - 拒む: 初期化した後は WINCODEC_ERR_WRONGSTATE、0〜100 でないしきい値は E_INVALIDARG。源の表を読めなければ access violation
/// - 後: 源のインターフェイスを尋ねる @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(crate) fn start(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, source: u32, format: Va, asked: Asked) -> Result<Reply, Halt> {
    open(ctx, this)?;
    clear_below(asked.threshold).ok_or(Refusal::InvalidArgument)?;
    queried(ctx, source, IID_TRANSFORM, super::Step::Convert(Step::Transform(Init { this, source, format, asked, chosen: 0 })))
}

/// 変換器 `this` がまだ初期化できること。
///
/// # 契約
/// - 拒む: 変換器でなければ `End`、初期化した後は WINCODEC_ERR_WRONGSTATE
/// - 後: 何も変えない @test(sake::guests wicguestconv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
fn open(ctx: &Ctx<'_, '_, Windowscodecs>, this: u32) -> Result<(), Halt> {
    let Object::Converter(state) = object(ctx, API, this)? else { return Err(unsupported(API, WindowscodecsCase::NotWicObject).into()) };
    state.open()?;
    Ok(())
}

/// 変換器を `next` にして、源の参照を `holds` 個増やしてから `code` を返す。
///
/// # 契約
/// - 拒む: 初期化した後は WINCODEC_ERR_WRONGSTATE
/// - 後: 源の AddRef を呼んでから `code` @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 呼び出しの並びを作るために借りる
///
/// 篩型で絞らない: どの値でも (並べるだけ)
fn kept(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, next: Converter, (source, holds): (u32, usize), code: u32) -> Result<Reply, Halt> {
    open(ctx, this)?;
    *object_mut(ctx, API, this)? = Object::Converter(next);
    Ok(series::methods(ctx, core::iter::repeat_with(|| Method::add_ref(source)).take(holds).collect(), code)?)
}

/// 初めの形式か大きさで断る。
///
/// # 契約
/// - 後: 源の参照を一つ持ち、`code` を返す @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: [`kept`] の通り
///
/// 篩型で絞らない: どの値でも
fn refused(ctx: &mut Ctx<'_, '_, Windowscodecs>, init: Init, code: u32) -> Result<Reply, Halt> {
    dropped(ctx, init.chosen)?;
    kept(ctx, init.this, Converter::RefusedOutside(init.source), (init.source, 1), code)
}

/// 変換を決めた後で断る。
///
/// # 契約
/// - 後: 源の参照を二つ持ち、`code` を返す @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: [`kept`] の通り
///
/// 篩型で絞らない: どの値でも
fn broken(ctx: &mut Ctx<'_, '_, Windowscodecs>, init: Init, code: u32) -> Result<Reply, Halt> {
    dropped(ctx, init.chosen)?;
    kept(ctx, init.this, Converter::BrokenOutside(init.source), (init.source, 2), code)
}

/// [`broken`] を、途中の拒み `halt` の答えで行う。HRESULT でない答えはそのまま返す。
///
/// # 契約
/// - 拒む: HRESULT の答えでなければ `halt`
/// - 後: [`broken`] @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: [`kept`] の通り
///
/// 篩型で絞らない: どの値でも
fn broke(ctx: &mut Ctx<'_, '_, Windowscodecs>, init: Init, halt: Halt) -> Result<Reply, Halt> {
    match halt {
        Halt::Answer(Reply::Return(code)) => broken(ctx, init, code),
        Halt::Answer(reply) => Err(Halt::Answer(reply)),
        Halt::End(end) => Err(Halt::End(end)),
    }
}

/// 頼まれた変換が、源の色からパレットを選ぶか (パレットを渡さず、種類が中央値分割の、索引の形式への変換)。
///
/// # 契約
/// - 後: 選ぶなら真 @test(sake::guests wicguestcut::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも
const fn sampling(init: Init, to: Format) -> bool {
    matches!(to, Format::Index(_)) && init.asked.kind == 1 && init.asked.palette == 0
}

/// 源の色を読み始める。読み方は IWICPalette::InitializeFromBitmap と同じで、CMYK の源は聞き終えた所から読む。
///
/// # 契約
/// - 拒む: パレットの物を作れないか、源の表を読めなければ止まる
/// - 後: 色を読む始めの呼び出し @test(sake::guests wicguestcut::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作る途中で止まる
///
/// 篩型で絞らない: どの値でも
fn sample_colors(ctx: &mut Ctx<'_, '_, Windowscodecs>, resume: Resume) -> Result<Reply, Halt> {
    let Format::Index(depth) = resume.to else { return Err(state("パレットを選ぶ変換の形式").into()) };
    let chosen = made(ctx, Object::Palette(Palette::default()))?;
    let resume = Resume { init: Init { chosen, ..resume.init }, ..resume };
    let start = sample::Start { this: chosen, source: resume.init.source, count: 1_u32.wrapping_shl(u32::from(depth.bits())), transparent: resume.clear, converting: Some(resume) };
    if resume.first == Format::Cmyk32 { sample::inked_from(ctx, start, resume.size) } else { sample::start(ctx, start) }
}

/// 源の色を読み終えた (`code` はその答え) 後の、初期化の続き。
///
/// # 契約
/// - 拒む: 読みの失敗はその答えで、変換器は使えなくなる
/// - 後: 次の呼び出し @test(sake::guests wicguestcut::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 呼び出しの途中で止まる
///
/// 篩型で絞らない: 答えはどの値でも
pub(super) fn colors_read(ctx: &mut Ctx<'_, '_, Windowscodecs>, resume: Resume, code: u32) -> Result<Reply, Halt> {
    let Resume { init, first, to, .. } = resume;
    if first != Format::Cmyk32 {
        return if failed(code) { broken(ctx, init, code) } else { converting_from(ctx, init, first, to) };
    }
    if failed(code) { broken_inked(ctx, init, code) } else { inked_ready(ctx, resume) }
}

/// 変換の元のインターフェイスを尋ねる。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: QueryInterface の呼び出し @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: どの値でも
fn converting_from(ctx: &mut Ctx<'_, '_, Windowscodecs>, init: Init, first: Format, to: Format) -> Result<Reply, Halt> {
    queried(ctx, init.source, IID_CONVERTING, super::Step::Convert(Step::Bitmap(init, first, to)))
}

/// CMYK の源の準備を終えた後で、ディザと種類を確かめて変換器を作る。
///
/// # 契約
/// - 拒む: 範囲の外のディザかパレットの種類は `InvalidArgument` で、変換器は使えなくなる
/// - 後: 源の参照を三つ持つ変換器と S_OK @test(sake::guests wicguestcut::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`finished`] の通り
///
/// 篩型で絞らない: どの値でも
fn inked_ready(ctx: &mut Ctx<'_, '_, Windowscodecs>, resume: Resume) -> Result<Reply, Halt> {
    let Resume { init, size, first, to, clear: _ } = resume;
    match converter::dithered(ctx, first, to, init.asked) {
        Ok(_) => finished(ctx, init, size, (first, to), None),
        Err(Halt::Answer(Reply::Return(code))) => broken_inked(ctx, init, code),
        Err(halt) => Err(halt),
    }
}

/// CMYK の源の準備の後で断る。
///
/// # 契約
/// - 後: 源の参照を三つ持ち、`code` を返す @test(sake::guests wicguestcut::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: [`kept`] の通り
///
/// 篩型で絞らない: どの値でも
fn broken_inked(ctx: &mut Ctx<'_, '_, Windowscodecs>, init: Init, code: u32) -> Result<Reply, Halt> {
    dropped(ctx, init.chosen)?;
    kept(ctx, init.this, Converter::BrokenInked(init.source), (init.source, 3), code)
}

/// GetPixelFormat を聞く。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: GetPixelFormat の呼び出し @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも
fn formatted(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, step: Step) -> Result<Reply, Halt> {
    asked(ctx, source, GET_PIXEL_FORMAT, vec![Arg::Block(vec![0; 16])], super::Step::Convert(step))
}

/// 源を呼んで戻った続き。
///
/// # 契約
/// - 前: `contents` は渡した場所の今の中身 @caller
/// - 拒む: 源がほかのインターフェイスに答えれば `ForeignInterface`、知らない形式なら `UnmeasuredFormat` で止まる
/// - 後: 次の呼び出しか、始めの方法の答え @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる。読みの置き場は返す
///
/// 篩型で絞らない: ゲストの答えはどの値でも
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    match step {
        Step::Transform(init) => {
            alone(API, result)?;
            formatted(ctx, init.source, Step::Format(init))
        }
        Step::Format(init) => {
            if failed(result) {
                return refused(ctx, init, result);
            }
            let first = format_in(API, contents)?;
            sized(ctx, init.source, super::Step::Convert(Step::Size(init, first)))
        }
        Step::Size(init, first) => {
            if failed(result) {
                return refused(ctx, init, result);
            }
            let size = size_in(contents)?;
            let to = match format_at(ctx, API, init.format) {
                Ok(to) => to,
                Err(halt) => return broke(ctx, init, halt),
            };
            if first == to {
                return finished(ctx, init, size, (first, to), None);
            }
            // CMYK の源は、bgra32 にする準備をする。
            if first == Format::Cmyk32 {
                return formatted(ctx, init.source, Step::Inked(init, to));
            }
            if !sampling(init, to) {
                return converting_from(ctx, init, first, to);
            }
            if init.asked.threshold > 0.0 {
                return formatted(ctx, init.source, Step::Clear(init, first, to));
            }
            sample_colors(ctx, Resume { init, size, first, to, clear: false })
        }
        Step::Clear(init, first, to) => {
            if failed(result) {
                return broken(ctx, init, result);
            }
            // 大きさは色を読む側が聞き直し、変換器の大きさは後の GetSize で決まる。
            let clear = converter::clears(format_in(API, contents)?);
            sample_colors(ctx, Resume { init, size: Size { width: 0, height: 0 }, first, to, clear })
        }
        Step::Inked(init, to) => {
            if failed(result) {
                return broken(ctx, init, result);
            }
            let from = format_in(API, contents)?;
            sized(ctx, init.source, super::Step::Convert(Step::Measured(init, from, to)))
        }
        Step::Measured(init, from, to) => {
            if failed(result) {
                return broken(ctx, init, result);
            }
            let size = size_in(contents)?;
            queried(ctx, init.source, IID_TRANSFORM, super::Step::Convert(Step::Turned(Resume { init, size, first: from, to, clear: init.asked.threshold > 0.0 })))
        }
        Step::Turned(resume) => {
            alone(API, result)?;
            if sampling(resume.init, resume.to) {
                return sample_colors(ctx, resume);
            }
            inked_ready(ctx, resume)
        }
        Step::Bitmap(init, first, to) => {
            alone(API, result)?;
            match converter::dithered(ctx, first, to, init.asked) {
                Ok(_) => formatted(ctx, init.source, Step::Again(Plan { init, to })),
                Err(halt) => broke(ctx, init, halt),
            }
        }
        Step::Again(plan) => {
            if failed(result) {
                return broken(ctx, plan.init, result);
            }
            let from = format_in(API, contents)?;
            sized(ctx, plan.init.source, super::Step::Convert(Step::Sized(plan, from)))
        }
        Step::Sized(plan, from) => {
            if failed(result) {
                return broken(ctx, plan.init, result);
            }
            let size = size_in(contents)?;
            if !matches!(from, Format::Index(_)) {
                return finished(ctx, plan.init, size, (from, plan.to), None);
            }
            let palette = made(ctx, Object::Palette(Palette::default()))?;
            let step = super::Step::Convert(Step::Palette { plan, from, size, palette });
            asked(ctx, plan.init.source, COPY_PALETTE, vec![Arg::Value(palette)], step)
        }
        Step::Palette { plan, from, size, palette } => {
            let colors = palette_at(ctx, API, palette);
            drop_reference(ctx, API, palette)?;
            if failed(result) {
                return broken(ctx, plan.init, result);
            }
            let colors = colors?;
            if colors.colors().is_empty() {
                return broke(ctx, plan.init, Refusal::PaletteUnavailable.into());
            }
            finished(ctx, plan.init, size, (from, plan.to), Some(&colors))
        }
        Step::Row(run) => read_back(ctx, run, result),
    }
}

/// 聞き終えた後で変換器を作る。
///
/// # 契約
/// - 拒む: 変換の拒みは [`broke`]
/// - 後: 源の参照を三つ持つ変換器と S_OK @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`converter::converting`] の通り
///
/// 篩型で絞らない: どの値でも (拒む)
fn finished(ctx: &mut Ctx<'_, '_, Windowscodecs>, init: Init, size: Size, (from, to): (Format, Format), read: Option<&Palette>) -> Result<Reply, Halt> {
    let clear = clear_below(init.asked.threshold).ok_or(Refusal::InvalidArgument)?;
    let picked = if init.chosen == 0 { None } else { Some(palette_at(ctx, API, init.chosen)?) };
    dropped(ctx, init.chosen)?;
    let init = Init { chosen: 0, ..init };
    let order = Order { from, source: None, to, target: None, dither: Dither::None, clear: 0 };
    let built = if from == to {
        Converting::new(order).map_err(|refused| Halt::from(converter::refusal(refused))).map(|conversion| (Rc::new(conversion), Shown::Source(init.source)))
    } else {
        match converter::chosen_dither(from, to, init.asked) {
            Ok(dither) => converter::converting(ctx, API, init.source, converter::order_of(order, dither, clear), init.asked, (read, picked)),
            Err(refused) => Err(refused.into()),
        }
    };
    match built {
        Ok((conversion, palette)) => {
            let ready = Ready { source: init.source, kind: Kind::Filter, conversion, errors: Errors::default(), palette, outside: Some(size) };
            let next = Converter::Ready(ready);
            for held in next.holds() {
                crate::objects::retain(ctx, API, held)?;
            }
            kept(ctx, init.this, next, (init.source, converter::OUTSIDE_HOLDS), S_OK)
        }
        Err(halt) => broke(ctx, init, halt),
    }
}

/// ゲストの作った源の上の変換器の方法 `call` の答え。初期化していないか、WIC の物の上の変換器なら `None`。
///
/// # 契約
/// - 拒む: GetResolution は、変換があれば出力先の NULL が E_INVALIDARG。CopyPixels は [`Converter`] の拒み方
/// - 後: 大きさは初期化のときのもの。同じ形式なら他は源の方法そのもの @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(super) fn answered(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, call: Call) -> Result<Option<Reply>, Halt> {
    let Object::Converter(Converter::Ready(ready)) = object(ctx, API, this)? else { return Ok(None) };
    let Some(size) = ready.outside else { return Ok(None) };
    let (source, from, to) = (ready.source, ready.conversion.from(), ready.conversion.to());
    let same = from == to;
    let reply = match call {
        Call::Size(width, height) => {
            told_size(ctx, size, width, height)?;
            Reply::Return(S_OK)
        }
        Call::PixelFormat(out) if same => passed(ctx, source, GET_PIXEL_FORMAT, vec![Arg::Value(out.get())])?,
        Call::PixelFormat(out) => {
            given(out)?;
            write(ctx, out, &guid_of(to))?;
            Reply::Return(S_OK)
        }
        Call::Resolution(across, down) => {
            if !same {
                given(across)?;
                given(down)?;
            }
            passed(ctx, source, GET_RESOLUTION, vec![Arg::Value(across.get()), Arg::Value(down.get())])?
        }
        Call::Palette(palette) if same => passed(ctx, source, COPY_PALETTE, vec![Arg::Value(palette)])?,
        Call::Palette(_) => return Ok(None),
        Call::Pixels(rect, stride, bytes, out) if same => {
            given(Va::new(out))?;
            let rect = if rect.get() == 0 { Arg::Block(rect_bytes([0, 0, size.width, size.height])) } else { Arg::Value(rect.get()) };
            passed(ctx, source, COPY_PIXELS, vec![rect, Arg::Value(stride), Arg::Value(bytes), Arg::Value(out)])?
        }
        Call::Pixels(rect, stride, bytes, out) => begin(ctx, this, size, (rect, Buffer { stride, size: bytes }, out))?,
    };
    Ok(Some(reply))
}

/// 変換のある写しを始める。
///
/// # 契約
/// - 拒む: 置き場の NULL は E_INVALIDARG、負の幅か高さと、行の幅か大きさの足りないものは CopyPixels の規則の通り。置き場を取れなければ `OutOfMemory`
/// - 後: 始めの行の読み。読む行が無ければ S_OK @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 置き場を取る途中で止まる
///
/// 篩型で絞らない: 語はどの値でも (拒む)
fn begin(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, size: Size, (rect, buffer, out): (Va, Buffer, u32)) -> Result<Reply, Halt> {
    given(Va::new(out))?;
    let words = source::words_at(ctx, rect, size)?;
    let extent = extent(words)?;
    let Object::Converter(Converter::Ready(ready)) = object(ctx, API, this)? else { return Err(state("画素の形式の変換器").into()) };
    let (from, to) = (ready.conversion.from(), ready.conversion.to());
    let written = turned::bounded(to, extent, buffer.stride)?;
    wide_enough(written, buffer.stride)?;
    long_enough(written, buffer.stride, extent.height, buffer.size)?;
    if extent.height == 0 {
        return Ok(Reply::Return(S_OK));
    }
    let [x, y, _, _] = words.map(i32::cast_unsigned);
    let lead = if ready.conversion.carries() { ready.conversion.lead(&ready.errors, y).absent(Absent::NotFound, y) } else { y };
    let source = ready.source;
    let at_once = source::locks(ctx, source);
    let left = y.wrapping_add(extent.height).wrapping_sub(lead);
    let (row, room) = if at_once {
        let row = aligned(from, extent.width)?;
        let rows = extent.height.max(y.wrapping_sub(lead));
        (row, row.checked_mul(rows).ok_or(Refusal::ValueOverflow)?)
    } else {
        let row = aligned(from, size.width)?;
        (row, row.max(aligned(from, extent.width)?))
    };
    let block = ctx.heap_alloc_zeroed(room)?.ok_or(Refusal::OutOfMemory)?;
    next(ctx, Run { this, at: (x, y), width: extent.width, out, stride: buffer.stride, block, row, down: lead, left, at_once })
}

/// 4 バイトに揃えた 1 行のバイト数。
///
/// # 契約
/// - 拒む: 語に収まらなければ VALUEOVERFLOW
/// - 後: 4 の倍数 @test(sake::guests wicguestconv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 幅はどの値でも (拒む)
fn aligned(format: Format, width: u32) -> Result<u32, Refusal> {
    u32::try_from(format.row_bytes(width).next_multiple_of(4)).map_err(|_| Refusal::ValueOverflow)
}

/// 次の一回の読みの行の数: 源が WIC のビットマップなら、前の行か頼んだ行の残りの全て。他は 1 行。
///
/// # 契約
/// - 前: `run.left` は 0 でない @caller
/// - 後: 残りを超えない @test(sake::guests wicstackb::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも
const fn rows_at_once(run: Run) -> u32 {
    if !run.at_once {
        1
    } else if before(run) {
        run.at.1.wrapping_sub(run.down)
    } else {
        run.left
    }
}

/// 次の行の読み。読み終えていれば置き場を返して S_OK。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: 源の CopyPixels の呼び出しか S_OK。頼んだ行より前の行は左の端から読む @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 置き場を返せなければ止まる
///
/// 篩型で絞らない: 行の数はどの値でも
fn next(ctx: &mut Ctx<'_, '_, Windowscodecs>, run: Run) -> Result<Reply, Halt> {
    if run.left == 0 {
        freed(ctx, run.block)?;
        return Ok(Reply::Return(S_OK));
    }
    let Object::Converter(Converter::Ready(ready)) = object(ctx, API, run.this)? else { return Err(state("画素の形式の変換器").into()) };
    let source = ready.source;
    let rows = rows_at_once(run);
    let rect = rect_bytes([left_of(run), run.down, run.width, rows]);
    let args = vec![Arg::Block(rect), Arg::Value(run.row), Arg::Value(run.row.wrapping_mul(rows)), Arg::Value(run.block)];
    asked(ctx, source, COPY_PIXELS, args, super::Step::Convert(Step::Row(run)))
}

/// 読みの置き場を返す。
///
/// # 契約
/// - 拒む: 置き場を返せなければ `End`
/// - 後: 返した @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 置き場を返す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
fn freed(ctx: &mut Ctx<'_, '_, Windowscodecs>, block: u32) -> Result<(), Halt> {
    Ok(ctx.heap_return(block, "変換器の置き場")?)
}

/// 今の行を読む左の端: 頼んだ行より前の行は 0。
///
/// # 契約
/// - 後: 0 か頼んだ矩形の左の端 @test(sake::guests wicguestconv::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも
const fn left_of(run: Run) -> u32 {
    if before(run) { 0 } else { run.at.0 }
}

/// 今の行が、頼んだ矩形より前の行か (位置は符号の無い語なので、差の符号で見る)。
///
/// # 契約
/// - 後: 前の行なら真 @test(sake::guests wicguestconv::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも
const fn before(run: Run) -> bool {
    run.down.wrapping_sub(run.at.1).cast_signed() < 0
}

/// 源の行を読んで戻った後: 変えて呼んだ側の置き場へ写し、次を読む。
///
/// # 契約
/// - 拒む: 源の失敗はそのまま返し、それまでの行は残る。失敗でない別の答えは無視する
/// - 後: 次の読み @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: ゲストの答えはどの値でも
fn read_back(ctx: &mut Ctx<'_, '_, Windowscodecs>, run: Run, result: u32) -> Result<Reply, Halt> {
    if failed(result) {
        freed(ctx, run.block)?;
        return Ok(Reply::Return(result));
    }
    let rows = rows_at_once(run);
    for index in 0..rows {
        let block = run.block.wrapping_add(run.row.wrapping_mul(index));
        converted_row(ctx, Run { block, down: run.down.wrapping_add(index), ..run })?;
    }
    next(ctx, Run { down: run.down.wrapping_add(rows), left: run.left.wrapping_sub(rows), ..run })
}

/// 置き場の行 `run.block` を、絵の行 `run.down` として変えて写す。
///
/// # 契約
/// - 拒む: 置き場を読めないか呼んだ側の置き場へ書けなければ access violation
/// - 後: 頼んだ矩形の行は呼んだ側の置き場に書く。前の行は誤差だけを進める @test(sake::guests wicguestconv::the_default_host_matches_windows) @test(sake::guests wicstackb::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: 行の番号はどの値でも
fn converted_row(ctx: &mut Ctx<'_, '_, Windowscodecs>, run: Run) -> Result<(), Halt> {
    let Object::Converter(Converter::Ready(ready)) = object(ctx, API, run.this)? else { return Err(state("画素の形式の変換器").into()) };
    let (conversion, mut errors) = (Rc::clone(&ready.conversion), if ready.conversion.carries() { ready.errors.clone() } else { Errors::default() });
    let (from, to) = (conversion.from(), conversion.to());
    let line = crate::objects::read_many(ctx, Va::new(run.block), source::row_len(from, run.width)?)?;
    let mut target = vec![0; source::row_len(to, run.width)?];
    let early = before(run);
    // 前の行は誤差を進めるだけで、書かない。
    let shown: &mut [u8] = if early { &mut [] } else { &mut target };
    conversion.row(&mut errors, sake_image::Run { x: left_of(run), y: run.down, width: run.width }, &line, shown);
    if conversion.carries() {
        let Object::Converter(Converter::Ready(ready)) = object_mut(ctx, API, run.this)? else { return Err(state("画素の形式の変換器").into()) };
        ready.errors = errors;
    }
    if !early {
        let at = run.out.wrapping_add(run.stride.wrapping_mul(run.down.wrapping_sub(run.at.1)));
        source::pasted(ctx, Va::new(at), &target, (to, run.width), false)?;
    }
    Ok(())
}
