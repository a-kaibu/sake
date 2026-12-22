//! モジュールのハンドル (kernel32 の `GetModuleHandleA`・`GetModuleHandleW`・`GetModuleHandleExW`)。
//!
//! 名前は大文字と小文字を区別せずに、読み込んだモジュール (実行ファイルと、ゲストの中で動く DLL) の
//! ファイルの名前と比べる。拡張子の無い名前には ".dll" を足し、終わりの "." は拡張子が無い印として
//! 外す。見つからなければ NULL と ERROR_MOD_NOT_FOUND。互換層が関数の表で作る DLL (kernel32 など) は
//! ゲストのメモリに像が無いので、その名前は扱わない (guest/modules.golden)。

use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, At, api, unsupported};
use crate::win::error::WinError;
use crate::win::modules::{file_name, runtime};
use crate::win::{Env, Reply, Windows, access_violation};
use crate::end::End;
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;

/// モジュールのハンドルの関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "GetModuleHandleA", get_module_handle_a),
    api!(Kernel32, "GetModuleHandleW", get_module_handle_w),
    api!(Kernel32, "GetModuleHandleExW", get_module_handle_ex_w),
];

/// 名前の長さの上限 (MAX_PATH、0 を含まない)。
const MAX_NAME: usize = 260;

/// 名前を、比べるファイルの名前 (小文字) にする。
///
/// # 契約
/// - 後: 終わりが "." ならそれを外した小文字の名前 (拡張子を足さない)、そうでなければ [`file_name`] の名前 @test(sake::guests modules::the_default_host_matches_windows)
pub(in crate::win) fn compared(name: &str) -> String {
    match name.strip_suffix('.') {
        Some(bare) => bare.to_ascii_lowercase(),
        None => file_name(name),
    }
}

impl Windows {
    /// 名前のモジュールの基底。
    ///
    /// # 契約
    /// - 拒む: [`settled_path`] でないパスを含む名前と、読み込んだ表の DLL が測った組 ([`Kernel32::unloaded_is_absent`]) でなく、読み込まれている DLL の集まり ([`Windows::present_modules`]) も分からないときの読み込んでいない互換層が作る DLL・KnownDLLs の名前、
    ///   クラスだけの DLL を読み込んだ後の、読み込まれないと測っていないシステムの DLL の名前は `Unsupported`
    /// - 後: 完全な名前なら [`Windows::module_at`]。名前だけなら、実行ファイルのファイルの名前なら実行ファイルの基底、読み込んだ DLL ならその基底、読み込んだ表の DLL ならそのハンドル、どれでもなければ (読み込んでいない表の DLL も) `None` @test(sake::guests modules::the_default_host_matches_windows)
    /// - 変える: self, env
    /// - 失敗: 変えうる env — 表の DLL のページを置く途中で止まる
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (探すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, &str, &str) -> Result<Option<u32>, End>)]
    pub(in crate::win) fn module_named(&mut self, env: &mut Env<'_>, api: &'static str, name: &str) -> Result<Option<u32>, End> {
        if name.contains(['\\', '/']) {
            return if settled_path(name) { Ok(self.module_at(&with_extension(name))) } else { Err(unsupported(api, Kernel32Case::NameWithPath)) };
        }
        let wanted = compared(name);
        if let Some(loaded) = self.core.modules.iter().find(|loaded| loaded.name == wanted) {
            return Ok(Some(loaded.base));
        }
        if self.kernel32.class_dll_runtime(module_stem(&wanted)) {
            return Err(unsupported(api, Kernel32Case::ClassDllCompanionLookup));
        }
        if self.exe_file_name().eq_ignore_ascii_case(&wanted) {
            return Ok(Some(self.core.image_base));
        }
        let stem = module_stem(&wanted).to_owned();
        // 他の DLL や動作と一緒に読み込まれた DLL (guest/procmods.golden の user32 の後の gdi32 など)。
        // C のランタイム (msvcrt.dll など) は、Windows では実行ファイルと同じ所でなく OS のディレクトリのものが一緒に読み込まれる。
        let system = runtime(&wanted).is_some() || !self.beside_exe(&wanted);
        if system && !self.table_loaded(&stem) && self.companion(&stem) {
            return self.present_handle(env, &stem).map(Some);
        }
        if !self.beside_exe(&wanted) && (served(&stem) || self.kernel32.table_modules.contains_key(&stem)) {
            // 読み込んだ後に全て放した表の DLL は、読み込んでいない。
            if self.kernel32.table_modules.contains_key(&stem) {
                return self.table_handle(env, &stem);
            }
            // 読み込んでいない DLL は、読み込んだ表の DLL が測った組だけか、読み込まれている DLL の集まりが分かれば無い
            // (guest/loadexw.golden の start.user32.dll、guest/procmods.golden の start など)。
            return match unloaded(self.kernel32.unloaded_is_absent(&stem) || self.present_modules(api).is_ok()) {
                Unloaded::Absent => Ok(None),
                Unloaded::Refused => Err(unsupported(api, Kernel32Case::UnloadedBuiltinDll)),
            };
        }
        if !self.beside_exe(&wanted) && Self::known_dll(&wanted) {
            return match unloaded(self.kernel32.unloaded_is_absent(&stem) || self.present_modules(api).is_ok()) {
                Unloaded::Absent => Ok(None),
                Unloaded::Refused => Err(unsupported(api, Kernel32Case::BuiltinDllName)),
            };
        }
        if !self.beside_exe(&wanted) && Self::absent_dll(&wanted).is_none() && self.kernel32.class_dll_may_load(&stem) {
            return Err(unsupported(api, Kernel32Case::ClassDllCompanionLookup));
        }
        Ok(None)
    }

    /// 完全な名前 `path` の、読み込んだモジュールの基底。
    ///
    /// # 契約
    /// - 拒む: 読み込んでいなければ `None`
    /// - 後: 大文字と小文字を区別せずにパスが等しい実行ファイルか読み込んだゲストの DLL の基底 @test(sake::guests loadplug::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 基底はどの番地でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &str) -> Option<u32>)]
    fn module_at(&self, path: &str) -> Option<u32> {
        if self.exe_path().eq_ignore_ascii_case(path) {
            return Some(self.core.image_base);
        }
        self.core.modules.iter().find(|loaded| loaded.path.eq_ignore_ascii_case(path)).map(|loaded| loaded.base)
    }

    /// 見つけた基底を返すか、NULL と ERROR_MOD_NOT_FOUND で失敗する。
    ///
    /// # 契約
    /// - 拒む: 最後のエラーを書けなければ失敗
    /// - 後: 見つかれば基底 (最後のエラーは変えない)、無ければ NULL と ERROR_MOD_NOT_FOUND @test(sake::guests modules::the_default_host_matches_windows)
    /// - 変える: env
    /// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &mut Env, At, Option<u32>) -> Result<Reply, End>)]
    pub(in crate::win) fn module_reply(&self, env: &mut Env<'_>, at: At, found: Option<u32>) -> Result<Reply, End> {
        match found {
            Some(base) => Ok(Reply::Return(base)),
            None => self.fail(env, at.thread, WinError::MOD_NOT_FOUND, 0),
        }
    }
}

/// 名前の最後の部分に `.` が無ければ `.DLL` を足し、`.` で終わればそれを外した名前。
///
/// # 契約
/// - 後: 上のとおり (最後の部分は最後の `\` か `/` の後) @test(settled_paths_name_one_file) @test(sake::guests loadplug::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&str) -> String)]
pub(in crate::win::kernel32) fn with_extension(text: &str) -> String {
    if let Some(bare) = text.strip_suffix('.') {
        return bare.to_owned();
    }
    let last = text.rsplit(['\\', '/']).next().unwrap_or(text);
    if last.contains('.') { text.to_owned() } else { format!("{text}.DLL") }
}

/// 名前が、これ以上たどらずに一つのファイルを指す完全な名前か: `C:\` で始まり、区切りは `\` だけで、空・`.`・`..` の部分も
/// `.` か空白で終わるディレクトリも無く、システムのディレクトリ (`C:\Windows`) の外にある。
///
/// # 契約
/// - 後: 上のとおりなら真 @test(settled_paths_name_one_file)
///
/// 篩型で絞らない: 名前はどの長さでも (形を見るだけ)
#[flux_rs::spec(fn(&str) -> bool)]
fn settled_path(name: &str) -> bool {
    let mut parts = name.split('\\');
    let drive = parts.next().unwrap_or_default();
    let rest: Vec<&str> = parts.collect();
    let Some((file, dirs)) = rest.split_last() else { return false };
    drive.eq_ignore_ascii_case("C:")
        && !name.contains('/')
        && !file.is_empty()
        && !file.trim_end_matches('.').is_empty()
        && dirs.iter().all(|dir| !dir.is_empty() && !dir.ends_with(['.', ' ']))
        && !rest.first().is_some_and(|first| first.eq_ignore_ascii_case("Windows"))
}

/// 読み込んでいない互換層の DLL・KnownDLLs の名前の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Unloaded {
    /// 無い (NULL と ERROR_MOD_NOT_FOUND)。
    Absent,
    /// 他の DLL が一緒に読み込んだかを測っていないので扱わない。
    Refused,
}

/// 読み込んでいない互換層の DLL・KnownDLLs の名前を GetModuleHandle で引いた答え。
///
/// # 契約
/// - 後: 読み込んだ表の DLL が測った組だけなら無い、他は扱わない @kani(module_lookup_decisions)
#[flux_rs::spec(fn(bool) -> Unloaded)]
pub(in crate::win) const fn unloaded(only_measured: bool) -> Unloaded {
    if only_measured { Unloaded::Absent } else { Unloaded::Refused }
}

/// 互換層が名前 `module` の DLL を作るか (関数の表に関数があるか、読み込みとウィンドウのクラスだけを作る
/// [`super::dynamic::CLASS_DLLS`] の DLL か)。
///
/// # 契約
/// - 後: どれかの表に `module` の関数があるか、クラスだけの DLL なら true @test(sake::guests modules::the_default_host_matches_windows) @test(sake::guests richedit::the_default_host_matches_windows)
pub(in crate::win) fn served(module: &str) -> bool {
    crate::win::api::Dll::named(module).is_some_and(|dll| dll.tables().iter().any(|apis| !apis.is_empty()))
        || super::dynamic::CLASS_DLLS.iter().any(|class| class.name == module)
}

/// ".dll" を外した名前 (互換層の関数の表の DLL の名前)。
///
/// # 契約
/// - 後: 終わりの ".dll" を外した名前。無ければそのまま @test(sake::guests modules::the_default_host_matches_windows)
pub(in crate::win) fn module_stem(name: &str) -> &str {
    name.strip_suffix(".dll").unwrap_or(name)
}

/// NULL は実行ファイルの基底、名前はそのモジュールの基底。
///
/// # 契約
/// - 拒む: 名前が読めなければ例外。260 バイトを超える名前、[`settled_path`] でないパスを含む名前、互換層が作る DLL の名前は `Unsupported`
/// - 後: 見つかれば基底、無ければ NULL と ERROR_MOD_NOT_FOUND @test(sake::window window::the_default_host_matches_windows) @test(sake::guests modules::the_default_host_matches_windows) @test(sake::guests dynamic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表の DLL のページを置くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn get_module_handle_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "GetModuleHandleA";
    if name == 0 {
        return Ok(Reply::Return(ctx.core().image_base));
    }
    let text = match abi::read_c_string(ctx.process(), ctx.env(), Va::new(name), MAX_NAME.saturating_add(1)).or_fault()? {
        Ok(Some(text)) => text,
        Ok(None) => return Err(unsupported(API, Kernel32Case::NameOver260Bytes)),
        Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
    };
    let Ok(text) = String::from_utf8(text) else {
        return Err(unsupported(API, Kernel32Case::NonAsciiName));
    };
    if !text.is_ascii() {
        return Err(unsupported(API, Kernel32Case::NonAsciiName));
    }
    let found = needs::module_named(ctx, API, &text)?;
    needs::module_reply(ctx, found)
}

/// UTF-16 の 0 で終わる名前を ASCII の文字列として読む (モジュールの名前)。
///
/// # 契約
/// - 拒む: 260 文字を超える名前と ASCII でない名前は `api` の `Unsupported`
/// - 後: 名前の文字列、読めなければアクセス違反の例外の答え @test(sake::guests modules::the_default_host_matches_windows) @test(sake::guests loadexw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
pub(super) fn read_wide_name(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: Va) -> Result<Result<String, Reply>, End> {
    let at = ctx.at();
    let text = match abi::read_wide(ctx.process(), ctx.env(), name, MAX_NAME.saturating_add(1)).or_fault()? {
        Ok(Some(text)) => text,
        Ok(None) => return Err(unsupported(api, Kernel32Case::NameOver260Chars)),
        Err(fault) => return Ok(Err(Reply::Raise(access_violation(at.eip, fault)))),
    };
    let ascii = text.ascii().ok_or(unsupported(api, Kernel32Case::NonAsciiName))?;
    Ok(Ok(ascii.into_iter().map(char::from).collect()))
}

/// `GetModuleHandleA` と同じく、名前を UTF-16 で受ける。
///
/// # 契約
/// - 拒む: 名前が読めなければ例外。260 文字を超える名前、ASCII でない名前、[`settled_path`] でないパスを含む名前、互換層が作る DLL の名前は `Unsupported`
/// - 後: 見つかれば基底、無ければ NULL と ERROR_MOD_NOT_FOUND @test(sake::guests modules::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表の DLL のページを置くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn get_module_handle_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (u32,)) -> Result<Reply, End> {
    const API: &str = "GetModuleHandleW";
    if name == 0 {
        return Ok(Reply::Return(ctx.core().image_base));
    }
    let text = match read_wide_name(ctx, API, Va::new(name))? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    let found = needs::module_named(ctx, API, &text)?;
    needs::module_reply(ctx, found)
}

/// アドレスによるモジュールの検索 (参照数は変えない) の、書き出す値と最後のエラー。
///
/// # 契約
/// - 拒む: 旗が 6 でない、またはアドレスが 0 なら None
/// - 後: 像の基底 (エラーなし)、像の外は 0 と ERROR_MOD_NOT_FOUND @test(address_reply_only_claims_the_observed_contract)
///
/// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
#[flux_rs::spec(fn(u32, u32, Option<u32>) -> Option<(u32, Option<WinError>)>)]
const fn address_module_reply(flags: u32, address: u32, base: Option<u32>) -> Option<(u32, Option<WinError>)> {
    if flags != 6 || address == 0 {
        return None;
    }
    Some(match base {
        Some(base) => (base, None),
        None => (0, Some(WinError::MOD_NOT_FOUND)),
    })
}

/// アドレスを含む、置いたゲスト PE のモジュールのハンドルを返す。
///
/// # 契約
/// - 拒む: 旗が 0x6 でないかアドレスが 0 なら End。書けない出力先は sake のメモリ例外
/// - 後: 像の中ならモジュールの基底を書き 1、最後のエラーは変えない。像の外なら NULL を書き 0 と ERROR_MOD_NOT_FOUND。参照数は変えない @test(sake::moduleowner measured_owner_results_match_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先を全部確かめてから書く。最後のエラーを書けないときは出力先を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_module_handle_ex_w(ctx: &mut Ctx<'_, '_, Kernel32>, (flags, address, output): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetModuleHandleExW";
    let base = ctx.core().guest_image_at(address).map(|(base, _, _)| base);
    let (value, error) = address_module_reply(flags, address, base).ok_or(unsupported(API, Kernel32Case::FlagsNot6OrZeroAddress))?;
    if let Err(reply) = ctx.write_or_raise(Va::new(output), &value.to_le_bytes())? {
        return Ok(reply);
    }
    match error {
        Some(error) => ctx.fail(error, 0),
        None => Ok(Reply::Return(1)),
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::{address_module_reply, settled_path, with_extension};
    use crate::win::error::WinError;

    #[test]
    fn settled_paths_name_one_file() {
        for name in ["C:\\a.dll", "c:\\dir\\a", "C:\\dir.x\\a.", "C:\\Windowsx\\a.dll"] {
            assert!(settled_path(name), "{name}");
        }
        for name in ["a.dll", "dir\\a.dll", "C:", "C:\\", "C:\\dir\\", "D:\\a.dll", "C:\\dir/a.dll", "C:\\.\\a.dll", "C:\\..\\a.dll", "C:\\\\a.dll", "C:\\dir.\\a.dll", "C:\\dir \\a.dll", "C:\\..", "C:\\WINDOWS\\a.dll", "\\\\?\\C:\\a.dll"] {
            assert!(!settled_path(name), "{name}");
        }
        assert_eq!(with_extension("C:\\dir.x\\a"), "C:\\dir.x\\a.DLL");
        assert_eq!(with_extension("C:\\dir\\a."), "C:\\dir\\a");
        assert_eq!(with_extension("a.bin"), "a.bin");
    }

    #[test]
    fn address_reply_only_claims_the_observed_contract() {
        let base = 0x0040_0000;
        let address = 0x0040_1000;
        assert_eq!(address_module_reply(6, address, Some(base)), Some((base, None)));
        assert_eq!(address_module_reply(6, 0x0001_1000, None), Some((0, Some(WinError::MOD_NOT_FOUND))));
        assert_eq!(address_module_reply(6, 0, Some(base)), None);
        for flags in [0, 1, 2, 4, 7, u32::MAX] {
            assert_eq!(address_module_reply(flags, address, Some(base)), None);
        }
    }
}
