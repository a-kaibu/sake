//! WOW64 の見え方の印 (KEY_WOW64_32KEY・KEY_WOW64_64KEY) で、名前をたどり始めるキーを選ぶ。

use sake_winapi::args::{AccessMask, Hkey};
use sake_winapi::error::WinError;
use sake_winapi::step::Halt;

use crate::answers::{KEY_WOW64_32KEY, KEY_WOW64_64KEY, View, view_of};
use crate::cases::RegistryCase;
use crate::classes::Target;
use crate::keys::{Keys, refused};
use crate::names::BACKSLASH;
use crate::tree::{Root, folded, units};

#[cfg(test)]
mod tests;

impl Keys<'_> {
    /// キー `key` (番号は `from`) の下の `name` を、`access` の見え方でたどり始めるキー。両方の印は ERROR_INVALID_PARAMETER。
    ///
    /// HKEY_CURRENT_USER の下は、Software\Classes の他はどちらの見え方も同じキー。Software\Classes の下は見え方で別になるキーがあり、
    /// プロセスの幅と違う方の見え方は測っていないので止める。
    ///
    /// # 契約
    /// - 拒む: HKEY_CURRENT_USER の下でない開いたキーと他の予め決まったキーへの印、HKEY_CURRENT_USER の Software\Classes の下の、
    ///   プロセスの幅と違う見え方 @test(sake::guests regwowhandle::the_default_host_matches_windows) @test(sake::guests cpukey::the_default_host_matches_windows)
    ///
    /// # Errors
    ///
    /// 上の拒むもの。
    pub(crate) fn view_start(&mut self, key: Hkey, at: Target, (name, access): (&[u16], AccessMask)) -> Result<Result<Target, WinError>, Halt> {
        let (wide, narrow) = (access.0 & KEY_WOW64_64KEY != 0, access.0 & KEY_WOW64_32KEY != 0);
        if !wide && !narrow {
            return Ok(Ok(at));
        }
        // 重ねたキーの WOW64 の見え方は測っていない。
        let Target::Key(from) = at else { return Err(refused(RegistryCase::Wow64KeyView)) };
        let user = self.root(Root::User);
        let below_user = self.registry.path_from(user, from);
        let view = match (view_of(key, access), &below_user) {
            (Some(view), _) => view,
            (None, Some(_)) if wide && narrow => View::Both,
            (None, Some(_)) => View::Own,
            (None, None) => return Err(refused(RegistryCase::Wow64KeyView)),
        };
        let other_width = if self.word.is_wide() { narrow } else { wide };
        if view != View::Both
            && other_width
            && let Some(mut path) = below_user
        {
            for part in name.split(|unit| *unit == BACKSLASH) {
                if !part.is_empty() {
                    path.push(folded(part));
                }
            }
            if path.starts_with(&[folded(&units("Software")), folded(&units("Classes"))]) {
                return Err(refused(RegistryCase::Wow64KeyView));
            }
        }
        Ok(self.viewed(view, from).map(Target::Key))
    }
}
