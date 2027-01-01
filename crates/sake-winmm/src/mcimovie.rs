//! winmm の MCI の動画の装置 (`mpegvideo`)。命令は [`sake_winmm_core::send`]。
//!
//! 規則は Windows 実機 (guest/mcistop.golden・mcivideo.golden)。装置は一つ。動画のファイルは開くときに全体を読み、
//! 絵と音は映像のスレッドが仮想の時計に沿って進める ([`super::movie`])。そのスレッドは、映すウィンドウ (クラス VideoRenderer) の
//! 持ち主でもある。待っている知らせは、再生し直す・止める・閉じるときに中断 (MCI_NOTIFY_ABORTED) として届く。

mod clock;
pub(super) use self::clock::{serve, service_thread, wake};

pub use sake_winmm_core::table::Movies;

/// MM_MCINOTIFY。
pub(super) const MM_MCINOTIFY: u32 = 0x03B9;
/// 時刻を進めるときの関数の名前。
const API: &str = "mciSendCommandA";
