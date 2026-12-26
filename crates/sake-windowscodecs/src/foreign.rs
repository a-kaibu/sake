//! ゲストの作った源 (IWICBitmapSource) の上の、切り抜きと向きの変換。
//!
//! 全て Windows 実機 (guest/wicguest.golden) で測った。
//! - 源の方法は、実機の順にゲストを呼ぶ。答えを待つ間の残りは続き ([`Step`]) に持つので、どこで保存しても続きから動く。
//! - 大きさと形式を聞くのは初期化のときで、形式と切り抜きの大きさはそのとき決まる。解像度とパレットは、聞かれるたびに呼んだ側の
//!   出力先のまま源に尋ね、源の答えをそのまま返す。
//! - 画素は持たない。そのままの向きと切り抜きは源の CopyPixels そのもので、他の向きは [`plan`] の順に読む。

pub mod convert;
pub mod create;
pub mod direct;
pub mod lazy;
pub mod sample;
pub mod scale;
pub mod view;

use sake::win::args::ComObject;
use sake_image::{Format, Size, Turn};
use sake_save::Save;

use sake_windowscodecs_core::turned::{self, Piece, Plan, Way};
use super::Windowscodecs;
use super::cases::WindowscodecsCase;
use super::format::{format_of, guid_of};
use super::source::Buffer;
use super::objects::{Halt, Object, given, object, object_mut, write};
use sake_windowscodecs_core::rect::{self, clipped};
use sake_windowscodecs_core::refusal::Refusal;
use super::transform::{Clipper, Turning};
use sake::win::callback::{Callback, Then};
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{S_OK, guid};
use sake::win::series::{self, Method};
use sake::win::state;

/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// IWICBitmapSource の仮想関数の表の番号。
const QUERY_INTERFACE: u32 = 0;
/// IUnknown の AddRef。
const ADD_REF: u32 = 1;
/// IUnknown の Release。
const RELEASE: u32 = 2;
/// GetSize。
const GET_SIZE: u32 = 3;
/// GetPixelFormat。
const GET_PIXEL_FORMAT: u32 = 4;
/// GetResolution。
const GET_RESOLUTION: u32 = 5;
/// CopyPalette。
const COPY_PALETTE: u32 = 6;
/// CopyPixels。
const COPY_PIXELS: u32 = 7;

/// 向きの変換が源に尋ねる、向きを変えた写しのインターフェイス (IWICPlanarBitmapSourceTransform)。
const IID_PLANAR: [u8; 16] = guid(0x3AFF_9CCE, 0xBE95, 0x4303, [0xB9, 0x27, 0xE7, 0xD1, 0x6F, 0xF4, 0xA6, 0x13]);
/// IWICBitmapSourceTransform。
const IID_TRANSFORM: [u8; 16] = guid(0x3B16_811B, 0x6A43, 0x4EC9, [0xB7, 0x13, 0x3D, 0x5A, 0x0C, 0x13, 0xB9, 0x40]);
/// IWICBitmap。
const IID_BITMAP: [u8; 16] = guid(0x0000_0121, 0xA8F2, 0x4877, [0xBA, 0x0A, 0xFD, 0x2B, 0x66, 0x45, 0xFB, 0x94]);

/// 形式の変換器が、変換を決めた後で源に尋ねるインターフェイス (CI の windows-2025 で IID を測った)。
const IID_CONVERTING: [u8; 16] = guid(0x7543_696A, 0xBC8D, 0x46B0, [0x5F, 0x81, 0x8D, 0x95, 0x72, 0x89, 0x72, 0xBE]);

/// ゲストの作った源の上の向きの変換。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Turner {
    /// 源 (参照を一つ持つ)。
    #[save(1)]
    pub(super) source: u32,
    /// 向き。
    #[save(2)]
    turn: Turn,
    /// 初期化のときに源の答えた形式。
    #[save(3)]
    format: Format,
    /// 向きを変えた大きさ。
    #[save(4)]
    size: Size,
}

/// 初期化の途中の向きの変換。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Start {
    /// 作る物。
    #[save(1)]
    this: u32,
    /// 源。
    #[save(2)]
    source: u32,
    /// 向き。
    #[save(3)]
    turn: Turn,
    /// 向きの指定の語。
    #[save(4, absent = 0)]
    options: u32,
    /// 源の向きを変えた写しのインターフェイス。無ければ 0。
    #[save(5, absent = 0)]
    transform: u32,
}

/// 写しの途中の向きの変換。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Copying {
    /// 源。
    #[save(1)]
    source: u32,
    /// 読み方。
    #[save(2)]
    plan: Plan,
    /// 呼んだ側の置き場。
    #[save(3)]
    out: u32,
    /// 呼んだ側の行の幅。
    #[save(4)]
    stride: u32,
    /// 読みの置き場のブロック (直に読むなら 0)。
    #[save(5)]
    block: u32,
    /// 読んだ行の数。
    #[save(6)]
    done: u32,
}

/// 向きの変換が CopyPixels を受けて、源の大きさを待つ間に持つもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Sizing {
    /// 向きの変換。
    #[save(1)]
    turner: Turner,
    /// 呼んだ側の矩形の語。
    #[save(2)]
    words: [i32; 4],
    /// 呼んだ側の置き場。
    #[save(3)]
    out: u32,
    /// 呼んだ側の行の幅。
    #[save(4)]
    stride: u32,
}

/// 源を呼んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Step {
    /// 切り抜きの初期化が、源の大きさを聞いた。
    #[save(1)]
    Clip {
        /// 切り抜き。
        #[save(1)]
        this: u32,
        /// 源。
        #[save(2)]
        source: u32,
        /// 頼まれた矩形の語。
        #[save(3)]
        words: [i32; 4],
    },
    /// 向きの変換の初期化が、[`IID_PLANAR`] を尋ねた。
    #[save(2)]
    Planar(#[save(1)] Start),
    /// [`IID_TRANSFORM`] を尋ねた。
    #[save(3)]
    Transform(#[save(1)] Start),
    /// 形式を聞いた。
    #[save(4)]
    Format(#[save(1)] Start),
    /// [`IID_BITMAP`] を尋ねた。
    #[save(5)]
    Bitmap(#[save(1)] Start, #[save(2)] Format),
    /// 大きさを聞いた。
    #[save(6)]
    Sized(#[save(1)] Start, #[save(2)] Format),
    /// 写しの前に大きさを聞いた。
    #[save(7)]
    Sizing(#[save(1)] Sizing),
    /// 源の行を読んだ。
    #[save(8)]
    Read(#[save(1)] Copying),
    /// 形式の変換器の初期化か写し。
    #[save(9)]
    Convert(#[save(1)] convert::Step),
    /// 源からビットマップを作る。
    #[save(10)]
    Create(#[save(1)] create::Step),
    /// 源の色からパレットを選ぶ。
    #[save(11)]
    Sample(#[save(1)] sample::Step),
    /// ゲストの作った源の上の大きさの変換。
    #[save(12)]
    Scale(#[save(1)] scale::Step),
    /// 源を毎回読むビットマップの据え付けが、源の写しを聞いた。
    #[save(13)]
    View(#[save(1)] view::Locking),
    /// 向きを変えた写しを持つ源の上の向きの変換。
    #[save(14)]
    Direct(#[save(1)] direct::Step),
}

/// 源 `source` の `slot` 番目の方法の番地と、this を先頭に足した引数。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation の答え
/// - 後: 引数の先頭は源 @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番号はどの値でも (表から読むだけ)
fn method(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, slot: u32, args: Vec<Arg>) -> Result<(u32, Vec<Arg>), Halt> {
    let target = ctx.method_at(ComObject(source), slot)?.map_err(Halt::Answer)?;
    Ok((target, core::iter::once(Arg::Value(source)).chain(args).collect()))
}

/// 源 `source` の `slot` 番目の方法を引数 `args` で呼び、戻ったら `step` を続ける。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation の答え
/// - 後: 方法の呼び出し @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番号はどの値でも (表から読むだけ)
fn asked(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, slot: u32, args: Vec<Arg>, step: Step) -> Result<Reply, Halt> {
    let (target, args) = method(ctx, source, slot, args)?;
    Ok(sake::win::leaf::call(ctx, target, args, &super::Next::Source(step)))
}

/// 源 `source` の `slot` 番目の方法を引数 `args` で呼び、その答えをそのまま返す。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation の答え
/// - 後: 方法の呼び出し @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番号はどの値でも (表から読むだけ)
fn passed(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, slot: u32, args: Vec<Arg>) -> Result<Reply, Halt> {
    let (target, args) = method(ctx, source, slot, args)?;
    Ok(Reply::Call(Callback { target, args, then: Then::Result }))
}

/// 源のインターフェイス `iid` を尋ねる。源が WIC の物なら、尋ねた後の続きをそのまま行う。
///
/// 切り抜き・向き・大きさ・形式の変換器・ビットマップの上に重ねた物の測定 (guest/wicstack.golden) では、内側の物に尋ねた答えは
/// ゲストの源に届かない。
///
/// # 契約
/// - 拒む: [`asked`] と [`returned`] の拒むもの
/// - 後: ゲストの作った源なら QueryInterface の呼び出し。WIC の物なら、尋ねずに次の呼び出し @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake::guests wicstack::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも
fn queried(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, iid: [u8; 16], step: Step) -> Result<Reply, Halt> {
    if ctx.dll().objects.kind_ref(source).is_some() {
        return returned(ctx, step, E_NOINTERFACE, &[]);
    }
    asked(ctx, source, QUERY_INTERFACE, vec![Arg::Block(iid.to_vec()), Arg::Block(vec![0; 4])], step)
}

/// 源の大きさを聞く。
///
/// # 契約
/// - 拒む: [`asked`] の拒むもの
/// - 後: GetSize の呼び出し @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも
fn sized(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, step: Step) -> Result<Reply, Halt> {
    asked(ctx, source, GET_SIZE, vec![Arg::Block(vec![0; 4]), Arg::Block(vec![0; 4])], step)
}

/// [`sized`] の答え。
///
/// # 契約
/// - 拒む: 渡した場所が無ければ `End`
/// - 後: 源の書いた大きさ @test(sake::guests wicguest::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイト列はどれでも (拒む)
fn size_in(contents: &[Vec<u8>]) -> Result<Size, Halt> {
    let [width, height] = contents else { return Err(state("GetSize に渡した場所").into()) };
    let word = |bytes: &[u8]| bytes.first_chunk().map(|word| u32::from_le_bytes(*word)).ok_or(state("GetSize に渡した場所"));
    Ok(Size { width: word(width)?, height: word(height)? })
}

/// GetPixelFormat の答えの形式。
///
/// # 契約
/// - 拒む: 渡した場所が無ければ `End`、知らない形式なら `UnmeasuredFormat` で止まる
/// - 後: 源の書いた形式 @test(sake::guests wicguestconv::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイト列はどれでも (拒む)
fn format_in(api: &'static str, contents: &[Vec<u8>]) -> Result<Format, Halt> {
    let guid = contents.first().and_then(|bytes| bytes.first_chunk()).ok_or(state("GetPixelFormat に渡した場所"))?;
    Ok(format_of(*guid).ok_or(unsupported(api, WindowscodecsCase::UnmeasuredFormat))?)
}

/// HRESULT が失敗か。
///
/// # 契約
/// - 後: 最上位のビット @test(sake::guests wicguest::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも
const fn failed(result: u32) -> bool {
    result & 0x8000_0000 != 0
}

/// ゲストの作った源の上の、切り抜きの初期化。
///
/// # 契約
/// - 拒む: 矩形を読めないか源の表を読めなければ access violation
/// - 後: 源の大きさを聞く @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, u32, Va) -> Result<Reply, Halt>)]
pub(super) fn clip(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, source: u32, rect: Va) -> Result<Reply, Halt> {
    // 矩形は NULL でないので、大きさを使わない。
    let words = super::source::words_at(ctx, rect, Size { width: 0, height: 0 })?;
    sized(ctx, source, Step::Clip { this, source, words })
}

/// ゲストの作った源の上の、向きの変換の初期化。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: 源のインターフェイスを尋ね始める @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, u32, u32) -> Result<Reply, Halt>)]
pub(super) fn turn(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, source: u32, options: u32) -> Result<Reply, Halt> {
    let start = Start { this, source, turn: Turn::of_options(options), options, transform: 0 };
    queried(ctx, source, IID_PLANAR, Step::Planar(start))
}

/// 源を呼んで戻った続き。
///
/// # 契約
/// - 前: `contents` は渡した場所の今の中身 @caller
/// - 拒む: 源の答えの失敗はそのまま返す。源がほかのインターフェイスに答えれば `ForeignInterface`、知らない形式なら `UnmeasuredFormat` で止まる
/// - 後: 次の呼び出しか、始めの方法の答え @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる。読みの置き場は返す
///
/// 篩型で絞らない: ゲストの答えはどの値でも
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Step, u32, &[Vec<u8>]) -> Result<Reply, Halt>)]
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    const API: &str = "IWICBitmapSource";
    match step {
        Step::Clip { this, source, words } => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            let rect = clipped(words, size_in(contents)?)?;
            let held = object_mut(ctx, API, this)?;
            if !matches!(held, Object::Clipper(None)) {
                return Err(Refusal::WrongState.into());
            }
            *held = Object::GuestClipper(Clipper { source, rect });
            Ok(series::methods(ctx, vec![Method::add_ref(source)], result)?)
        }
        Step::Planar(start) => {
            alone(API, result)?;
            queried(ctx, start.source, IID_TRANSFORM, Step::Transform(start))
        }
        Step::Transform(start) => {
            if failed(result) {
                return formatted(ctx, start);
            }
            let out = contents.get(1).and_then(|bytes| bytes.first_chunk()).ok_or(state("QueryInterface に渡した場所"))?;
            direct::found(ctx, start, u32::from_le_bytes(*out))
        }
        Step::Format(start) => {
            if failed(result) {
                return direct::settled(ctx, start, false, result);
            }
            let format = format_in(API, contents)?;
            if start.turn.swaps() && format.bits() >= 8 {
                return queried(ctx, start.source, IID_BITMAP, Step::Bitmap(start, format));
            }
            sized(ctx, start.source, Step::Sized(start, format))
        }
        Step::Direct(step) => direct::returned(ctx, step, result, contents),
        Step::Bitmap(start, format) => {
            alone(API, result)?;
            sized(ctx, start.source, Step::Sized(start, format))
        }
        Step::Sized(start, format) => {
            if failed(result) {
                return direct::settled(ctx, start, false, result);
            }
            let size = start.turn.size(size_in(contents)?);
            became(ctx, start.this, Object::GuestTurner(Turner { source: start.source, turn: start.turn, format, size }))?;
            direct::settled(ctx, start, true, result)
        }
        Step::Sizing(sizing) => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            begin(ctx, sizing, size_in(contents)?)
        }
        Step::Read(copying) => read_back(ctx, copying, result),
        Step::Convert(step) => convert::returned(ctx, step, result, contents),
        Step::Create(step) => create::returned(ctx, step, result, contents),
        Step::Sample(step) => sample::returned(ctx, step, result, contents),
        Step::Scale(step) => scale::returned(ctx, step, result, contents),
        Step::View(locking) => view::returned(ctx, locking, result),
    }
}

/// まだ初期化していない向きの変換 `this` を `turned` にする。
///
/// # 契約
/// - 拒む: 向きの変換でないか初期化した後なら WINCODEC_ERR_WRONGSTATE
/// - 後: 物は `turned` @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake::guests wicturned::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
fn became(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, turned: Object) -> Result<(), Halt> {
    let held = object_mut(ctx, "IWICBitmapSource", this)?;
    if !matches!(held, Object::Turner(Turning::New | Turning::Refused(_))) {
        return Err(Refusal::WrongState.into());
    }
    *held = turned;
    Ok(())
}

/// 画素を読む道の初期化: 源の形式を聞く。
///
/// # 契約
/// - 拒む: [`asked`] の拒むもの
/// - 後: GetPixelFormat の呼び出し @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake::guests wicturned::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも
fn formatted(ctx: &mut Ctx<'_, '_, Windowscodecs>, start: Start) -> Result<Reply, Halt> {
    asked(ctx, start.source, GET_PIXEL_FORMAT, vec![Arg::Block(vec![0; 16])], Step::Format(start))
}

/// 向きの変換の GetResolution: 出力先を確かめ、縦横を入れ替えるなら出力先も入れ替えて源に尋ねる。
///
/// # 契約
/// - 拒む: 出力先の NULL は E_INVALIDARG
/// - 後: 源の GetResolution の呼び出し @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake::guests wicturned::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも
fn resolved(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, swaps: bool, (across, down): (Va, Va)) -> Result<Reply, Halt> {
    given(across)?;
    given(down)?;
    let (across, down) = if swaps { (down, across) } else { (across, down) };
    passed(ctx, source, GET_RESOLUTION, vec![Arg::Value(across.get()), Arg::Value(down.get())])
}

/// 源がほかのインターフェイスに答えないこと。
///
/// # 契約
/// - 拒む: 答えれば `ForeignInterface` で止まる
/// - 後: どの失敗の答えも、無いのと同じ @test(sake::guests wicguest::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (拒む)
fn alone(api: &'static str, result: u32) -> Result<(), Halt> {
    if failed(result) { Ok(()) } else { Err(unsupported(api, WindowscodecsCase::ForeignInterface).into()) }
}

/// 切り抜きと向きの変換の GetSize。
///
/// # 契約
/// - 拒む: 出力先の NULL は E_INVALIDARG、書けなければ access violation
/// - 後: 初期化のときの大きさ @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Size, Va, Va) -> Result<(), Halt>)]
fn told_size(ctx: &mut Ctx<'_, '_, Windowscodecs>, size: Size, width: Va, height: Va) -> Result<(), Halt> {
    given(width)?;
    given(height)?;
    write(ctx, width, &size.width.to_le_bytes())?;
    write(ctx, height, &size.height.to_le_bytes())
}

/// 絵の源の方法の、ゲストの作った源の上の物の分。
#[derive(Clone, Copy, Debug)]
pub(super) enum Call {
    /// GetSize。
    Size(Va, Va),
    /// GetPixelFormat。
    PixelFormat(Va),
    /// GetResolution。
    Resolution(Va, Va),
    /// CopyPalette。
    Palette(u32),
    /// CopyPixels (矩形、行の幅、大きさ、置き場)。
    Pixels(Va, u32, u32, u32),
}

/// `this` がゲストの作った源の上の物なら、方法 `call` の答え。他の物なら `None`。
///
/// # 契約
/// - 拒む: CopyPixels の引数は、切り抜きは切り抜きの矩形の規則と置き場の NULL、そのままの向きは幅と高さの符号・置き場の NULL・大きさ、他の向きも同じ (行の幅は見ない)
/// - 後: 大きさは初期化のときのもの。形式・解像度 (縦横を入れ替えるなら出力先も入れ替える)・パレットと、切り抜きとそのままの向きの画素は、源の方法そのもの @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, Call) -> Result<Option<Reply>, Halt>)]
pub(super) fn answered(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, call: Call) -> Result<Option<Reply>, Halt> {
    const API: &str = "IWICBitmapSource";
    let (source, size, turner, rect) = match object(ctx, API, this)? {
        Object::Converter(_) => return convert::answered(ctx, this, call),
        Object::GuestClipper(clipper) => (clipper.source, clipper.rect.size, None, Some(clipper.rect)),
        Object::GuestTurner(turner) => (turner.source, turner.size, Some(*turner), None),
        Object::GuestBitmap(_) => return lazy::answered(ctx, this, call).map(Some),
        Object::GuestDirect(direct) | Object::GuestDirectScaler(direct) => {
            let direct = *direct;
            return direct::answered(ctx, direct, call).map(Some);
        }
        Object::Bitmap(bitmap) => {
            return match (bitmap.guest(), call) {
                (Some(source), Call::Pixels(rect, stride, size, out)) => view::copy(ctx, source, [rect.get(), stride, size, out]).map(Some),
                (Some(_), Call::Size(..) | Call::PixelFormat(_) | Call::Resolution(..) | Call::Palette(_)) | (None, _) => Ok(None),
            };
        }
        Object::GuestScaler(scaled) => {
            let (source, (size, format)) = (scaled.source, scale::shown(scaled));
            let reply = match call {
                Call::Size(width, height) => {
                    told_size(ctx, size, width, height)?;
                    Reply::Return(S_OK)
                }
                Call::PixelFormat(out) => {
                    given(out)?;
                    write(ctx, out, &guid_of(format))?;
                    Reply::Return(S_OK)
                }
                Call::Resolution(across, down) => passed(ctx, source, GET_RESOLUTION, vec![Arg::Value(across.get()), Arg::Value(down.get())])?,
                Call::Palette(palette) => {
                    given(Va::new(palette))?;
                    return Err(Refusal::PaletteUnavailable.into());
                }
                Call::Pixels(rect, stride, bytes, out) => scale::copy(ctx, this, rect, Buffer { stride, size: bytes }, out)?,
            };
            return Ok(Some(reply));
        }
        Object::Factory | Object::Palette(_) | Object::Lock(_) | Object::Clipper(_) | Object::Turner(_) | Object::Scaler(_) | Object::Stream(_) | Object::Decoder(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) => return Ok(None),
    };
    let swaps = turner.is_some_and(|turner| turner.turn.swaps());
    let reply = match call {
        Call::Size(width, height) => {
            told_size(ctx, size, width, height)?;
            Reply::Return(S_OK)
        }
        Call::PixelFormat(out) => passed(ctx, source, GET_PIXEL_FORMAT, vec![Arg::Value(out.get())])?,
        Call::Resolution(across, down) => {
            // 向きの変換は出力先を自分で確かめ、切り抜きはそのまま源に渡す。
            if turner.is_some() {
                resolved(ctx, source, swaps, (across, down))?
            } else {
                passed(ctx, source, GET_RESOLUTION, vec![Arg::Value(across.get()), Arg::Value(down.get())])?
            }
        }
        Call::Palette(palette) => passed(ctx, source, COPY_PALETTE, vec![Arg::Value(palette)])?,
        Call::Pixels(asked_rect, stride, bytes, out) => {
            let words = super::source::words_at(ctx, asked_rect, size)?;
            if let Some(cut) = rect {
                let part = clipped(words, size)?;
                given(Va::new(out))?;
                let shifted = cut.part(part).ok_or(Refusal::InvalidArgument)?;
                copied_from(ctx, source, [shifted.x, shifted.y, shifted.size.width, shifted.size.height], (stride, bytes, out))?
            } else {
                let turner = turner.ok_or(state("向きの変換"))?;
                let extent = rect::extent(words)?;
                given(Va::new(out))?;
                turned::holds(turner.format, extent, stride, bytes)?;
                if turner.turn.keeps() {
                    copied_from(ctx, source, words.map(i32::cast_unsigned), (stride, bytes, out))?
                } else {
                    sized(ctx, source, Step::Sizing(Sizing { turner, words, out, stride }))?
                }
            }
        }
    };
    Ok(Some(reply))
}

/// WICRect の四つの語のバイト。
///
/// # 契約
/// - 後: X・Y・Width・Height の順の 16 バイト @test(sake::guests wicguest::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも
fn rect_bytes(words: [u32; 4]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// 源の CopyPixels を呼び、その答えをそのまま返す。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: 呼び出し @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 引数はどの値でも (渡すだけ)
fn copied_from(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, rect: [u32; 4], (stride, size, out): (u32, u32, u32)) -> Result<Reply, Halt> {
    passed(ctx, source, COPY_PIXELS, vec![Arg::Block(rect_bytes(rect)), Arg::Value(stride), Arg::Value(size), Arg::Value(out)])
}

/// 向きを変える写しを、源の大きさ `under` を聞いた後から始める。
///
/// # 契約
/// - 拒む: 読みの置き場が大きすぎれば桁あふれ、取れなければ `OutOfMemory`
/// - 後: 始めの読み。読む行が無ければ S_OK @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 置き場を取る途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Sizing, Size) -> Result<Reply, Halt>)]
fn begin(ctx: &mut Ctx<'_, '_, Windowscodecs>, sizing: Sizing, under: Size) -> Result<Reply, Halt> {
    let Sizing { turner, words, out, stride } = sizing;
    let mut plan = Plan::new(turner.turn, turner.format, words, under);
    // 縦横を入れ替える向きは、WIC のビットマップなら源の矩形を一度に読む。
    if plan.way != Way::InPlace && super::source::locks(ctx, turner.source) {
        plan.way = Way::Whole;
    }
    let (_, size) = plan.room()?;
    let block = if plan.way == Way::InPlace { 0 } else { ctx.heap_alloc_zeroed(size)?.ok_or(Refusal::OutOfMemory)? };
    next(ctx, Copying { source: turner.source, plan, out, stride, block, done: 0 })
}

/// 次の読み。読み終えていれば置き場を返して S_OK。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: 源の CopyPixels の呼び出しか S_OK @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 置き場を返せなければ止まる
///
/// 篩型で絞らない: 行の数はどの値でも
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Copying) -> Result<Reply, Halt>)]
fn next(ctx: &mut Ctx<'_, '_, Windowscodecs>, copying: Copying) -> Result<Reply, Halt> {
    let Copying { source, plan, out, stride, block, done } = copying;
    let Some(piece) = plan.piece(done)? else {
        freed(ctx, block)?;
        return Ok(Reply::Return(S_OK));
    };
    let Piece { rect, .. } = piece;
    let (stride, size, to) = if plan.way == Way::InPlace {
        let row = u32::try_from(plan.format.row_bytes(rect.size.width)).map_err(|_| Refusal::ValueOverflow)?;
        (stride, row, out.wrapping_add(stride.wrapping_mul(plan.lands(done, 1))))
    } else {
        (piece.stride, piece.size, block)
    };
    let args = vec![Arg::Block(rect_bytes([rect.x, rect.y, rect.size.width, rect.size.height])), Arg::Value(stride), Arg::Value(size), Arg::Value(to)];
    asked(ctx, source, COPY_PIXELS, args, Step::Read(copying))
}

/// 読みの置き場を返す。
///
/// # 契約
/// - 拒む: 使っているブロックの先頭でなければ `Internal`
/// - 後: ブロックはヒープに戻る。0 は何もしない @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32) -> Result<(), Halt>)]
fn freed(ctx: &mut Ctx<'_, '_, Windowscodecs>, block: u32) -> Result<(), Halt> {
    if block == 0 { Ok(()) } else { Ok(ctx.heap_return(block, "向きの変換の置き場")?) }
}

/// 源の行を読んで戻った後: 向きを変えて呼んだ側の置き場へ写し、次を読む。
///
/// # 契約
/// - 拒む: 源の失敗はそのまま返し、それまでに写した行は残る
/// - 後: 次の読み @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる。読みの置き場は返す
///
/// 篩型で絞らない: ゲストの答えはどの値でも
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Copying, u32) -> Result<Reply, Halt>)]
fn read_back(ctx: &mut Ctx<'_, '_, Windowscodecs>, copying: Copying, result: u32) -> Result<Reply, Halt> {
    let Some(piece) = copying.plan.piece(copying.done)? else { return Err(state("向きの変換の読み").into()) };
    if failed(result) {
        freed(ctx, copying.block)?;
        return Ok(Reply::Return(result));
    }
    if let Err(halt) = turned_out(ctx, copying, piece) {
        freed(ctx, copying.block)?;
        return Err(halt);
    }
    next(ctx, Copying { done: copying.plan.after(copying.done, piece), ..copying })
}

/// 読んだ `piece` を向きを変えて呼んだ側の置き場へ写す。
///
/// # 契約
/// - 拒む: 置き場を読み書きできなければ access violation
/// - 後: 矩形の画素だけが変わる @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Copying, Piece) -> Result<(), Halt>)]
fn turned_out(ctx: &mut Ctx<'_, '_, Windowscodecs>, copying: Copying, piece: Piece) -> Result<(), Halt> {
    let Copying { plan, out, stride, block, done, .. } = copying;
    let Plan { turn, format, .. } = plan;
    let Size { width, height } = piece.rect.size;
    let row = super::source::row_len(format, width)?;
    if plan.way == Way::InPlace {
        if !turn.across() {
            return Ok(());
        }
        let at = out.wrapping_add(stride.wrapping_mul(plan.lands(done, 1)));
        let line = super::objects::read_many(ctx, Va::new(at), row)?;
        let mirrored = turn.pixels(format, Size { width, height: 1 }, &line);
        // 行はバイトごとに書く (1 画素が 1 バイトより小さい形式の端数のビットは 0 になる)。
        return write(ctx, Va::new(at), &mirrored);
    }
    let mut packed = Vec::new();
    for y in 0..height {
        packed.extend(super::objects::read_many(ctx, Va::new(block.wrapping_add(piece.stride.wrapping_mul(y))), row)?);
    }
    let turned = turn.pixels(format, piece.rect.size, &packed);
    // 回した後は、幅が読んだ行の数、高さが読んだ幅。
    let wide = height;
    if wide == 0 {
        return Ok(());
    }
    let x = plan.lands(done, height);
    for (line, y) in turned.chunks(super::source::row_len(format, wide)?.max(1)).zip(0_u32..) {
        put(ctx, format, out.wrapping_add(stride.wrapping_mul(y)), (x, wide), line)?;
    }
    Ok(())
}

/// 詰めた行 `line` の `width` 画素を、番地 `at` の行の `x` 番目の画素から書く。ほかの画素のビットは変えない。
///
/// # 契約
/// - 拒む: 読み書きできなければ access violation
/// - 後: 矩形の画素だけが変わる @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Format, u32, (u32, u32), &[u8]) -> Result<(), Halt>)]
fn put(ctx: &mut Ctx<'_, '_, Windowscodecs>, format: Format, at: u32, (x, width): (u32, u32), line: &[u8]) -> Result<(), Halt> {
    // 画素の始まりのバイトから、終わりの画素を含むバイトまで。
    let bits = u64::from(format.bits());
    let first = u64::from(x).wrapping_mul(bits);
    let skip = u32::try_from(first / 8).map_err(|_| Refusal::ValueOverflow)?;
    let inner = u32::try_from((first % 8).checked_div(bits).ok_or(state("画素の幅"))?).map_err(|_| Refusal::ValueOverflow)?;
    let at = at.wrapping_add(skip);
    let end = super::source::row_len(format, inner.saturating_add(width))?;
    let mut target = super::objects::read_many(ctx, Va::new(at), end)?;
    sake_image::paste_row(format, line, sake_image::Columns { x: inner, width }, &mut target).ok_or(state("向きを変えた行"))?;
    write(ctx, Va::new(at), &target)
}

/// ゲストの作った源の上の物なら、消すときに参照を返すポインタを返す順に。
///
/// # 契約
/// - 後: 持つ参照の数だけ並ぶ @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake::guests wicturned::the_default_host_matches_windows)
///
/// 篩型で絞らない: 物はどれでも (写すだけ)
pub(super) fn held(object: &Object) -> Vec<u32> {
    let one = match object {
        Object::GuestDirect(direct) | Object::GuestDirectScaler(direct) => return direct.held().to_vec(),
        Object::GuestScaler(scaled) => return scale::held(scaled),
        Object::GuestClipper(clipper) => Some((clipper.source, 1)),
        Object::GuestTurner(turner) => Some((turner.source, 1)),
        Object::Bitmap(bitmap) => bitmap.guest().map(|source| (source, 1)),
        Object::GuestBitmap(lazy) => Some((lazy.source, 1)),
        Object::Converter(converter) => converter.outside(),
        Object::Factory | Object::Palette(_) | Object::Lock(_) | Object::Clipper(_) | Object::Turner(_) | Object::Scaler(_) | Object::Stream(_) | Object::Decoder(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) => None,
    };
    one.into_iter().flat_map(|(source, count)| vec![source; count]).collect()
}
