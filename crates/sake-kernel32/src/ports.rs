//! 完了ポート (kernel32 の `CreateIoCompletionPort`・`GetQueuedCompletionStatus`・`GetQueuedCompletionStatusEx`・
//! `PostQueuedCompletionStatus`) と終わりの知らせの旗の表。処理は [`sake_kernel32_core::ports`]。
//!
//! ポートは知らせの列と、待つスレッドの積み重ね (後から待ったものを先に起こす) と、知らせを受けて動いているスレッドの数を持つ。
//! 動いている数が作った時の上限に届いている間は知らせを渡さず、受けたスレッドが別のことを待つと次のスレッドへ渡す (Windows 実機:
//! guest/iocp.golden の woken・limit)。起こすのには、番地ごとの列 ([`super::park`]) と同じスレッドごとの合図を使う。

use sake::win::api::{Api, Widths, api};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::ports::attaching;
use sake_kernel32_core::ports::attach::{create_io_completion_port, set_file_completion_notification_modes};
use sake_kernel32_core::ports::calls::{GetQueuedCompletionStatus, GetQueuedCompletionStatusEx, Receiving, post_queued_completion_status};

/// 関数の表。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "CreateIoCompletionPort", narrow pure(attaching) create_io_completion_port),
    api!(Kernel32, "SetFileCompletionNotificationModes", narrow pure(attaching) set_file_completion_notification_modes),
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetQueuedCompletionStatus", step(receiving) GetQueuedCompletionStatus) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetQueuedCompletionStatusEx", step(receiving) GetQueuedCompletionStatusEx) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "PostQueuedCompletionStatus", pure(receiving) post_queued_completion_status) },
];

/// 受ける関数の触る所は呼び出しの文脈。
fn receiving<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Receiving {
    ctx
}
