//! 特別なフォルダーの番号と道筋の表と、尋ねた後の最後のエラーの覚え (Windows 実機 guest/folderw.golden・guest/oncefolder*.golden・
//! guest/oncepairs.golden・guest/oncemarks.golden・guest/knownfolders.golden で測った)。

pub mod calls;
pub(crate) mod flags;
mod groups;
mod lookups;
mod numbers;
mod places;
pub(crate) mod standing;

use sake_winapi::error::WinError;

use self::groups::{EVERY, PERSONAL, PROFILE};
pub use self::lookups::{Asked, Lookups, Shown};

/// 尋ねた後の最後のエラー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    /// ERROR_SUCCESS。
    Success,
    /// ERROR_ALREADY_EXISTS。
    AlreadyExists,
    /// ERROR_NO_TOKEN。
    NoToken,
}

impl Told {
    /// Win32 のエラー。
    #[must_use]
    pub const fn error(self) -> WinError {
        match self {
            Told::Success => WinError::SUCCESS,
            Told::AlreadyExists => WinError::ALREADY_EXISTS,
            Told::NoToken => WinError::NO_TOKEN,
        }
    }
}

/// 道筋の分かっている特別なフォルダー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Folder {
    /// 文書。
    Documents,
    /// 機械をまたぐ利用者のデータ。
    Roaming,
    /// この機械の利用者のデータ。
    Local,
    /// 権限の低いプロセスの利用者のデータ。
    LocalLow,
    /// 利用者のフォルダー。
    Profile,
    /// 全員のデータ。
    ProgramData,
    /// Windows のフォルダー。
    Windows,
    /// Windows のシステムのフォルダー。
    System,
    /// Windows の 32 ビットのシステムのフォルダー。
    SystemX86,
    /// フォント。
    Fonts,
    /// 利用者のスタート メニュー。
    StartMenu,
    /// 利用者のスタート メニューのプログラム。
    Programs,
    /// 利用者のデスクトップ。
    Desktop,
    /// 全員のスタート メニュー。
    CommonStartMenu,
    /// 全員のスタート メニューのプログラム。
    CommonPrograms,
    /// 全員のスタートアップ。
    CommonStartup,
    /// 全員のデスクトップ。
    CommonDesktop,
    /// 全員のひな形。
    CommonTemplates,
    /// 全員の文書。
    CommonDocuments,
    /// アプリを入れる所 (このプロセスのビット数)。
    ProgramFiles,
    /// 32 ビットのアプリを入れる所。
    ProgramFilesX86,
    /// アプリが分け合うファイルの所 (このプロセスのビット数)。
    CommonFiles,
    /// 32 ビットのアプリが分け合うファイルの所。
    CommonFilesX86,
    /// 利用者のお気に入り (CSIDL_FAVORITES と CSIDL_COMMON_FAVORITES)。
    Favorites,
    /// 利用者のスタートアップ (CSIDL_STARTUP と CSIDL_ALTSTARTUP)。
    Startup,
    /// 利用者の最近使ったもの。
    Recent,
    /// 利用者の送る。
    SendTo,
    /// 利用者のミュージック。
    Music,
    /// 利用者のビデオ。
    Videos,
    /// 利用者のピクチャ。
    Pictures,
    /// 利用者のダウンロード。
    Downloads,
    /// 利用者の保存したゲーム。
    SavedGames,
    /// 利用者のネットワークのショートカット。
    NetworkShortcuts,
    /// 利用者のプリンターのショートカット。
    PrinterShortcuts,
    /// 利用者のひな形。
    UserTemplates,
    /// インターネットの一時ファイル。
    InternetCache,
    /// インターネットの Cookie。
    Cookies,
    /// インターネットの履歴。
    History,
    /// 利用者の管理ツール。
    AdminTools,
    /// 全員の管理ツール。
    CommonAdminTools,
    /// ディスクに書くために置く所。
    Burn,
    /// 全員のミュージック。
    PublicMusic,
    /// 全員のピクチャ。
    PublicPictures,
    /// 全員のビデオ。
    PublicVideos,
    /// Windows の資源。
    Resources,
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
