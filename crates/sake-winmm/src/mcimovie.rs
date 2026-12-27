//! winmm の MCI の動画の装置 (`mpegvideo`)。構造体の命令の入口は [`super::mcicommand`]。
//!
//! 規則は Windows 実機 (guest/mcistop.golden・mcivideo.golden)。装置は一つ。動画のファイルは開くときに全体を読み、
//! 絵と音は映像のスレッドが仮想の時計に沿って進める ([`super::movie`])。そのスレッドは、映すウィンドウ (クラス VideoRenderer) の
//! 持ち主でもある。待っている知らせは、再生し直す・止める・閉じるときに中断 (MCI_NOTIFY_ABORTED) として届く。

mod clock;
use self::clock::{advance, service_thread};
pub(super) use self::clock::{wake, serve};
mod opening;
pub(super) use self::opening::{open, settled};
mod commands;
mod queries;
use self::queries::{capabilities, place, set, status};
use self::commands::player;
pub(super) use self::commands::{command};
use sake_winmm_core::movie::motion::Motion;
use sake_winmm_core::movie::query::TimeFormat;
use sake_save::Save;
use kome::{IoId, ObjectId, ThreadId};

use sake::end::End;
use sake::guest::Va;
use sake::host::{FoldedPath, Output, Sound};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::args::Hwnd;
use sake::win::{Env, Reply};

use sake_winmm_core::movie::Movie;
use super::Winmm;
use super::mciwave;

const API: &str = "mciSendCommandA";

/// 動画の装置の種類の名前。
pub(super) const MPEGVIDEO: &str = "mpegvideo";
/// MM_MCINOTIFY。
pub(super) const MM_MCINOTIFY: u32 = 0x03B9;

/// MCI の命令の番号。
const MCI_CLOSE: u32 = 0x0804;
const MCI_PLAY: u32 = 0x0806;
const MCI_STOP: u32 = 0x0808;
const MCI_PAUSE: u32 = 0x0809;
const MCI_GETDEVCAPS: u32 = 0x080B;
const MCI_SET: u32 = 0x080D;
const MCI_STATUS: u32 = 0x0814;
const MCI_WINDOW: u32 = 0x0841;
const MCI_PUT: u32 = 0x0842;
const MCI_WHERE: u32 = 0x0843;
const MCI_RESUME: u32 = 0x0855;

/// MCI_NOTIFY。
const MCI_NOTIFY: u32 = 1;
/// MCI_WAIT。
const MCI_WAIT: u32 = 2;
/// MCI_FROM。
const MCI_FROM: u32 = 4;
/// MCI_STATUS_ITEM (MCI_GETDEVCAPS_ITEM も同じ値)。
const STATUS_ITEM: u32 = 0x0100;
/// MCI_SET_TIME_FORMAT。
const SET_TIME_FORMAT: u32 = 0x0400;
/// MCI_DGV_WINDOW_HWND | MCI_DGV_WINDOW_STATE | MCI_DGV_WINDOW_ENABLE_STRETCH。
const WINDOW_FLAGS: u32 = 0x0015_0000;
/// MCI_DGV_RECT | MCI_DGV_PUT_DESTINATION。
const PUT_FLAGS: u32 = 0x0005_0000;

/// 閉じた装置への MCI_STOP の答え。
const CLOSED_DEVICE: u32 = 0x0112;

/// 知らせの理由 (MM_MCINOTIFY の wParam)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Notice {
    /// 命令を終えた (MCI_NOTIFY_SUCCESSFUL)。
    Finished,
    /// 途中で止めた (MCI_NOTIFY_ABORTED)。
    Aborted,
    /// 別の命令の知らせに置き換えた (MCI_NOTIFY_SUPERSEDED)。
    Superseded,
}

impl Notice {
    /// wParam の値。
    ///
    /// # 契約
    /// - 後: MCI_NOTIFY_SUCCESSFUL か MCI_NOTIFY_ABORTED か MCI_NOTIFY_SUPERSEDED @test(sake::guests mcistop::the_default_host_matches_windows) @test(sake::guests mcipause::the_default_host_matches_windows)
    pub(super) const fn word(self) -> u32 {
        match self {
            Notice::Finished => 1,
            Notice::Superseded => 2,
            Notice::Aborted => 4,
        }
    }
}

/// 映す所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Stage {
    /// ゲストが渡したウィンドウ。
    target: Hwnd,
    /// その子の、映すウィンドウ。
    screen: Hwnd,
}

/// 開いた動画の装置。
#[derive(Debug, Save)]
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
    /// 位置と長さの単位。
    format: TimeFormat,
    /// 進んでいる再生の、終わりの位置を決める単位 (再生を始めたときの単位)。
    ends: TimeFormat,
    /// 再生し終えたときに知らせるウィンドウ。
    notify: Option<Hwnd>,
    stage: Option<Stage>,
    /// 音の流れを開いている。
    sounding: bool,
}

/// 読み込み中の動画のファイル。
#[derive(Clone, Debug, Save)]
pub(super) struct MovieRead {
    /// 開けたときの装置の番号。
    id: u32,
    path: FoldedPath,
    /// 装置の番号を書く所。
    answer: Va,
}

/// 動画の装置の状態。
#[derive(Debug, Default, Save)]
pub struct Movies {
    player: Option<Player>,
    /// 最後に閉じた装置の番号。
    closed: Option<u32>,
    /// 映像のスレッドと、それを起こす資源。
    service: Option<(ThreadId, ObjectId)>,
    /// 読み込み中のファイル (要求の番号ごと、[`super::READS`])。
    reads: sake_ordered::BTreeMap<IoId, MovieRead>,
}

impl Movies {
    /// 番号 `id` の動画の装置を開いているか、開くために読んでいるか。
    ///
    /// # 契約
    /// - 後: 番号を使っていれば真 @test(sake::guests mcistop::the_default_host_matches_windows)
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
    pub(super) fn knows(&self, id: u32) -> bool {
        self.closed == Some(id) || self.player.as_ref().is_some_and(|player| player.id == id)
    }

    /// `thread` が映像のスレッドか。
    ///
    /// # 契約
    /// - 後: 映像のスレッドなら真 @test(sake::guests mcistop::the_default_host_matches_windows)
    pub(super) fn serves(&self, thread: ThreadId) -> bool {
        self.service.is_some_and(|(service, _)| service == thread)
    }

    /// 止まったスレッドの読み込みの覚えを捨てる。
    ///
    /// # 契約
    /// - 後: 要求 `io` を覚えていない @test(sake::guests mcistop::the_default_host_matches_windows)
    pub(super) fn forget_read(&mut self, io: IoId) {
        self.reads.remove(&io);
    }

    /// プロセスの終わりに、開いている音の流れを閉じ、覚えている読み込みを捨てる。
    ///
    /// # 契約
    /// - 後: 音の流れを開いていれば閉じる知らせを一度だけ出し、読み込みの覚えが無い @test(sake::guests mcistop::the_default_host_matches_windows)
    pub(super) fn release(&mut self, env: &mut Env<'_>) {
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
fn succeed(ctx: &mut Ctx<'_, '_, Winmm>, error: WinError) -> Result<Reply, End> {
    ctx.set_last_error(error)?;
    Ok(Reply::Return(0))
}

/// 待っている知らせを中断として届ける。
///
/// # 契約
/// - 拒む: 積めなければ `End`
/// - 後: 待っている知らせが無い。あったなら MCI_NOTIFY_ABORTED を届ける @test(sake::guests mcistop::the_default_host_matches_windows)
fn abort(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<(), End> {
    let waiting = ctx.dll_mut().movies.player.as_mut().and_then(|player| Some((player.id, player.notify.take()?)));
    waiting.into_iter().try_for_each(|(id, target)| mciwave::tell(ctx, id, target, Notice::Aborted))
}

/// 待っている知らせを、置き換えた知らせとして届ける。
///
/// # 契約
/// - 拒む: 積めなければ `End`
/// - 後: 待っている知らせが無い。あったなら MCI_NOTIFY_SUPERSEDED を届ける @test(sake::guests mcipause::the_default_host_matches_windows)
fn supersede(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<(), End> {
    let waiting = ctx.dll_mut().movies.player.as_mut().and_then(|player| Some((player.id, player.notify.take()?)));
    waiting.into_iter().try_for_each(|(id, target)| mciwave::tell(ctx, id, target, Notice::Superseded))
}
