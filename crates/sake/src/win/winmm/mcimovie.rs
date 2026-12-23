//! winmm の MCI の動画の装置 (`mpegvideo`)。構造体の命令の入口は [`super::mcicommand`]。
//!
//! 規則は Windows 実機 (guest/mcistop.golden・mcivideo.golden)。装置は一つ。動画のファイルは開くときに全体を読み、
//! 絵と音は映像のスレッドが仮想の時計に沿って進める ([`super::movie`])。そのスレッドは、映すウィンドウ (クラス VideoRenderer) の
//! 持ち主でもある。待っている知らせは、再生し直す・止める・閉じるときに中断 (MCI_NOTIFY_ABORTED) として届く。

use kome::{Deadline, Duration, Instant, Interruptible, IoId, IoOutcome, ObjectId, SignalOp, ThreadId, WaitMode, WaitStart};

use crate::end::{End, or_limit};
use crate::guest::Va;
use crate::host::{FoldedPath, Output, Sound, SoundFormat};
use crate::svc::files::FileKey;
use crate::win::api::{At, unsupported};
use crate::win::cases::WinmmCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::run::Speakers;
use crate::win::kernel32::file::{Started, Unstarted, whole_bytes};
use crate::win::user32::Hwnd;
use crate::win::{Answered, Env, Pending, Reply, Whole, Windows, state};

use super::movie::{Movie, Step};
use super::needs::{self, Service};
use super::Winmm;
use super::api::{RETRIES, write_word};
use super::mcicode::Code;
use super::{mci, mcicommand, mciwave};

const API: &str = "mciSendCommandA";

/// 動画の装置の種類の名前。
pub(super) const MPEGVIDEO: &str = "mpegvideo";
/// MM_MCINOTIFY。
pub(super) const MM_MCINOTIFY: u32 = 0x03B9;

/// MCI_CLOSE・MCI_PLAY・MCI_STOP・MCI_STATUS・MCI_WINDOW・MCI_PUT。
const MCI_CLOSE: u32 = 0x0804;
const MCI_PLAY: u32 = 0x0806;
const MCI_STOP: u32 = 0x0808;
const MCI_STATUS: u32 = 0x0814;
const MCI_WINDOW: u32 = 0x0841;
const MCI_PUT: u32 = 0x0842;

/// MCI_NOTIFY。
const MCI_NOTIFY: u32 = 1;
/// MCI_WAIT。
const MCI_WAIT: u32 = 2;
/// MCI_FROM。
const MCI_FROM: u32 = 4;
/// MCI_STATUS_ITEM。
const STATUS_ITEM: u32 = 0x0100;
/// MCI_STATUS_MODE。
const STATUS_MODE: u32 = 4;
/// MCI_DGV_WINDOW_HWND | MCI_DGV_WINDOW_STATE | MCI_DGV_WINDOW_ENABLE_STRETCH。
const WINDOW_FLAGS: u32 = 0x0015_0000;
/// MCI_DGV_RECT | MCI_DGV_PUT_DESTINATION。
const PUT_FLAGS: u32 = 0x0005_0000;

/// 閉じた装置への MCI_STOP の答え。
const CLOSED_DEVICE: u32 = 0x0112;

/// MCI_MODE_STOP。
const MODE_STOP: u32 = 0x020D;
/// MCI_MODE_PLAY。
const MODE_PLAY: u32 = 0x020E;

/// 知らせの理由 (MM_MCINOTIFY の wParam)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Notice {
    /// 命令を終えた (MCI_NOTIFY_SUCCESSFUL)。
    Finished,
    /// 途中で止めた (MCI_NOTIFY_ABORTED)。
    Aborted,
}

impl Notice {
    /// wParam の値。
    ///
    /// # 契約
    /// - 後: MCI_NOTIFY_SUCCESSFUL か MCI_NOTIFY_ABORTED @test(sake::guests mcistop::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn word(self) -> u32 {
        match self {
            Notice::Finished => 1,
            Notice::Aborted => 4,
        }
    }
}

/// 再生の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Motion {
    /// 動画の時刻 `at` で止まっている。
    Stopped {
        /// 動画の時刻。
        at: Duration,
    },
    /// 進んでいる。`anchor` の時刻に、動画の時刻が `base` だった。
    Playing {
        /// 進み始めた時刻。
        anchor: Instant,
        /// そのときの動画の時刻。
        base: Duration,
    },
}

impl Motion {
    /// 時刻 `now` の動画の時刻。
    ///
    /// # 契約
    /// - 後: 進んでいれば、進み始めた時刻からの経過を足した時刻 @test(a_motion_follows_the_clock) @kani(winmm_movie_motion)
    const fn position(self, now: Instant) -> Duration {
        match self {
            Motion::Stopped { at } => at,
            Motion::Playing { anchor, base } => Duration::from_nanos(base.nanos().saturating_add(now.nanos().saturating_sub(anchor.nanos()))),
        }
    }
}

/// 映す所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stage {
    /// ゲストが渡したウィンドウ。
    target: Hwnd,
    /// その子の、映すウィンドウ。
    screen: Hwnd,
}

/// 開いた動画の装置。
#[derive(Debug)]
struct Player {
    /// 装置の番号。
    id: u32,
    /// 開いたファイル。
    path: FoldedPath,
    /// 頭から再生する動画 (巻き戻すときに写す)。
    start: Movie,
    /// 再生の途中の動画。
    movie: Movie,
    motion: Motion,
    /// 再生し終えたときに知らせるウィンドウ。
    notify: Option<Hwnd>,
    stage: Option<Stage>,
    /// 音の流れを開いている。
    sounding: bool,
}

/// 読み込み中の動画のファイル。
#[derive(Clone, Debug)]
pub(in crate::win) struct MovieRead {
    /// 開けたときの装置の番号。
    id: u32,
    path: FoldedPath,
    /// 装置の番号を書く所。
    answer: Va,
}

/// 動画の装置の状態。
#[derive(Debug, Default)]
pub struct Movies {
    player: Option<Player>,
    /// 最後に閉じた装置の番号。
    closed: Option<u32>,
    /// 映像のスレッドと、それを起こす資源。
    service: Option<(ThreadId, ObjectId)>,
    /// 読み込み中のファイル (要求の番号ごと、[`Whole::Movie`])。
    reads: sake_ordered::BTreeMap<IoId, MovieRead>,
}

impl Movies {
    /// 番号 `id` の動画の装置を開いているか、開くために読んでいるか。
    ///
    /// # 契約
    /// - 後: 番号を使っていれば真 @test(sake::guests mcistop::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, u32) -> bool)]
    pub(super) fn open(&self, id: u32) -> bool {
        self.player.as_ref().is_some_and(|player| player.id == id) || self.reads.values().any(|read| read.id == id)
    }

    /// 動画の装置を開いているか、開くために読んでいるか。
    ///
    /// # 契約
    /// - 後: 一つでもあれば真 @test(sake::guests mcistop::the_default_host_matches_windows)
    pub(super) const fn any_open(&self) -> bool {
        self.player.is_some() || !self.reads.is_empty()
    }

    /// 番号 `id` が、開いているか最後に閉じた動画の装置の番号か。
    ///
    /// # 契約
    /// - 後: そうなら真 @test(sake::guests mcistop::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, u32) -> bool)]
    pub(super) fn knows(&self, id: u32) -> bool {
        self.closed == Some(id) || self.player.as_ref().is_some_and(|player| player.id == id)
    }

    /// `thread` が映像のスレッドか。
    ///
    /// # 契約
    /// - 後: 映像のスレッドなら真 @test(sake::guests mcistop::the_default_host_matches_windows)
    pub(in crate::win) fn serves(&self, thread: ThreadId) -> bool {
        self.service.is_some_and(|(service, _)| service == thread)
    }

    /// 止まったスレッドの読み込みの覚えを捨てる。
    ///
    /// # 契約
    /// - 後: 要求 `io` を覚えていない @test(sake::guests mcistop::the_default_host_matches_windows)
    /// - 変える: self.reads
    pub(in crate::win) fn forget_read(&mut self, io: IoId) {
        self.reads.remove(&io);
    }

    /// プロセスの終わりに、開いている音の流れを閉じ、覚えている読み込みを捨てる。
    ///
    /// # 契約
    /// - 後: 音の流れを開いていれば閉じる知らせを一度だけ出し、読み込みの覚えが無い @test(sake::guests mcistop::the_default_host_matches_windows)
    /// - 変える: env, self
    pub(in crate::win) fn release(&mut self, env: &mut Env<'_>) {
        self.reads.clear();
        if let Some(player) = &mut self.player {
            silence(player, env);
        }
    }
}

/// 開いている音の流れを閉じる。
///
/// # 契約
/// - 後: 音の流れを開いていない。開いていたなら閉じる知らせを一つ出す @test(sake::guests mcistop::the_default_host_matches_windows)
/// - 変える: env, player
fn silence(player: &mut Player, env: &mut Env<'_>) {
    if std::mem::take(&mut player.sounding) {
        env.outputs.push(Output::Sound(Sound::Close { stream: mciwave::stream(player.id) }));
    }
}

/// 最後のエラーを `error` にして 0 (MCI の成功) を返す。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 最後のエラーが `error` で、答えが 0 @test(sake::guests mcistop::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn succeed(ctx: &mut Ctx<'_, '_, Winmm>, error: WinError) -> Result<Reply, End> {
    ctx.set_last_error(error)?;
    Ok(Reply::Return(0))
}

/// 待っている知らせを中断として届ける。
///
/// # 契約
/// - 拒む: 積めなければ `End`
/// - 後: 待っている知らせが無い。あったなら MCI_NOTIFY_ABORTED を届ける @test(sake::guests mcistop::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 積む途中で止まる
fn abort(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<(), End> {
    let waiting = ctx.dll_mut().movies.player.as_mut().and_then(|player| Some((player.id, player.notify.take()?)));
    waiting.map_or(Ok(()), |(id, target)| mciwave::tell(ctx, id, target, Notice::Aborted))
}

/// 進めた動画の、映して鳴らすもの。
struct Progress {
    /// 装置の番号。
    id: u32,
    /// 進めた先の動画の時刻。
    at: Duration,
    stage: Option<Stage>,
    sounding: bool,
    step: Step,
}

/// 進んでいる動画 `player` を時刻 `now` まで進める。
///
/// # 契約
/// - 拒む: 復号できない所に来れば `Unsupported`
/// - 後: 進んでいれば、進めた先の時刻と、映す絵と鳴らす音。止まっていれば `None` @test(sake::guests mcistop::the_default_host_matches_windows)
/// - 変える: player
/// - 失敗: 変えうる player — 復号できない所の手前まで進む
fn progress(player: &mut Player, now: Instant) -> Result<Option<Progress>, End> {
    if !matches!(player.motion, Motion::Playing { .. }) {
        return Ok(None);
    }
    let at = player.motion.position(now);
    let step = player.movie.step(at).map_err(|_| unsupported(API, WinmmCase::BrokenMovie))?;
    Ok(Some(Progress { id: player.id, at, stage: player.stage, sounding: player.sounding, step }))
}

/// 動画を今まで進める: 替わった絵を映し、鳴った音をホストへ渡す。終わりなら止めて知らせる。
///
/// # 契約
/// - 拒む: 復号できない所に来れば `Unsupported`、絵を映せないか知らせを積めなければ `End`
/// - 後: 進んでいれば今の時刻まで進めて次に進める時刻。止まっているか、今終わったなら `None` @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 進めた後で、映すか知らせる途中で止まる
fn advance(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Option<Instant>, End> {
    let now = ctx.now();
    let Some(playing) = ctx.dll_mut().movies.player.as_mut() else { return Ok(None) };
    let Some(Progress { id, at, stage, sounding, step }) = progress(playing, now)? else { return Ok(None) };
    if let (Some(picture), Some(stage)) = (&step.picture, stage) {
        needs::show_picture(ctx, stage.screen, picture)?;
    }
    if sounding && !step.sound.is_empty() {
        ctx.env().outputs.push(Output::Sound(Sound::Play { stream: mciwave::stream(id), at: now, bytes: step.sound }));
    }
    if let Some(next) = step.next {
        let wait = Duration::from_nanos(next.nanos().saturating_sub(at.nanos()));
        return now.checked_add(wait).map(Some).ok_or(state("動画の次の時刻"));
    }
    let (winmm, _, env) = ctx.parts();
    let player = player(&mut winmm.movies)?;
    player.motion = Motion::Stopped { at };
    silence(player, env);
    if let Some(target) = player.notify.take() {
        mciwave::tell(ctx, id, target, Notice::Finished)?;
    }
    Ok(None)
}

/// 映像と音のスレッド。まだ無ければ作る。
///
/// # 契約
/// - 拒む: スレッドを作れなければ `Limit`
/// - 後: プロセスに一つのスレッドと、それを起こす資源 @test(sake::guests mcivideo::the_default_host_matches_windows) @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — スレッドを作る途中で止まる
fn service_thread(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<(ThreadId, ObjectId), End> {
    if let Some(service) = ctx.dll().movies.service {
        return Ok(service);
    }
    let service = needs::spawn_service(ctx, Service::Movie, 0)?;
    ctx.dll_mut().movies.service = Some(service);
    Ok(service)
}

/// 映像と音のスレッドを (無ければ作って) 起こす。
///
/// # 契約
/// - 拒む: スレッドを作れなければ `Limit`、kome の失敗なら `End`
/// - 後: 起こす印が立つ @test(sake::guests mcistop::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 印を立てる途中で止まる
pub(super) fn wake(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<(), End> {
    let (_, wake) = service_thread(ctx)?;
    let process = ctx.process();
    ctx.env().kernel.signal(process, wake, SignalOp::Set(1))?;
    Ok(())
}

/// 開いているか閉じた動画の装置 `id` への構造体の命令 (mciSendCommandA)。
///
/// # 契約
/// - 前: `id` は開いているか最後に閉じた動画の装置の番号 @caller
/// - 拒む: 測っていない命令・旗と、各々の命令の拒むものは `End`
/// - 後: 開いている装置への命令は各々の答え。閉じた装置の番号への MCI_CLOSE は MCIERR_INVALID_DEVICE_ID で、MCI_STOP は 0x112 (どれも最後のエラーは変えない) @test(sake::guests mcistop::the_default_host_matches_windows) @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 各々の命令の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, u32, u32, u32) -> Result<Reply, End>)]
pub(super) fn command(ctx: &mut Ctx<'_, '_, Winmm>, id: u32, command: u32, flags: u32, param: u32) -> Result<Reply, End> {
    if ctx.dll().movies.player.as_ref().is_none_or(|player| player.id != id) {
        return match command {
            MCI_STOP => Ok(Reply::Return(CLOSED_DEVICE)),
            MCI_CLOSE => Ok(Reply::Return(Code::InvalidDeviceId.word())),
            _ => Err(unsupported(API, WinmmCase::UnmeasuredMciDevice)),
        };
    }
    match command {
        MCI_CLOSE if flags == 0 => close(ctx),
        MCI_PLAY => play(ctx, flags, param),
        MCI_STOP => stop(ctx, flags, param),
        MCI_STATUS => status(ctx, flags, param),
        MCI_WINDOW => aim(ctx, flags, param),
        MCI_PUT => put(ctx, flags, param),
        _ => Err(unsupported(API, WinmmCase::UnmeasuredMciCommand)),
    }
}

/// MCI_OPEN: 名前が番地 `element` にある動画を開く。番号は `answer` に書く。
///
/// # 契約
/// - 拒む: 別の動画を開いたままの二つ目、空か開けないファイル、読めない名前は `End`
/// - 後: 無いファイルは装置の番号を書いて MCIERR_FILE_NOT_FOUND (最後のエラーは 0)。開いている動画のファイルなら MCIERR_DEVICE_OPEN (最後のエラーは変えない)。他はファイルの読み込みを出してスレッドを止め、[`settled`] で答える @test(sake::guests mcistop::the_default_host_matches_windows) @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むかファイルを開く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, Va) -> Result<Reply, End>)]
pub(super) fn open(ctx: &mut Ctx<'_, '_, Winmm>, element: u32, answer: Va) -> Result<Reply, End> {
    let path = match needs::movie_path(ctx, API, element)? {
        Ok(path) => path,
        Err(reply) => return Ok(reply),
    };
    if let Some(player) = &ctx.dll().movies.player {
        return if player.path == path.folded() { Ok(Reply::Return(Code::DeviceOpen.word())) } else { Err(unsupported(API, WinmmCase::SecondMovie)) };
    }
    let id = mci::lowest_free(ctx.dll());
    match needs::read_movie(ctx, &path)? {
        Ok(Started::Reading(io, file)) => {
            ctx.dll_mut().movies.reads.insert(io, MovieRead { id, path: path.folded(), answer });
            Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Movie, answer: None }))
        }
        Ok(Started::Missing) => {
            mci::write_number(ctx, API, answer, id)?;
            ctx.dll_mut().mci.used = true;
            ctx.set_last_error(WinError::SUCCESS)?;
            Ok(Reply::Return(Code::FileNotFound.word()))
        }
        Ok(Started::Empty) | Err(Unstarted::NoDirectory | Unstarted::Unopenable | Unstarted::Shared | Unstarted::TooLarge | Unstarted::NoResources) => Err(unsupported(API, WinmmCase::UnopenableMovie)),
    }
}

/// 動画のファイルの読み込みが終端した。中身を動画として開き、ファイルを閉じて答える。
///
/// # 契約
/// - 拒む: 覚えていない要求、表に無いファイルは `End`。失敗か取消の終端、読む途中で変わったファイル、復号できない中身は `Unsupported`
/// - 後: 装置を開き、番号を書いて 0。最後のエラーは、プロセスで最初の MCI の命令なら ERROR_MOD_NOT_FOUND、他は 0 @test(sake::guests mcistop::the_default_host_matches_windows) @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 要求を外した後で止まる
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, IoId, FileKey, IoOutcome, &[u8]) -> Result<Answered, End>)]
pub(in crate::win) fn settled(ctx: &mut Ctx<'_, '_, Winmm>, io: IoId, file: FileKey, outcome: IoOutcome, data: &[u8]) -> Result<Answered, End> {
    let read = ctx.dll_mut().movies.reads.remove(&io).ok_or(state("覚えていない動画のファイルの読み込み"))?;
    let expected = ctx.core().files.length(file).ok_or(state("読んでいる動画のファイルが表に無い"))?;
    let bytes = whole_bytes(outcome, expected, data)?.ok_or(unsupported(API, WinmmCase::UnopenableMovie))?;
    let start = Movie::open(bytes).map_err(|_| unsupported(API, WinmmCase::BrokenMovie))?;
    mci::write_number(ctx, API, read.answer, read.id)?;
    let (winmm, core, env) = ctx.parts();
    core.files.finish_reading(file, expected, env.host);
    let motion = Motion::Stopped { at: Duration::from_nanos(0) };
    winmm.movies.player = Some(Player { id: read.id, path: read.path, movie: start.clone(), start, motion, notify: None, stage: None, sounding: false });
    let first = !std::mem::replace(&mut winmm.mci.used, true);
    Ok(Answered { value: 0, error: if first { WinError::MOD_NOT_FOUND } else { WinError::SUCCESS } })
}

/// 開いている動画の装置。
///
/// # 契約
/// - 拒む: 装置が無ければ内部の不変条件の違反
/// - 後: 開いている装置 @test(sake::guests mcistop::the_default_host_matches_windows)
/// - 変える: movies.player
/// - 失敗: 何も変えない
fn player(movies: &mut Movies) -> Result<&mut Player, End> {
    movies.player.as_mut().ok_or(state("動画の装置が無い"))
}

/// MCI_WINDOW: 映すウィンドウを決め、その子に VideoRenderer のウィンドウを作り、渡されたウィンドウを隠す。
///
/// # 契約
/// - 拒む: 測っていない旗か見せ方、二度目の指定、動画と違う大きさのウィンドウは `Unsupported`。スレッドかウィンドウを作れなければ `Limit`
/// - 後: 渡されたウィンドウのクライアントを覆う子が出来て、最後のエラーは 0 で 0 @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — スレッドを作った後で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, u32) -> Result<Reply, End>)]
fn aim(ctx: &mut Ctx<'_, '_, Winmm>, flags: u32, param: u32) -> Result<Reply, End> {
    let [_, target, show, _] = mcicommand::words::<4>(ctx, API, param)?;
    let target = Hwnd(target);
    if flags != WINDOW_FLAGS || show != 0 {
        return Err(unsupported(API, WinmmCase::UnmeasuredMciFlags));
    }
    let player = player(&mut ctx.dll_mut().movies)?;
    if player.stage.is_some() {
        return Err(unsupported(API, WinmmCase::SecondMovieWindow));
    }
    let size = player.movie.size();
    if needs::client_size(ctx, target) != Some((u32::from(size.width()), u32::from(size.height()))) {
        return Err(unsupported(API, WinmmCase::ScaledMovie));
    }
    let (thread, _) = service_thread(ctx)?;
    let screen = needs::open_screen(ctx, thread, target)?;
    self::player(&mut ctx.dll_mut().movies)?.stage = Some(Stage { target, screen });
    needs::hide_stage(ctx, target)
}

/// MCI_PUT: 動画を置く長方形を決める。
///
/// # 契約
/// - 拒む: 測っていない旗、映すウィンドウの無い装置、動画の大きさと違う長方形は `Unsupported`
/// - 後: 映すウィンドウの全体なら、最後のエラーは 0 で 0 @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, u32) -> Result<Reply, End>)]
fn put(ctx: &mut Ctx<'_, '_, Winmm>, flags: u32, param: u32) -> Result<Reply, End> {
    let [_, left, top, width, height] = mcicommand::words::<5>(ctx, API, param)?;
    if flags != PUT_FLAGS {
        return Err(unsupported(API, WinmmCase::UnmeasuredMciFlags));
    }
    let player = player(&mut ctx.dll_mut().movies)?;
    let size = player.movie.size();
    if player.stage.is_none() || [left, top, width, height] != [0, 0, u32::from(size.width()), u32::from(size.height())] {
        return Err(unsupported(API, WinmmCase::ScaledMovie));
    }
    succeed(ctx, WinError::SUCCESS)
}

/// MCI_PLAY: 今の所 (MCI_FROM なら頭) から再生を始め、渡されたウィンドウを見せる。
///
/// # 契約
/// - 拒む: 測っていない旗か 0 でない始まり、映すウィンドウの無い装置は `Unsupported`
/// - 後: 待っていた知らせを中断として届け、今から再生が進む。MCI_NOTIFY なら終わりに知らせる。最後のエラーは 0 で 0 @test(sake::guests mcistop::the_default_host_matches_windows) @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 再生を始めた後で、見せる途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, u32) -> Result<Reply, End>)]
fn play(ctx: &mut Ctx<'_, '_, Winmm>, flags: u32, param: u32) -> Result<Reply, End> {
    let [callback, from, _] = mcicommand::words::<3>(ctx, API, param)?;
    if flags & !(MCI_NOTIFY | MCI_FROM) != 0 || (flags & MCI_FROM != 0 && from != 0) {
        return Err(unsupported(API, WinmmCase::UnmeasuredMciFlags));
    }
    advance(ctx)?;
    abort(ctx)?;
    let now = ctx.now();
    let (winmm, _, env) = ctx.parts();
    let audible = winmm.speakers == Speakers::Virtual;
    let player = player(&mut winmm.movies)?;
    let stage = player.stage.ok_or(unsupported(API, WinmmCase::MovieWithoutWindow))?;
    if flags & MCI_FROM != 0 {
        player.movie = player.start.clone();
        player.motion = Motion::Stopped { at: Duration::from_nanos(0) };
    }
    player.motion = Motion::Playing { anchor: now, base: player.motion.position(now) };
    player.notify = (flags & MCI_NOTIFY != 0).then_some(Hwnd(callback));
    if let Some(pcm) = player.movie.sound().filter(|_| audible && !player.sounding) {
        player.sounding = true;
        let format = SoundFormat { rate: pcm.rate(), channels: pcm.channels(), bits: pcm.bits() };
        env.outputs.push(Output::Sound(Sound::Open { stream: mciwave::stream(player.id), format }));
    }
    wake(ctx)?;
    needs::show_stage(ctx, stage.target)
}

/// MCI_STOP: 今の所で止める。
///
/// # 契約
/// - 拒む: 測っていない旗は `Unsupported`
/// - 後: 待っていた知らせを中断として届け、MCI_NOTIFY ならその後で終わりを知らせる。最後のエラーは、進んでいたなら ERROR_SXS_KEY_NOT_FOUND、止まっていたなら 0 で、0 @test(sake::guests mcistop::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 止めた後で、知らせる途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, u32) -> Result<Reply, End>)]
fn stop(ctx: &mut Ctx<'_, '_, Winmm>, flags: u32, param: u32) -> Result<Reply, End> {
    let [callback] = mcicommand::words::<1>(ctx, API, param)?;
    if flags != MCI_NOTIFY && flags != MCI_WAIT {
        return Err(unsupported(API, WinmmCase::UnmeasuredMciFlags));
    }
    advance(ctx)?;
    let now = ctx.now();
    let (winmm, _, env) = ctx.parts();
    let player = player(&mut winmm.movies)?;
    let id = player.id;
    let moving = matches!(player.motion, Motion::Playing { .. });
    player.motion = Motion::Stopped { at: player.motion.position(now) };
    silence(player, env);
    abort(ctx)?;
    if flags == MCI_NOTIFY {
        mciwave::tell(ctx, id, Hwnd(callback), Notice::Finished)?;
    }
    succeed(ctx, if moving { WinError::SXS_KEY_NOT_FOUND } else { WinError::SUCCESS })
}

/// MCI_STATUS: 再生の状態。
///
/// # 契約
/// - 拒む: 測っていない旗か項目は `Unsupported`
/// - 後: MCI_STATUS_MODE に、進んでいれば MCI_MODE_PLAY、他は (終わりまで再生した後も) MCI_MODE_STOP を書いて、最後のエラーは 0 で 0 @test(sake::guests mcistop::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, u32) -> Result<Reply, End>)]
fn status(ctx: &mut Ctx<'_, '_, Winmm>, flags: u32, param: u32) -> Result<Reply, End> {
    let [_, _, item, _] = mcicommand::words::<4>(ctx, API, param)?;
    if flags != STATUS_ITEM || item != STATUS_MODE {
        return Err(unsupported(API, WinmmCase::UnmeasuredMciFlags));
    }
    advance(ctx)?;
    let mode = match player(&mut ctx.dll_mut().movies)?.motion {
        Motion::Playing { .. } => MODE_PLAY,
        Motion::Stopped { .. } => MODE_STOP,
    };
    let (_, core, env) = ctx.parts();
    if !write_word(core.process, env, param.wrapping_add(4), mode)? {
        return Err(unsupported(API, WinmmCase::UnwritableMciStruct));
    }
    succeed(ctx, WinError::SUCCESS)
}

/// MCI_CLOSE: 装置を閉じる。
///
/// # 契約
/// - 拒む: 映すウィンドウを壊せなければ `End`
/// - 後: 待っていた知らせを中断として届け、映すウィンドウを壊し、装置が無くなる。最後のエラーは 0 で 0 @test(sake::guests mcistop::the_default_host_matches_windows) @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 装置を外した後で止まる
fn close(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Reply, End> {
    advance(ctx)?;
    abort(ctx)?;
    let (winmm, _, env) = ctx.parts();
    let mut player = winmm.movies.player.take().ok_or(state("動画の装置が無い"))?;
    winmm.movies.closed = Some(player.id);
    silence(&mut player, env);
    match player.stage {
        Some(stage) => needs::close_screen(ctx, stage.target, stage.screen),
        None => succeed(ctx, WinError::SUCCESS),
    }
}

/// 映像と音のスレッドの一回分: 動画と WAVE の装置を今まで進め、次に進める時刻か、起こされるまで待つ。
///
/// # 契約
/// - 拒む: 動画を進められないか、待ちが何も無いのに解け続ければ `End`
/// - 後: 次の時刻か起こす印の待ち @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 進めた後で、待ちを登録する途中で止まる
fn serve(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Reply, End> {
    let thread = ctx.thread();
    for _ in 0..RETRIES {
        let deadline = match (advance(ctx)?, mciwave::advance_all(ctx)?) {
            (Some(movie), Some(wave)) => Deadline::At(movie.min(wave)),
            (Some(next), None) | (None, Some(next)) => Deadline::At(next),
            (None, None) => Deadline::Never,
        };
        let (winmm, _, env) = ctx.parts();
        let (_, wake) = winmm.movies.service.ok_or(state("映像のスレッドが無い"))?;
        match or_limit(env.kernel.wait(thread, &[wake], WaitMode::Any, deadline, Interruptible::No))? {
            Ok(WaitStart::Blocked) => return Ok(Reply::Block(Pending::Wave)),
            Ok(WaitStart::Done(_)) => {}
            Err(resource) => return Err(End::Limit(resource)),
        }
    }
    Err(state("映像のスレッドの待ちが何も無いのに解け続けた"))
}

/// 映像のスレッドの一回分 ([`serve`])。文脈の位置は waveOut の通知のスレッドと同じ入口。
///
/// # 契約
/// - 前: `thread` は映像のスレッド @caller
/// - 拒む: [`serve`] の拒むもの
/// - 後: [`serve`] と同じ
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 動画を進めた後で止まる
pub(in crate::win) fn service(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId) -> Result<Reply, End> {
    let eip = Windows::wave_service_gate();
    serve(&mut Ctx::new(win, env, At { thread, eip }))
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::*;

    /// 止まっていれば時刻は動かず、進んでいれば、進み始めた時刻からの経過だけ進む (進み始める前の時刻では動かない)。
    #[test]
    fn a_motion_follows_the_clock() {
        let base = Duration::from_nanos(7);
        let anchor = Instant::from_nanos(100);
        let playing = Motion::Playing { anchor, base };
        let at = |motion: Motion, now| motion.position(Instant::from_nanos(now)).nanos();
        assert_eq!((at(Motion::Stopped { at: base }, 500), at(playing, 99), at(playing, 100), at(playing, 130)), (7, 7, 7, 37));
    }
}
