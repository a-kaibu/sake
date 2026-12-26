//! ゲームの流れの PNG の絵の画素の写し。
//!
//! 流れを読む順は [`sake_windowscodecs_core::incoming::pixels`] が決め、ここは行が揃うまで流れを呼んで、揃った行を写す。
//! 呼び出しを待つ間の状態は番号で DLL の状態に持つので、どこで保存しても続きから動く。展開した数と絵は保存せず、読んだ中身から
//! 作り直す。

use sake_windowscodecs_core::grid::lines;
use std::rc::Rc;

use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::com::S_OK;
use sake::win::state;
use sake_image::{Container, Partial, Picture, Rect, Tally};
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_windowscodecs_core::incoming::Ask;
use sake_windowscodecs_core::incoming::lines::Lines;
use sake_windowscodecs_core::incoming::pixels::{First, Fetched, Fetching};

use super::pulled::{self, Pull};
use super::{Waiting, answered, bmp, jpg, prepared};
use crate::Windowscodecs;
use crate::cases::WindowscodecsCase;
use crate::flow::Tap;
use crate::objects::{Face, Facts, Halt, Object, given};
use crate::source::{self, Buffer};
use crate::frame;

/// 呼ばれた関数。
const API: &str = "IWICBitmapSource::CopyPixels";

/// ゲームの流れのデコーダーの、画素の読み具合。
#[derive(Clone, Debug, Save)]
pub(crate) struct Idat {
    /// 初めの画素の塊の位置。
    #[save(1)]
    at: u64,
    /// その中身の長さ。
    #[save(2)]
    len: u32,
    /// 読み足している途中。まだ読んでいないか、初めから読み直すなら `None`。
    #[save(3)]
    fetching: Option<Fetching>,
    /// 次に読み直さずに写せる行。
    #[save(4)]
    next: u32,
    /// 読んだ中身から出せるバイト数。
    #[save(skip = Tally::default())]
    tally: Tally,
    /// 読んだ中身の絵と、作ったときの中身の長さ。
    #[save(skip = None)]
    picture: Option<(usize, Rc<Picture>)>,
    /// 流れの大きさ。塊の中身はここまで。
    #[save(5, absent = u64::MAX)]
    size: u64,
}

impl Idat {
    /// 位置 `at` の、中身が `len` バイトの画素の塊から読むデコーダーの、まだ何も読んでいない状態。
    ///
    /// # 契約
    /// - 後: 何も読んでいない @test(sake::guests wicpixels::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    pub(crate) fn new(at: u64, len: u32, size: u64) -> Idat {
        Idat { at, len, fetching: None, next: 0, tally: Tally::default(), picture: None, size }
    }

    /// 読んだ中身を捨てて、次は初めから読む。
    ///
    /// # 契約
    /// - 後: [`Idat::new`] と同じ @test(sake::guests wicpixels::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 状態はどれでも
    fn restart(&mut self) {
        *self = Idat::new(self.at, self.len, self.size);
    }
}

/// 流れを呼んでいる途中の写し。
#[derive(Clone, Debug, Save)]
pub(crate) struct Copying {
    /// 絵。
    #[save(1)]
    pub(super) this: u32,
    /// 流れ。
    #[save(2)]
    pub(super) stream: u32,
    /// 写す矩形の左。
    #[save(3)]
    pub(super) x: u32,
    /// 上。
    #[save(4)]
    pub(super) y: u32,
    /// 幅。
    #[save(5)]
    pub(super) width: u32,
    /// 高さ。
    #[save(6)]
    pub(super) height: u32,
    /// 置き場の行の幅。
    #[save(7)]
    pub(super) stride: u32,
    /// 置き場。
    #[save(8)]
    pub(super) out: Va,
    /// 待っている答えの形。
    #[save(9)]
    pub(super) waiting: Waiting,
    /// BMP の行を読む途中。
    #[save(10, absent = None)]
    pub(super) lines: Option<Lines>,
    /// 上に重ねた大きさの変換か向きの変換の写しなら、集めている源の行。`this` は源の絵。
    #[save(11, absent = None)]
    pub(super) pull: Option<Pull>,
}

impl Copying {
    /// 写す矩形。
    pub(super) const fn rect(&self) -> Rect {
        Rect { x: self.x, y: self.y, size: sake_image::Size { width: self.width, height: self.height } }
    }
}

/// `this` がゲームの流れのデコーダーの絵なら、CopyPixels を始める。
///
/// # 契約
/// - 拒む: 引数の違いは [`source::asked`] の答え、画素の塊の位置を持たない古い保存のデコーダーは `ForeignStream`
/// - 後: 流れの呼び出しか、画素を書いた答え。他の物なら `None` @test(sake::guests wicpixels::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (拒む)
pub(crate) fn started(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, rect: Va, buffer: Buffer, out: Va) -> Result<Option<Reply>, Halt> {
    if let Some(source) = pulled::over(ctx, this) {
        return pulled::started(ctx, (this, source), rect, buffer, out).map(Some);
    }
    let Some(Face::Frame(_)) = ctx.dll().objects.face_at(this) else { return Ok(None) };
    let Some(Object::Decoder(decoding)) = ctx.dll().objects.kind_ref(this) else { return Ok(None) };
    let Tap::Guest(stream) = decoding.tap else { return Ok(None) };
    let Facts { size, .. } = source::facts(ctx, API, this)?;
    given(out)?;
    let words = source::words_at(ctx, rect, size)?;
    let Some(rect) = source::asked(ctx, API, this, words, buffer)? else { return Ok(Some(Reply::Return(S_OK))) };
    let decoding = frame::settle(ctx, API, this)?;
    let roomy = decoding.roomy;
    decoding.roomy = true;
    let bitmap = decoding.file.container == Container::Bmp;
    let photo = decoding.file.container == Container::Jpeg;
    if !bitmap && !photo {
        let idat = decoding.idat.as_mut().ok_or(unsupported(API, WindowscodecsCase::ForeignStream))?;
        if rect.y < idat.next {
            idat.restart();
        }
    }
    if !roomy && ctx.dll_mut().rooms.take() {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    let copying = Copying { this, stream, x: rect.x, y: rect.y, width: rect.size.width, height: rect.size.height, stride: buffer.stride, out, waiting: Waiting::Plain, lines: None, pull: None };
    let ticket = ticketed(ctx)?;
    if bitmap {
        return bmp::started(ctx, ticket, copying).map(Some);
    }
    if photo {
        return jpg::started(ctx, ticket, copying).map(Some);
    }
    advanced(ctx, ticket, copying).map(Some)
}

/// 呼び出しを待つ写しの番号を取る。
///
/// # 契約
/// - 拒む: 番号があふれれば `Limit`
/// - 後: まだ使っていない番号 @test(sake::guests wicpixels::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 状態はどれでも
pub(super) fn ticketed(ctx: &mut Ctx<'_, '_, Windowscodecs>) -> Result<u32, Halt> {
    let ticket = ctx.dll().next_opening;
    ctx.dll_mut().next_opening = ticket.checked_add(1).ok_or(sake::end::End::Limit(kome::Resource::Objects))?;
    Ok(ticket)
}

/// 流れの方法が `result` を返した後。
///
/// # 契約
/// - 拒む: 知らない番号は `End`。測っていない答えは `UnmeasuredFile`
/// - 後: 次の呼び出しか、画素を書いた答え @test(sake::guests wicpixels::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
///
/// 篩型で絞らない: 答えはどの値でも (流れの答えはゲームが決める)
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    let mut copying = ctx.dll_mut().copies.remove(&ticket).ok_or(state("画素を写す途中"))?;
    let answer = answered(ctx, copying.waiting, result, contents)?;
    if let Some(lines) = copying.lines.take() {
        return bmp::returned(ctx, ticket, copying, lines, &answer);
    }
    if frame::framed(ctx, API, copying.this)?.0.file.container == Container::Jpeg {
        return jpg::returned(ctx, ticket, copying, &answer);
    }
    let idat = idat_of(ctx, copying.this)?;
    let fetching = idat.fetching.as_mut().ok_or(state("画素を読み足す途中"))?;
    let step = fetching.step(&answer);
    // 途中で切れたファイルは、届いた分で行が揃うときだけを測っている。
    if step == Fetched::Cut && reached(ctx, &copying)? {
        return written(ctx, &copying, true);
    }
    let idat = idat_of(ctx, copying.this)?;
    match step {
        Fetched::Ask(ask) => asked(ctx, ticket, copying, ask),
        Fetched::Grown => advanced(ctx, ticket, copying),
        Fetched::Failed { result, first: true } => {
            idat.restart();
            Ok(Reply::Return(result))
        }
        // 後の失敗は、揃った行だけを書いて S_OK。前の写しで読んだ所からの失敗と、組み込んだ絵の失敗は測っていない。
        Fetched::Failed { first: false, .. } if idat.next == 0 => written(ctx, &copying, false),
        Fetched::Failed { first: false, .. } | Fetched::Cut | Fetched::Ended | Fetched::Unmeasured => Err(unsupported(API, WindowscodecsCase::UnmeasuredFile).into()),
    }
}

/// `this` の絵のデコーダーの見出しと、画素の読み具合。
///
/// # 契約
/// - 拒む: デコーダーが無くなっていれば `End`
/// - 後: 見出しと、読み具合の貸し出し @test(sake::guests wicpixels::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
fn headed<'c>(ctx: &'c mut Ctx<'_, '_, Windowscodecs>, this: u32) -> Result<(Rc<[u8]>, &'c mut Idat), Halt> {
    let head = Rc::clone(&frame::framed(ctx, API, this)?.0.data);
    Ok((head, idat_of(ctx, this)?))
}

/// `this` の絵のデコーダーの、画素の読み具合。
///
/// # 契約
/// - 拒む: デコーダーが無くなっていれば `End`
/// - 後: 読み具合を貸す @test(sake::guests wicpixels::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
fn idat_of<'c>(ctx: &'c mut Ctx<'_, '_, Windowscodecs>, this: u32) -> Result<&'c mut Idat, Halt> {
    Ok(frame::settle(ctx, API, this)?.idat.as_mut().ok_or(state("画素の読み具合"))?)
}

/// 読み足した画素の流れ。読み始める前は空。
///
/// # 契約
/// - 後: 読んだ中身 @test(sake::guests wicpixels::the_default_host_matches_windows)
///
/// 篩型で絞らない: 状態はどれでも
fn fetched(fetching: Option<&Fetching>) -> &[u8] {
    fetching.map(Fetching::pixels).absent(Absent::Unset, &[])
}

/// 読み足した中身で、写しの下の端までの行が展開できるか。
///
/// # 契約
/// - 後: 展開できるバイト数が要る数に届けば真 @test(sake::guests wicpixels::the_default_host_matches_windows) @test(sake::guests wiconload::the_default_host_matches_windows)
/// - 変える: idat の展開の数え
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 中身はどのバイト列でも
fn reached(ctx: &mut Ctx<'_, '_, Windowscodecs>, copying: &Copying) -> Result<bool, Halt> {
    let (head, idat) = headed(ctx, copying.this)?;
    let pixels = fetched(idat.fetching.as_ref());
    let below = lines(copying.rect()).end;
    let needed = Partial { head: &head, pixels }.needed(below).map_err(|_| state("一度読めた PNG の見出し"))?;
    Ok(idat.tally.reach(pixels).is_some_and(|reached| reached >= needed.bytes))
}

/// 求める行が揃っていれば写し、足りなければ読み足す。
///
/// # 契約
/// - 拒む: 展開できない中身は `UnmeasuredFile`
/// - 後: 流れの呼び出しか、画素を書いた答え @test(sake::guests wicpixels::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: 写しはどれでも
fn advanced(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, copying: Copying) -> Result<Reply, Halt> {
    if reached(ctx, &copying)? {
        return written(ctx, &copying, true);
    }
    let idat = idat_of(ctx, copying.this)?;
    if let Some(fetching) = idat.fetching.as_mut() {
        let ask = fetching.more();
        return asked(ctx, ticket, copying, ask);
    }
    let (fetching, ask) = Fetching::new(First { at: idat.at, len: idat.len }, idat.size);
    idat.fetching = Some(fetching);
    asked(ctx, ticket, copying, ask)
}

/// 流れの次の方法 `ask` を呼ぶ。
///
/// # 契約
/// - 拒む: [`prepared`] の拒むもの
/// - 後: 方法の呼び出し @test(sake::guests wicpixels::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 置き場を取った後で断る
///
/// 篩型で絞らない: 呼び出しはどれでも
pub(super) fn asked(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, mut copying: Copying, ask: Ask) -> Result<Reply, Halt> {
    let (target, args, waiting) = prepared(ctx, copying.stream, ask)?;
    copying.waiting = waiting;
    ctx.dll_mut().copies.insert(ticket, copying);
    Ok(sake::win::leaf::call(ctx, target, args, &crate::Next::Copying(ticket)))
}

/// 読んだ中身の絵から、写しの矩形を置き場へ書いて S_OK。`whole` でなければ流れの失敗で止まった写しで、次は初めから読む。
///
/// # 契約
/// - 拒む: 画素の壊れた絵は `UnmeasuredFile`、失敗で止まった組み込んだ絵も同じ
/// - 後: 流れが届く行は絵の画素、届かない行は 0 @test(sake::guests wicpixels::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: 写しはどれでも
fn written(ctx: &mut Ctx<'_, '_, Windowscodecs>, copying: &Copying, whole: bool) -> Result<Reply, Halt> {
    let (head, idat) = headed(ctx, copying.this)?;
    let pixels = fetched(idat.fetching.as_ref());
    let read = Partial { head: &head, pixels };
    if !whole && read.needed(0).map_err(|_| state("一度読めた PNG の見出し"))?.woven {
        return Err(unsupported(API, WindowscodecsCase::UnmeasuredFile).into());
    }
    let length = pixels.len();
    let picture = match &idat.picture {
        Some((made, picture)) if *made == length => Rc::clone(picture),
        Some(_) | None => {
            let picture = Rc::new(read.picture().map_err(|_| state("一度読めた PNG の見出し"))?);
            idat.picture = Some((length, Rc::clone(&picture)));
            picture
        }
    };
    if whole {
        idat.next = lines(copying.rect()).end;
    } else {
        idat.restart();
    }
    placed(ctx, copying, &picture, copying.rect())?;
    Ok(Reply::Return(S_OK))
}

/// 絵 `picture` の矩形 `rect` の行を置き場へ書く。
///
/// # 契約
/// - 拒む: 絵の外の矩形と書けない置き場は [`frame::drawn`] と [`source::laid`] の答え
/// - 後: 矩形の行の画素 @test(sake::guests wicpixels::the_default_host_matches_windows) @test(sake::guests wicstreambmp::the_default_host_matches_windows) @test(sake::guests wicstreamjpg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: 矩形はどれでも (拒む)
pub(super) fn placed(ctx: &mut Ctx<'_, '_, Windowscodecs>, copying: &Copying, picture: &Picture, rect: Rect) -> Result<(), Halt> {
    let seen: Vec<u32> = lines(rect).collect();
    let rows = frame::drawn(picture, rect, &seen)?;
    source::laid(ctx, &rows, (picture.format, rect.size.width), (copying.out, copying.stride))?;
    Ok(())
}
