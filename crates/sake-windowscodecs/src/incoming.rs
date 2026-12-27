//! ゲームの作った流れ (IStream) からのデコーダー作り。
//!
//! 次に呼ぶ方法は [`sake_windowscodecs_core::incoming`] が決め、ここは流れを呼んで答えを渡す。呼び出しを待つ間の状態は番号で
//! DLL の状態に持つので、どこで保存しても続きから動く。

mod bmp;
pub(super) mod copy;
pub(super) mod gif;
mod jpg;
mod pulled;

use sake::win::args::ComObject;
use std::rc::Rc;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::companions::Deed;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::state;
use sake_image::{File, Unread};
use sake_save::Save;
use sake_windowscodecs_core::incoming::bitmap::Bitmap;
use sake_windowscodecs_core::incoming::gif::Found;
use sake_windowscodecs_core::incoming::gif::animation::Animation;
use sake_windowscodecs_core::incoming::jpeg::Jpeg;
use sake_windowscodecs_core::incoming::markers::{Marked, Markers};
use sake_windowscodecs_core::incoming::scan::Stream;
use sake_windowscodecs_core::incoming::metadata::{Reading, Taken};
use sake_windowscodecs_core::incoming::onload::{Within, Walk, Walked};
use sake_windowscodecs_core::incoming::{Answer, Ask, Next, Opened, Opening};

use super::Windowscodecs;
use super::cases::WindowscodecsCase;
use super::loads;
use super::decoder::{self, faulted};
use super::hresult::code;
use sake_windowscodecs_core::refusal::Refusal;
use super::objects::{Halt, Object, hand_out};

/// 呼ばれた関数。
const API: &str = "IWICImagingFactory::CreateDecoderFromStream";
/// IStream の仮想関数の表の番号。
const QUERY_INTERFACE: u32 = 0;
/// IUnknown の AddRef。
const ADD_REF: u32 = 1;
/// IUnknown の Release。
const RELEASE: u32 = 2;
/// ISequentialStream の Read。
const READ: u32 = 3;
/// IStream の Seek。
const SEEK: u32 = 5;
/// IStream の Stat。
const STAT: u32 = 12;
/// STATSTG の大きさ。
const STATSTG: usize = 72;
/// STATFLAG_NONAME。
const NO_NAME: u32 = 1;

/// 呼んだ方法の答えの受け取り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Waiting {
    /// HRESULT だけ。
    #[save(1)]
    Plain,
    /// Seek の書いた位置。
    #[save(2)]
    Here,
    /// Stat の書いた STATSTG。
    #[save(3)]
    Stat,
    /// Read の書いたブロックと読んだ数。
    #[save(4)]
    Read {
        /// ヒープのブロック。
        #[save(1)]
        block: u32,
        /// 頼んだ大きさ。
        #[save(2)]
        len: u32,
    },
}

/// デコーダーを作る途中。
#[derive(Clone, Debug, Save)]
pub(super) struct Making {
    /// 呼び順の状態。
    #[save(1)]
    opening: Opening,
    /// 流れ。
    #[save(2)]
    stream: u32,
    /// 出力先。
    #[save(3)]
    out: Va,
    /// 待っている答えの形。
    #[save(4)]
    waiting: Waiting,
    /// WICDecodeMetadataCacheOnLoad か。
    #[save(5, absent = false)]
    on_load: bool,
    /// 見出しを読んだ後、塊をたどっているところ。
    #[save(6, absent = None)]
    walking: Option<Walking>,
    /// JPEG の見出しを読んだ後、塊の読み手が項目を読んでいるところ。
    #[save(7, absent = None)]
    marking: Option<Markers>,
}

/// 見出しを読み終えて、塊をたどる途中。
#[derive(Clone, Debug, Save)]
struct Walking {
    /// 呼び順の状態。
    #[save(1)]
    walk: Walk,
    /// 読んだ見出しの終わりの所。
    #[save(2)]
    head: Head,
    /// たどり終えて、メタデータを読んでいるところ。
    #[save(3, absent = None)]
    reading: Option<Reading>,
}

/// 読み終えた見出し。
#[derive(Clone, Debug, Save)]
struct Head {
    /// 呼ばれたときの流れの位置。
    #[save(1)]
    base: u64,
    /// 初めの画素の塊の位置。
    #[save(2)]
    at: u64,
    /// その中身の長さ。
    #[save(3)]
    len: u32,
    /// 画素の塊の名前で終わる、ファイルの頭。
    #[save(4)]
    data: Vec<u8>,
    /// 流れの大きさ。
    #[save(5)]
    size: u64,
}

/// ゲームの流れ `stream` のデコーダーを作り始め、出力先 `out` へ書く。`on_load` は WICDecodeMetadataCacheOnLoad。
///
/// # 契約
/// - 拒む: 名乗りの大きさが測っていない場合は `UnmeasuredSniff`、流れの表を読めなければ access violation の答え
/// - 後: 流れの方法の呼び出し @test(sake::guests wicincoming::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
pub(super) fn begin(ctx: &mut Ctx<'_, '_, Windowscodecs>, stream: u32, out: Va, on_load: bool) -> Result<Reply, Halt> {
    let sniff = ctx.dll().sniffing.sniffed().ok_or(unsupported(API, WindowscodecsCase::UnmeasuredSniff))?;
    let (opening, ask) = Opening::new(sniff);
    let ticket = ctx.dll().next_opening;
    ctx.dll_mut().next_opening = ticket.checked_add(1).ok_or(End::Limit(kome::Resource::Objects))?;
    asked(ctx, ticket, Making { opening, stream, out, waiting: Waiting::Plain, on_load, walking: None, marking: None }, ask)
}

/// 流れの次の方法 `ask` を呼ぶ。
///
/// # 契約
/// - 拒む: [`prepared`] の拒むもの
/// - 後: 方法の呼び出し @test(sake::guests wicincoming::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 置き場を取った後で断る
fn asked(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, mut making: Making, ask: Ask) -> Result<Reply, Halt> {
    let (target, args, waiting) = prepared(ctx, making.stream, ask)?;
    making.waiting = waiting;
    ctx.dll_mut().openings.insert(ticket, making);
    Ok(sake::win::leaf::call(ctx, target, args, &super::Next::Opening(ticket)))
}

/// 流れ `stream` の方法 `ask` の呼び先と引数と、答えの受け取り方。
///
/// # 契約
/// - 拒む: 流れの表を読めなければ access violation の答え、置き場が取れなければ E_OUTOFMEMORY
/// - 後: 呼び先と引数 @test(sake::guests wicincoming::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 置き場を取った後で断る
fn prepared(ctx: &mut Ctx<'_, '_, Windowscodecs>, stream: u32, ask: Ask) -> Result<(u32, Vec<Arg>, Waiting), Halt> {
    let (slot, args, waiting) = match ask {
        Ask::Query { iid } => (QUERY_INTERFACE, vec![Arg::Block(iid.to_vec()), Arg::Block(vec![0; 4])], Waiting::Plain),
        Ask::AddRef => (ADD_REF, Vec::new(), Waiting::Plain),
        Ask::Release => (RELEASE, Vec::new(), Waiting::Plain),
        Ask::Here => (SEEK, vec![Arg::Value(0), Arg::Value(0), Arg::Value(1), Arg::Block(vec![0; 8])], Waiting::Here),
        Ask::Back { at } => (SEEK, sought(at, Arg::Value(0))?, Waiting::Plain),
        Ask::Go { at } => (SEEK, sought(at, Arg::Block(vec![0; 8]))?, Waiting::Plain),
        Ask::Read { len } => {
            let block = ctx.heap_alloc_zeroed(len)?.ok_or(Refusal::OutOfMemory)?;
            (READ, vec![Arg::Value(block), Arg::Value(len), Arg::Block(vec![0; 4])], Waiting::Read { block, len })
        }
        Ask::Stat => (STAT, vec![Arg::Block(vec![0; STATSTG]), Arg::Value(NO_NAME)], Waiting::Stat),
    };
    let target = ctx.method_at(ComObject(stream), slot)?.map_err(Halt::Answer)?;
    let args = core::iter::once(Arg::Value(stream)).chain(args).collect();
    Ok((target, args, waiting))
}

/// Seek(`at`, STREAM_SEEK_SET, `out`) の引数。
///
/// # 契約
/// - 拒む: 無い (`Result` は語に分ける失敗だけ)
/// - 後: 下の語、上の語、起点、受け取り先 @test(sake::guests wicincoming::the_default_host_matches_windows)
fn sought(at: u64, out: Arg) -> Result<Vec<Arg>, End> {
    let [a, b, c, d, e, f, g, h] = at.to_le_bytes();
    Ok(vec![Arg::Value(u32::from_le_bytes([a, b, c, d])), Arg::Value(u32::from_le_bytes([e, f, g, h])), Arg::Value(0), out])
}

/// 流れの方法が `result` を返した後。
///
/// # 契約
/// - 拒む: 知らない番号は `End`。流れが知らないインターフェイスに答えれば `AcceptedInterface`
/// - 後: 次の呼び出しか、作ったデコーダーを書いた答え @test(sake::guests wicincoming::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    let mut making = ctx.dll_mut().openings.remove(&ticket).ok_or(state("作り途中のデコーダー"))?;
    let answer = answered(ctx, making.waiting, result, contents)?;
    if let Some(markers) = making.marking.take() {
        return marked(ctx, ticket, making, markers, &answer);
    }
    if let Some(mut walking) = making.walking.take() {
        let taken = match walking.reading.as_mut() {
            Some(reading) => reading.step(&answer),
            None => match walking.walk.step(&answer) {
                Walked::Ask(ask) => Taken::Ask(ask),
                Walked::Done => {
                    // 色の種類は IHDR の中身の 10 バイト目。
                    let colour = *walking.head.data.get(25).ok_or(state("一度読めた PNG の見出し"))?;
                    let (reading, taken) = Reading::new(walking.walk.blocks().to_vec(), colour);
                    walking.reading = Some(reading);
                    taken
                }
                Walked::Unmeasured => Taken::Unmeasured,
            },
        };
        return match taken {
            Taken::Ask(ask) => {
                making.walking = Some(walking);
                asked(ctx, ticket, making, ask)
            }
            Taken::Done => {
                let names = walking.walk.blocks().iter().map(|block| block.name);
                let sniffing = ctx.dll().sniffing.listed(names);
                ctx.dll_mut().sniffing = sniffing;
                made(ctx, &making, walking.head)
            }
            Taken::Failed(result) => given_up(ctx, ticket, making, result),
            Taken::Unmeasured => Err(unsupported(API, WindowscodecsCase::UnmeasuredFile).into()),
        };
    }
    let next = making.opening.step(&answer);
    // GIF の名乗りで読み手ができる。読めないファイルでも同じ。
    if making.opening.made_gif_reader() {
        let sniffing = ctx.dll().sniffing.read();
        ctx.dll_mut().sniffing = sniffing;
    }
    match next {
        Next::Ask(ask) => asked(ctx, ticket, making, ask),
        Next::Opened(opened) => finished(ctx, ticket, making, &opened),
        Next::Bitmap(found) => bitmapped(ctx, ticket, making, found),
        Next::Jpeg(found) => photographed(ctx, ticket, making, found),
        Next::Gif { base, found } => animated(ctx, ticket, making, base, found),
        Next::Refused(refused) => {
            decoder::searched(ctx)?;
            Ok(Reply::Return(refused))
        }
        Next::Accepted => Err(unsupported(API, WindowscodecsCase::AcceptedInterface).into()),
        Next::Unmeasured => Err(unsupported(API, WindowscodecsCase::UnmeasuredFile).into()),
    }
}

/// 方法の答え。
///
/// # 契約
/// - 拒む: 渡した場所が無ければ `End`、置き場を読めなければ access violation の答え
/// - 後: 読みは読んだ数だけのバイトで、置き場は返す @test(sake::guests wicincoming::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読んだ後で置き場を返せずに止まる
fn answered(ctx: &mut Ctx<'_, '_, Windowscodecs>, waiting: Waiting, result: u32, contents: &[Vec<u8>]) -> Result<Answer, Halt> {
    let first = || contents.first().ok_or(state("流れに渡した場所"));
    let quad = |bytes: &[u8], at: usize| bytes.get(at..).and_then(<[u8]>::first_chunk).map(|word| u64::from_le_bytes(*word)).ok_or(state("流れに渡した場所"));
    let mut answer = Answer { result, value: 0, bytes: Vec::new() };
    match waiting {
        Waiting::Plain => {}
        Waiting::Here => answer.value = quad(first()?, 0)?,
        Waiting::Stat => answer.value = quad(first()?, 8)?,
        Waiting::Read { block, len } => {
            let done = first()?.first_chunk().map(|word| u32::from_le_bytes(*word)).ok_or(state("流れに渡した場所"))?;
            let count = usize::try_from(done.min(len)).map_err(|_| state("流れから読んだ数"))?;
            answer.bytes = ctx.read_vec_or_raise(Va::new(block), count)?.map_err(Halt::Answer)?;
            if !ctx.heap_free(block) {
                return Err(state("流れの読みの置き場").into());
            }
        }
    }
    Ok(answer)
}

/// 見出しを読み終えた後。読めるファイルなら、OnLoad は塊をたどってから、ほかはすぐデコーダーを書く。読めなければ流れを返して
/// 断る。
///
/// # 契約
/// - 拒む: 途中までの塊しか無いファイルと、読み方を測っていない作りは `UnmeasuredFile`
/// - 後: 次の呼び出しか、デコーダーを書いて S_OK か、流れを返してから断り @test(sake::guests wicincoming::the_default_host_matches_windows) @test(sake::guests wiconload::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
fn finished(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, mut making: Making, opened: &Opened) -> Result<Reply, Halt> {
    let data = opened.file().ok_or(unsupported(API, WindowscodecsCase::UnmeasuredFile))?;
    match File::head_of_png(&data) {
        Ok(_) => {}
        Err(Unread::Fault(fault)) => return given_up(ctx, ticket, making, code(faulted(fault))),
        Err(Unread::Unmeasured) => return Err(unsupported(API, WindowscodecsCase::UnmeasuredFile).into()),
    }
    let [a, b, c, d, ..] = opened.pixels;
    let head = Head { base: opened.base, at: opened.at, len: u32::from_be_bytes([a, b, c, d]), size: opened.size, data };
    if !making.on_load {
        return made(ctx, &making, head);
    }
    let color = opened.chunks.iter().find(|chunk| chunk.header.ends_with(b"iCCP"));
    let (walk, ask) = Walk::new(Within { base: opened.base, size: opened.size }, color);
    making.walking = Some(Walking { walk, head, reading: None });
    asked(ctx, ticket, making, ask)
}

/// BMP の見出しを読み終えた後。読めるファイルならデコーダーを書き、読めなければ流れを返して断る。
///
/// WICDecodeMetadataCacheOnLoad でも呼び順と次の名乗りの大きさは変わらない (実機で測った)。
///
/// # 契約
/// - 拒む: 読み方を測っていない作りは `UnmeasuredFile`
/// - 後: デコーダーを書いて S_OK か、流れを返してから断り @test(sake::guests wicstreambmp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
fn bitmapped(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, making: Making, found: Bitmap) -> Result<Reply, Halt> {
    let file = match File::head_of_bmp(&found.bytes, found.size) {
        Ok(file) => file,
        Err(Unread::Fault(fault)) => return given_up(ctx, ticket, making, code(faulted(fault))),
        Err(Unread::Unmeasured) => return Err(unsupported(API, WindowscodecsCase::UnmeasuredFile).into()),
    };
    decoder::searched(ctx)?;
    let decoding = decoder::of_stream(ctx, making.stream, (found.base, None, None), Rc::from(found.bytes), file)?;
    hand_out(ctx, Object::Decoder(Box::new(decoding)), making.out)?;
    Ok(Reply::Return(S_OK))
}

/// GIF を最初の絵まで読み終えた後。画素は写すときに読む。
///
/// # 契約
/// - 拒む: OnLoad の呼び順と、読めない作りは `UnmeasuredFile`
/// - 後: デコーダーを書いて S_OK か、流れを返してから断り @test(sake::guests wicstreamgif::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
fn animated(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, making: Making, base: u64, found: Found) -> Result<Reply, Halt> {
    if making.on_load {
        return Err(unsupported(API, WindowscodecsCase::UnmeasuredFile).into());
    }
    let animation = Animation::new(found);
    let head = animation.outline();
    let file = match File::read(&head) {
        Ok(file) => file,
        Err(Unread::Fault(fault)) => return given_up(ctx, ticket, making, code(faulted(fault))),
        Err(Unread::Unmeasured) => return Err(unsupported(API, WindowscodecsCase::UnmeasuredFile).into()),
    };
    decoder::searched(ctx)?;
    loads::automation(ctx, Deed::ImagingGif)?;
    let mut decoding = decoder::of_stream(ctx, making.stream, (base, None, None), Rc::from(head), file)?;
    decoding.animation = Some(animation);
    hand_out(ctx, Object::Decoder(Box::new(decoding)), making.out)?;
    Ok(Reply::Return(S_OK))
}

/// JPEG の見出しを読み終えた後。OnLoad は塊の読み手の呼び順をたどってから、ほかはすぐデコーダーを書く。
///
/// # 契約
/// - 拒む: 読み順を測っていない塊の並びの OnLoad は `UnmeasuredFile`
/// - 後: 次の呼び出しか、[`pictured`] の答え @test(sake::guests wicstreamjpg::the_default_host_matches_windows) @test(sake::guests wicjpgload::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
fn photographed(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, mut making: Making, found: Jpeg) -> Result<Reply, Halt> {
    if !making.on_load {
        return pictured(ctx, ticket, making, found);
    }
    let (markers, ask) = Markers::new(&found).ok_or(unsupported(API, WindowscodecsCase::UnmeasuredFile))?;
    making.marking = Some(markers);
    asked(ctx, ticket, making, ask)
}

/// 塊の読み手の呼び出しの答えを受けた後。
///
/// # 契約
/// - 拒む: 読み順を測っていない答えは `UnmeasuredFile`
/// - 後: 次の呼び出しか、デコーダーを書いて S_OK か、流れを返してから断り @test(sake::guests wicjpgload::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
fn marked(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, mut making: Making, mut markers: Markers, answer: &Answer) -> Result<Reply, Halt> {
    let next = markers.step(answer);
    if markers.made_readers() {
        let sniffing = ctx.dll().sniffing.read();
        ctx.dll_mut().sniffing = sniffing;
    }
    match next {
        Marked::Ask(ask) => {
            making.marking = Some(markers);
            asked(ctx, ticket, making, ask)
        }
        Marked::Done => pictured(ctx, ticket, making, markers.found()),
        Marked::Failed(result) => given_up(ctx, ticket, making, result),
        Marked::Unmeasured => Err(unsupported(API, WindowscodecsCase::UnmeasuredFile).into()),
    }
}

/// JPEG のデコーダーを書く。読めなければ流れを返して断る。
///
/// # 契約
/// - 拒む: 読み方を測っていない作りは `UnmeasuredFile`
/// - 後: デコーダーを書いて S_OK か、流れを返してから断り @test(sake::guests wicstreamjpg::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
fn pictured(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, making: Making, found: Jpeg) -> Result<Reply, Halt> {
    let file = match File::read(&found.bytes) {
        Ok(file) => file,
        Err(Unread::Fault(fault)) => return given_up(ctx, ticket, making, code(faulted(fault))),
        Err(Unread::Unmeasured) => return Err(unsupported(API, WindowscodecsCase::UnmeasuredFile).into()),
    };
    decoder::searched(ctx)?;
    let stream = Stream::new(found.bytes.clone(), found.size);
    let decoding = decoder::of_stream(ctx, making.stream, (found.base, None, Some(stream)), Rc::from(found.bytes), file)?;
    hand_out(ctx, Object::Decoder(Box::new(decoding)), making.out)?;
    Ok(Reply::Return(S_OK))
}

/// 流れを返してから `result` で断る。
///
/// # 契約
/// - 後: 始まりへ戻す呼び出し @test(sake::guests wiconload::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 置き場を取った後で断る
fn given_up(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, mut making: Making, result: u32) -> Result<Reply, Halt> {
    match making.opening.give_up(result) {
        Next::Ask(ask) => asked(ctx, ticket, making, ask),
        Next::Opened(_) | Next::Bitmap(_) | Next::Jpeg(_) | Next::Gif { .. } | Next::Refused(_) | Next::Accepted | Next::Unmeasured => Err(state("断りの呼び順").into()),
    }
}

/// 読み終えた見出しのデコーダーを出力先に書く。
///
/// # 契約
/// - 拒む: 出力先に書けなければ [`hand_out`] と同じ
/// - 後: 出力先に新しいデコーダーと S_OK @test(sake::guests wicincoming::the_default_host_matches_windows) @test(sake::guests wiconload::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
fn made(ctx: &mut Ctx<'_, '_, Windowscodecs>, making: &Making, head: Head) -> Result<Reply, Halt> {
    let file = File::head_of_png(&head.data).map_err(|_| state("一度読めた PNG の見出し"))?;
    decoder::searched(ctx)?;
    let idat = copy::Idat::new(head.at, head.len, head.size);
    let decoding = decoder::of_stream(ctx, making.stream, (head.base, Some(idat), None), Rc::from(head.data), file)?;
    hand_out(ctx, Object::Decoder(Box::new(decoding)), making.out)?;
    Ok(Reply::Return(S_OK))
}
