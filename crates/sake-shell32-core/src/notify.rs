//! 通知領域のアイコンの登録 (`Shell_NotifyIcon`)。sake の通知領域は描かないので、利用者の操作と吹き出しの通知は起きず、
//! 呼び手に見えるのは登録の成否。
//!
//! Windows 実機 (guest/trayicon.golden・x64trayicon.golden) で測った規則:
//! - アイコンは `NIF_GUID` があれば GUID、無ければウィンドウと番号で区別する。違う方では引けない。
//! - 登録は在るウィンドウ (デスクトップも) と、登録の無い鍵だけ。変更・削除・焦点・版は登録した鍵だけで、ウィンドウを壊した後も残る。
//! - 版は 0・3・4。5 以上と 4 を超える指図は失敗。
//! - 成ると最後のエラーは 0、失敗は `E_FAIL`。データが NULL なら `ERROR_INVALID_PARAMETER`。

pub mod calls;
#[cfg(test)]
mod tests;

use sake_ordered::BTreeSet;
use sake_save::Save;

use crate::cases::Shell32Case;

/// アイコンを区別するもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Key {
    /// `NIF_GUID` の GUID。
    Guid([u8; 16]),
    /// ウィンドウと番号。
    Window(u32, u32),
}

/// `Shell_NotifyIcon` の指図。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// `NIM_ADD`。ウィンドウが在るか。
    Add {
        /// 登録するウィンドウが在るか。
        window: bool,
    },
    /// `NIM_MODIFY` と `NIM_SETFOCUS`。
    Touch,
    /// `NIM_DELETE`。
    Delete,
    /// `NIM_SETVERSION` と版。
    Version(u32),
}

/// 登録したアイコン。
#[derive(Debug, Default, Save)]
pub struct Icons {
    registered: BTreeSet<Key>,
}

impl Icons {
    /// `key` が登録してあるか。
    #[must_use]
    pub fn contains(&self, key: Key) -> bool {
        self.registered.contains(&key)
    }

    /// `key` のアイコンへの指図が成るか。
    ///
    /// # 契約
    /// - 拒む: 1 と 2 の版
    /// - 後: 登録は在るウィンドウの新しい鍵だけ、他は登録した鍵だけで成る @test(prop_icons_behave_as_a_set)
    ///
    /// # Errors
    /// 測っていない版。
    pub fn apply(&mut self, command: Command, key: Key) -> Result<bool, Shell32Case> {
        Ok(match command {
            Command::Add { window } => window && self.registered.insert(key),
            Command::Touch | Command::Version(0 | 3 | 4) => self.contains(key),
            Command::Delete => self.registered.remove(&key),
            Command::Version(1 | 2) => return Err(Shell32Case::UnmeasuredIconVersion),
            Command::Version(_) => false,
        })
    }
}
