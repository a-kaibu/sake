//! キーを開く関数 (RegOpenKeyA・RegOpenKeyExA と W 版)。

#[cfg(test)]
mod tests;

use sake_winapi::encoding::Encoding;
use sake_kernel32_core::handles::key::{KeyId, MAXIMUM_ALLOWED};
use sake_winapi::args::{AccessMask, Hkey, Options};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt};

use crate::answers::{View, empty_name_handle, view_of};
use crate::cases::RegistryCase;
use crate::keys::{Form, Keys, Opened, PREDEFINED_FIRST, Stop, finish, refused};
use crate::names::{BACKSLASH, Spelling, walk};
use crate::tree::{Node, Root};

impl Keys<'_> {
    /// 見え方 `view` で、開いたキー `from` の代わりに名前をたどり始めるキー。両方の見え方は ERROR_INVALID_PARAMETER。
    pub(crate) fn viewed(&mut self, view: View, from: KeyId) -> Result<KeyId, WinError> {
        match view {
            View::Own => Ok(from),
            View::Machine64 => Ok(self.root(Root::Machine64)),
            View::Machine32 => Ok(self.root(Root::Machine)),
            View::Both => Err(WinError::INVALID_PARAMETER),
        }
    }

    /// 引数のキー。キーでないハンドルは受け取り先を NULL にして ERROR_INVALID_HANDLE。
    pub(crate) fn opened_into(&mut self, key: Hkey, result: HandleOut) -> Result<Opened, Stop> {
        self.resolve(key)?.ok_or_else(|| self.cleared(result, WinError::INVALID_HANDLE))
    }

    /// 値を読む、開いたキーの下の副キー `name`。副キーが空なら値を読む権利の無いハンドルは ERROR_ACCESS_DENIED、無ければ ERROR_FILE_NOT_FOUND。
    pub(crate) fn below(&self, Opened { id, rights }: Opened, name: &[u16]) -> Result<&Node, Stop> {
        if name.is_empty() && !rights.query() {
            return Err(Stop::Told(WinError::ACCESS_DENIED));
        }
        let id = walk(self.registry, id, name, Spelling::Open)?.ok_or(Stop::Told(WinError::FILE_NOT_FOUND))?;
        Ok(self.node(id)?)
    }

    /// 名前の先のキーを権利 `access` で開いて `result` に書く。無ければ `result` を NULL にして ERROR_FILE_NOT_FOUND。
    fn open_named(&mut self, from: KeyId, name: &[u16], (access, result): (AccessMask, HandleOut)) -> Result<(), Stop> {
        let Some(id) = walk(self.registry, from, name, Spelling::Open)? else { return Err(self.cleared(result, WinError::FILE_NOT_FOUND)) };
        self.hand_out(id, access, result)?;
        Ok(())
    }
}

/// `RegOpenKeyEx(キー, 名前, options, access, 結果)`。
///
/// # 契約
/// - 拒む: 0・REG_OPTION_VOLATILE・REG_OPTION_OPEN_LINK のほかの options、[`view_of`] の拒む WOW64 の見え方、A 版で空の名前で予め決まったキーを開く、W 版の先頭が `\` の名前
///   (どちらも Windows で測っていない)、読めない名前、[`walk`] の拒む名前、書けない受け取り先
/// - 後: 名前の先のキーを `access` の権利で開いて `*result` にハンドルを書き 0 (終わりの `\` と続いた `\\` は飛ばす。空か NULL の名前は、
///   予め決まったキーならそのハンドルをそのまま、開いたキーなら同じキーの新しいハンドル)。失敗は `*result` を NULL にして、名前が無ければ
///   ERROR_FILE_NOT_FOUND、キーでないハンドルは ERROR_INVALID_HANDLE、先頭が `\` の名前は ERROR_BAD_PATHNAME、KEY_WOW64_64KEY と
///   KEY_WOW64_32KEY の両方は ERROR_INVALID_PARAMETER @test(a_created_key_opens_by_any_spelling)
///   @test(sake::guests wincurver::the_default_host_matches_windows) @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regslash::the_default_host_matches_windows) @test(sake::guests regw::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn reg_open_key_ex<F: Form>(mut keys: Keys<'_>, args: (Hkey, Va, Options, AccessMask, HandleOut)) -> Result<Answer, Halt> {
    finish(open_ex(&mut keys, F::ENCODING, args))
}

/// [`reg_open_key_ex`] の中身。
fn open_ex(keys: &mut Keys<'_>, chars: Encoding, (key, name, options, access, result): (Hkey, Va, Options, AccessMask, HandleOut)) -> Result<(), Stop> {
    // REG_OPTION_VOLATILE (1) と REG_OPTION_OPEN_LINK (8) は、リンクでないキーを開くのに何も変えない (guest/regvolatile.golden)。
    if !matches!(options.0, 0 | 1 | 8) {
        return Err(refused(RegistryCase::UnmeasuredOpenOptions).into());
    }
    let view = view_of(key, access).ok_or_else(|| refused(RegistryCase::Wow64KeyView))?;
    let name = keys.name(chars, name)?;
    if chars == Encoding::Ansi && name.is_empty() && key.0 >= PREDEFINED_FIRST {
        return Err(refused(RegistryCase::PredefinedKeyEmptyName).into());
    }
    let from = keys.opened_into(key, result)?.id;
    if name.is_empty()
        && let Some(same) = empty_name_handle(key.0)
    {
        return Ok(keys.put_handle(result, same)?);
    }
    // `\` だけの名前も含む (guest/regslash.golden の lead_*・slash_only・two_slashes)。W 版は測っていないので `walk` が止める。
    if chars == Encoding::Ansi && name.first() == Some(&BACKSLASH) {
        return Err(keys.cleared(result, WinError::BAD_PATHNAME));
    }
    let from = keys.viewed(view, from).map_err(|error| keys.cleared(result, error))?;
    keys.open_named(from, &name, (access, result))
}

/// `RegOpenKey(キー, 名前, 結果)`: 全ての権利で開く。
///
/// # 契約
/// - 拒む: 読めない名前、[`walk`] の拒む名前、書けない受け取り先
/// - 後: 空か NULL の名前は、渡されたハンドルをそのまま `*result` に書く。他は [`reg_open_key_ex`] と同じ
///   @test(a_created_key_opens_by_any_spelling) @test(sake::guests regopen::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn reg_open_key<F: Form>(mut keys: Keys<'_>, args: (Hkey, Va, HandleOut)) -> Result<Answer, Halt> {
    finish(open(&mut keys, F::ENCODING, args))
}

/// [`reg_open_key`] の中身。
fn open(keys: &mut Keys<'_>, chars: Encoding, (key, name, result): (Hkey, Va, HandleOut)) -> Result<(), Stop> {
    let name = keys.name(chars, name)?;
    let from = keys.opened_into(key, result)?.id;
    if name.is_empty() {
        return Ok(keys.put_handle(result, key.0)?);
    }
    keys.open_named(from, &name, (AccessMask(MAXIMUM_ALLOWED), result))
}
