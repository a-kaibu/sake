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
use kome::Instant;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::Reply;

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

pub use sake_winmm_core::table::{MovieRead, Movies};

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
