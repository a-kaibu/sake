//! 進みを知らせるファイルの写し (kernel32 の `CopyFileExA`・`CopyFileExW`)。規則は guest/copyex.golden。
//!
//! 進みの手続きがあれば、写し元と写し先を OVERLAPPED のハンドルで開き (手続きに渡す)、写し先を元の長さの 0 で
//! 埋めて作ってから最初の呼び出しをする。中身は最初の呼び出しの後で写し、続けて 1 MiB ごとに呼ぶ
//! (2 回目の呼び出しの時点で、写し先には全部の中身がある)。

use sake_save::Save;

use crate::host::HostPath;
use crate::svc::attributes::Marks;

/// 写しの進み。進みの手続きが戻るまで持ち越す。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 元の道筋。
    pub from: HostPath,
    /// 写し先の道筋。
    pub to: HostPath,
    /// 元の長さ。
    pub total: u64,
    /// 知らせた長さ。
    pub done: u64,
    /// 中身を写したか。
    pub written: bool,
    /// 進みの手続きと、渡すハンドル (手続きが無ければ無し)。
    pub progress: Option<Progress>,
    /// pbCancel (NULL なら 0)。
    pub cancel: u32,
    /// 前から写し先が在ったか。
    pub over: bool,
    /// 写す前の写し先の長さ (変化の通知のため)。
    pub before: Option<u64>,
    /// 写す前の元の印。
    pub source: Option<Marks>,
    /// 写す前の写し先の印。
    pub target: Option<Marks>,
}

/// 進みの手続きの呼び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Progress {
    /// 手続き。
    pub routine: u32,
    /// lpData。
    pub data: u32,
    /// 元を開いたハンドル。
    pub source: u32,
    /// 写し先を開いたハンドル。
    pub target: u32,
    /// PROGRESS_QUIET が返った。
    pub quiet: bool,
}
