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
use self::queries::{capabilities, place, set_format, status};
pub(super) use self::commands::{command};
use sake_save::Save;
use kome::{Instant, IoId, ObjectId, ThreadId};

use sake::end::End;
use sake::guest::Va;
use sake::host::FoldedPath;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::{Env, Reply};

use sake_winmm_core::effect::Effects;
use sake_winmm_core::movie::device::{Device, Stage};
pub(super) use sake_winmm_core::mci::Notice;
use super::Winmm;
use super::mciwave;

const API: &str = "mciSendCommandA";

/// 動画の装置の種類の名前。
pub(super) const MPEGVIDEO: &str = "mpegvideo";
/// MM_MCINOTIFY。
pub(super) const MM_MCINOTIFY: u32 = 0x03B9;

/// MCI の命令の番号。
use sake_winmm_core::command::{MCI_CLOSE, MCI_STOP};

/// 閉じた装置への MCI_STOP の答え。
const CLOSED_DEVICE: u32 = 0x0112;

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
    player: Option<Device>,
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
            let mut effects = Effects::default();
            player.silence(&mut effects);
            mciwave::release_sounds(env, effects);
        }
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

/// 開いている動画の装置に `act` をして、後にすることをする。
///
/// # 契約
/// - 拒む: 装置が無ければ `End`、[`mciwave::apply`] の拒むもの
/// - 後: `act` の答え @test(sake::guests mcistop::the_default_host_matches_windows)
fn operate<T>(ctx: &mut Ctx<'_, '_, Winmm>, act: impl FnOnce(&mut Device, Instant, &mut Effects) -> T) -> Result<T, End> {
    let now = ctx.now();
    let mut effects = Effects::default();
    let answer = act(commands::player(&mut ctx.dll_mut().movies)?, now, &mut effects);
    mciwave::apply(ctx, effects)?;
    Ok(answer)
}
