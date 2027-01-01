//! モジュールのハンドル (kernel32 の `GetModuleHandleA`・`GetModuleHandleW`・`GetModuleHandleExW`)。
//!
//! 名前は大文字と小文字を区別せずに、読み込んだモジュール (実行ファイルと、ゲストの中で動く DLL) の
//! ファイルの名前と比べる。拡張子の無い名前には ".dll" を足し、終わりの "." は拡張子が無い印として
//! 外す。見つからなければ NULL と ERROR_MOD_NOT_FOUND。互換層が関数の表で作る DLL (kernel32 など) は
//! ゲストのメモリに像が無いので、その名前は扱わない (guest/modules.golden)。

use std::borrow::Cow;

use sake_num::{Absent, OrAbsent as _};

use crate::win::cases::Kernel32Case;
use crate::win::api::{At, unsupported};
use crate::win::error::WinError;
use crate::win::modules::{DLL_SUFFIX, file_name, runtime};
use crate::win::{Env, Reply, Windows};
use crate::end::End;

/// 名前を、比べるファイルの名前 (小文字) にする。
///
/// # 契約
/// - 後: 終わりが "." ならそれを外した小文字の名前 (拡張子を足さない)、そうでなければ [`file_name`] の名前 @test(sake::guests modules::the_default_host_matches_windows)
#[must_use]
pub fn compared(name: &str) -> Cow<'_, str> {
    match name.strip_suffix('.') {
        Some(bare) if bare.bytes().any(|byte| byte.is_ascii_uppercase()) => bare.to_ascii_lowercase().into(),
        Some(bare) => bare.into(),
        None => file_name(name),
    }
}

/// [`compared`] した名前を置く所。MAX_PATH の名前に拡張子を足してもたいてい収まる。
type Folded = smallvec::SmallVec<[u8; 64]>;

/// [`compared`] と同じ名前。64 バイトまでの名前は `folded` に作り、確保しない。
///
/// # 契約
/// - 後: `compared(name)` と同じ文字列 @test(a_stored_name_matches_exactly_the_compared_name)
fn compared_into<'a>(name: &'a str, folded: &'a mut Folded) -> Cow<'a, str> {
    let (bare, suffix) = split_name(name);
    folded.clear();
    folded.extend(bare.bytes().chain(suffix.bytes()).map(|byte| byte.to_ascii_lowercase()));
    match core::str::from_utf8(folded) {
        Ok(text) => Cow::Borrowed(text),
        // ASCII の大文字を小文字にしても UTF-8 は崩れないので、来ない。
        Err(_) => compared(name),
    }
}

/// 書かれた名前を、残す部分と足す拡張子に分ける。
fn split_name(written: &str) -> (&str, &'static str) {
    match written.strip_suffix('.') {
        Some(bare) => (bare, ""),
        None => (written, if written.contains('.') { "" } else { DLL_SUFFIX }),
    }
}

/// 覚えている名前 `stored` が、書かれた名前 `written` の [`compared`] と同じか。名前の文字列は作らない。
///
/// # 契約
/// - 後: `stored == compared(written)` @test(a_stored_name_matches_exactly_the_compared_name)
#[must_use]
fn names_module(stored: &str, written: &str) -> bool {
    let (bare, suffix) = split_name(written);
    stored.len() == bare.len().saturating_add(suffix.len()) && stored.bytes().eq(bare.bytes().chain(suffix.bytes()).map(|byte| byte.to_ascii_lowercase()))
}

impl Windows {
    /// 名前のモジュールの基底。
    ///
    /// # 契約
    /// - 拒む: [`settled_path`] でないパスを含む名前と、読み込んだ表の DLL が測った組 ([`Kernel32::unloaded_is_absent`]) でなく、読み込まれている DLL の集まり ([`Windows::present_modules`]) も分からないときの読み込んでいない互換層が作る DLL・KnownDLLs の名前、
    ///   クラスだけの DLL を読み込んだ後の、読み込まれないと測っていないシステムの DLL の名前は `Unsupported`
    /// - 後: 完全な名前なら [`Windows::module_at`]。名前だけなら、実行ファイルのファイルの名前なら実行ファイルの基底、読み込んだ DLL ならその基底、読み込んだ表の DLL ならそのハンドル、どれでもなければ (読み込んでいない表の DLL も) `None` @test(sake::guests modules::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut Env, &str, &str) -> Result<Option<u32>, End>)]
    pub(in crate::win) fn module_named(&mut self, env: &mut Env<'_>, api: &'static str, name: &str) -> Result<Option<u32>, End> {
        if name.contains(['\\', '/']) {
            return if settled_path(name) { Ok(self.module_at(&with_extension(name))) } else { Err(unsupported(api, Kernel32Case::NameWithPath)) };
        }
        if let Some(loaded) = self.core.modules.iter().find(|loaded| names_module(&loaded.name, name)) {
            return Ok(Some(loaded.base));
        }
        let mut folded = Folded::new();
        let wanted = compared_into(name, &mut folded);
        if self.own.kernel32.class_dll_runtime(module_stem(&wanted)) {
            return Err(unsupported(api, Kernel32Case::ClassDllCompanionLookup));
        }
        if self.exe_file_name().eq_ignore_ascii_case(&wanted) {
            return Ok(Some(self.core.image_base));
        }
        let stem = module_stem(&wanted);
        // 他の DLL や動作と一緒に読み込まれた DLL (guest/procmods.golden の user32 の後の gdi32 など)。
        // C のランタイム (msvcrt.dll など) は、Windows では実行ファイルと同じ所でなく OS のディレクトリのものが一緒に読み込まれる。
        let system = runtime(&wanted).is_some() || !self.beside_exe(&wanted);
        if system && !self.table_loaded(stem) && self.companion(stem) {
            return self.present_handle(env, stem).map(Some);
        }
        if !self.beside_exe(&wanted) && (served(stem) || self.own.kernel32.table_modules.contains_key(stem)) {
            // 読み込んだ後に全て放した表の DLL は、読み込んでいない。
            if self.own.kernel32.table_modules.contains_key(stem) {
                return self.table_handle(env, stem);
            }
            // 読み込んでいない DLL は、読み込んだ表の DLL が測った組だけか、読み込まれている DLL の集まりが分かれば無い
            // (guest/loadexw.golden の start.user32.dll、guest/procmods.golden の start など)。
            return match unloaded(self.own.kernel32.unloaded_is_absent(stem) || self.present_modules().is_ok()) {
                Unloaded::Absent => Ok(None),
                Unloaded::Refused => Err(unsupported(api, Kernel32Case::UnloadedBuiltinDll)),
            };
        }
        if !self.beside_exe(&wanted) && Self::known_dll(&wanted) {
            return match unloaded(self.own.kernel32.unloaded_is_absent(stem) || self.present_modules().is_ok()) {
                Unloaded::Absent => Ok(None),
                Unloaded::Refused => Err(unsupported(api, Kernel32Case::BuiltinDllName)),
            };
        }
        if !self.beside_exe(&wanted) && Self::absent_dll(&wanted).is_none() && self.own.kernel32.class_dll_may_load(stem) {
            return Err(unsupported(api, Kernel32Case::ClassDllCompanionLookup));
        }
        Ok(None)
    }

    /// 完全な名前 `path` の、読み込んだモジュールの基底。
    ///
    /// # 契約
    /// - 拒む: 読み込んでいなければ `None`
    /// - 後: 大文字と小文字を区別せずにパスが等しい実行ファイルか読み込んだゲストの DLL の基底 @test(sake::guests loadplug::the_default_host_matches_windows)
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
#[must_use]
pub fn with_extension(text: &str) -> String {
    if let Some(bare) = text.strip_suffix('.') {
        return bare.to_owned();
    }
    let last = text.rsplit(['\\', '/']).next().absent(Absent::Empty, text);
    if last.contains('.') { text.to_owned() } else { format!("{text}.DLL") }
}

/// 名前が、これ以上たどらずに一つのファイルを指す完全な名前か: `C:\` で始まり、区切りは `\` だけで、空・`.`・`..` の部分も
/// `.` か空白で終わるディレクトリも無く、システムのディレクトリ (`C:\Windows`) の外にある。
///
/// # 契約
/// - 後: 上のとおりなら真 @test(settled_paths_name_one_file)
fn settled_path(name: &str) -> bool {
    let mut parts = name.split('\\');
    let drive = parts.next().absent_default(Absent::Empty);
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
pub enum Unloaded {
    /// 無い (NULL と ERROR_MOD_NOT_FOUND)。
    Absent,
    /// 他の DLL が一緒に読み込んだかを測っていないので扱わない。
    Refused,
}

/// 読み込んでいない互換層の DLL・KnownDLLs の名前を GetModuleHandle で引いた答え。
///
/// # 契約
/// - 後: 読み込んだ表の DLL が測った組だけなら無い、他は扱わない @kani(module_lookup_decisions)
#[must_use]
pub const fn unloaded(only_measured: bool) -> Unloaded {
    if only_measured { Unloaded::Absent } else { Unloaded::Refused }
}

/// 互換層が名前 `module` の DLL を作るか ([`crate::win::api::Dll`] にあるか、読み込みとウィンドウのクラスだけを作る
/// [`super::dynamic::CLASS_DLLS`] の DLL か、読み込みと名前だけを作る [`super::dynamic::NAMED_DLLS`] の DLL か)。
///
/// # 契約
/// - 後: `module` が関数かインターフェイスを作る DLL か、クラスだけの DLL か、名前だけの DLL なら true @test(sake::guests loaddx43::the_default_host_matches_windows) @test(sake::guests modules::the_default_host_matches_windows) @test(sake::guests loadpairs::the_default_host_matches_windows) @test(sake::guests richedit::the_default_host_matches_windows) @test(sake::guests loaddmo::the_default_host_matches_windows)
#[must_use]
pub fn served(module: &str) -> bool {
    crate::win::api::Dll::named(module).is_some()
        || super::dynamic::CLASS_DLLS.iter().any(|class| class.name == module)
        || super::dynamic::named_dll(module).is_some()
}

/// ".dll" を外した名前 (互換層の関数の表の DLL の名前)。
///
/// # 契約
/// - 後: 終わりの ".dll" を外した名前。無ければそのまま @test(sake::guests modules::the_default_host_matches_windows)
#[must_use]
pub fn module_stem(name: &str) -> &str {
    name.strip_suffix(".dll").absent(Absent::NotFound, name)
}

/// [`module_stem`] の逆: 表の DLL の名前 `stem` のファイルの名前。拡張子が .dll でない DLL ([`super::dynamic::NAMED_DLLS`] の
/// ksproxy.ax) の名前は拡張子を持ったまま、他 (kernel.appcore など) は ".dll" を外してある。
///
/// # 契約
/// - 後: .ax で終わる名前はそのまま、他は ".dll" を足した名前 @test(module_files_are_the_inverse_of_stems)
#[must_use]
pub fn module_file(stem: &str) -> String {
    match stem.rsplit_once('.') {
        Some((_, "ax")) => stem.to_owned(),
        _ => [stem, ".dll"].concat(),
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{compared, compared_into, names_module};
    use super::module_file;
    use super::module_stem;
    use super::served;
    use super::settled_path;
    use super::with_extension;

    /// 名前を測ったどの DLL も、名前からファイルの名前を作って戻せる。関数の無い DLL は名前を測ったものだけを作る。
    #[test]
    fn module_files_are_the_inverse_of_stems() {
        for (stem, _) in crate::win::exports::WINDOWS_EXPORTS {
            assert_eq!(module_stem(&module_file(stem)), stem);
        }
        assert_eq!(module_file("ksproxy.ax"), "ksproxy.ax");
        assert_eq!(module_file("kernel.appcore"), "kernel.appcore.dll");
        for stem in crate::win::kernel32::dynamic::NAMED_DLLS.map(|dll| dll.name) {
            assert!(served(stem), "{stem}");
            assert!(crate::win::api::Dll::named(stem).is_none(), "{stem} は関数の表を持つ");
            assert_eq!(crate::win::exports::exported(stem, "sake_no_such_function"), Some(false), "{stem} の名前を測っていない");
        }
        assert!(!served("ksproxy"));
    }

    proptest! {
        /// 名前の文字列を作らない比べ方は、[`compared`] した名前との一致と同じ答えを返す。
        #[test]
        fn a_stored_name_matches_exactly_the_compared_name(stored in "[a-cA-C.é]{0,8}", written in "[a-cA-C.é]{0,8}") {
            prop_assert_eq!(names_module(&stored, &written), stored == compared(&written).as_ref());
            prop_assert!(names_module(&compared(&written), &written));
            prop_assert_eq!(compared_into(&written, &mut super::Folded::new()), compared(&written));
        }
    }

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

}
