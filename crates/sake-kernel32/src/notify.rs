//! ディレクトリの変化の通知 (kernel32 の `FindFirstChangeNotificationA`・`FindNextChangeNotification`・
//! `FindCloseChangeNotification`) と、記憶域を変える API の起こす変化。
//!
//! どの操作がどの種類の変化を何回起こすかは Windows 実機 (guest/chgkinds.golden) で測った。記憶域の名前か中身を変える
//! handler は、変えた後で [`created`]・[`removed`]・[`renamed`]・[`copied`]・[`written`]・[`changed`] のどれかを呼ぶ。
//! 通知の関数の処理は [`sake_winfiles::watching`]。

pub use sake::win::kernel32::notify::{copied, emptied};
use sake::end::End;
use sake::host::HostPath;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::notify::ChangeWatch;
use sake::win::kernel32::relocating::relocating;
use sake::win::kernel32::watching::watching;
use sake::win::step::ended;
use sake_winfiles::watching::{find_close_change_notification, find_first_change_notification_a, find_first_change_notification_w, find_next_change_notification};

/// 変化の通知の関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "FindFirstChangeNotificationA", narrow pure(watching) find_first_change_notification_a),
    api!(Kernel32, "FindFirstChangeNotificationW", narrow pure(watching) find_first_change_notification_w),
    api!(Kernel32, "FindNextChangeNotification", narrow pure(watching) find_next_change_notification),
    api!(Kernel32, "FindCloseChangeNotification", narrow pure(watching) find_close_change_notification),
];

/// 変化を伝えるために、変える前の `path` のファイルの長さを調べる (通知が一つも無ければ調べない)。
///
/// # 契約
/// - 拒む: 無い・途中が無い・ディレクトリ以外の記憶域の失敗なら `End`
/// - 後: 通知があり、`path` にファイルがあればその長さ。他は `None` @test(sake::guests chgkinds::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 記憶域の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &HostPath) -> Result<Option<u64>, End>)]
pub fn length_before(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath) -> Result<Option<u64>, End> {
    sake_winfiles::relocating::length_before(relocating(ctx), path).map_err(|halt| ended("CopyFileA", halt))
}

/// 閉じるハンドルの通知を消し、合図を放す。
///
/// # 契約
/// - 後: [`sake_winfiles::watching::release`] と同じ @test(sake::guests chgnotif::the_default_host_matches_windows)
pub fn release(ctx: &mut Ctx<'_, '_, Kernel32>, watch: ChangeWatch) -> Result<(), End> {
    sake_winfiles::watching::release(watching(ctx), watch).map_err(|halt| ended("CloseHandle", halt))
}
