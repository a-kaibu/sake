//! モジュールのハンドル (kernel32 の `GetModuleHandleA`・`GetModuleHandleW`・`GetModuleHandleExW`)。
//!
//! 名前は大文字と小文字を区別せずに、読み込んだモジュール (実行ファイルと、ゲストの中で動く DLL) の
//! ファイルの名前と比べる。拡張子の無い名前には ".dll" を足し、終わりの "." は拡張子が無い印として
//! 外す。見つからなければ NULL と ERROR_MOD_NOT_FOUND。互換層が関数の表で作る DLL (kernel32 など) は
//! ゲストのメモリに像が無いので、その名前は扱わない (guest/modules.golden)。

use crate::win::portable::HandleOut;
use sake_num::{Absent, OrAbsent as _};

use crate::win::args::Flags;
use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, At, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::modules::{file_name, runtime};
use crate::win::{Env, Reply, Windows, access_violation, USER_LAST};
use crate::end::End;
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::dynamic::count_found;
use crate::win::kernel32::needs;

/// モジュールのハンドルの関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "GetModuleHandleA", portable get_module_handle_a),
    api!(Kernel32, "GetModuleHandleW", portable get_module_handle_w),
    api!(Kernel32, "GetModuleHandleExW", portable get_module_handle_ex_w),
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
        None => file_name(name).into_owned(),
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
        if self.own.kernel32.class_dll_runtime(module_stem(&wanted)) {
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
        if !self.beside_exe(&wanted) && (served(&stem) || self.own.kernel32.table_modules.contains_key(&stem)) {
            // 読み込んだ後に全て放した表の DLL は、読み込んでいない。
            if self.own.kernel32.table_modules.contains_key(&stem) {
                return self.table_handle(env, &stem);
            }
            // 読み込んでいない DLL は、読み込んだ表の DLL が測った組だけか、読み込まれている DLL の集まりが分かれば無い
            // (guest/loadexw.golden の start.user32.dll、guest/procmods.golden の start など)。
            return match unloaded(self.own.kernel32.unloaded_is_absent(&stem) || self.present_modules(api).is_ok()) {
                Unloaded::Absent => Ok(None),
                Unloaded::Refused => Err(unsupported(api, Kernel32Case::UnloadedBuiltinDll)),
            };
        }
        if !self.beside_exe(&wanted) && Self::known_dll(&wanted) {
            return match unloaded(self.own.kernel32.unloaded_is_absent(&stem) || self.present_modules(api).is_ok()) {
                Unloaded::Absent => Ok(None),
                Unloaded::Refused => Err(unsupported(api, Kernel32Case::BuiltinDllName)),
            };
        }
        if !self.beside_exe(&wanted) && Self::absent_dll(&wanted).is_none() && self.own.kernel32.class_dll_may_load(&stem) {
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
pub(in crate::win::kernel32) fn with_extension(text: &str) -> String {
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
///
/// 篩型で絞らない: 名前はどの長さでも (形を見るだけ)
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
pub(in crate::win) const fn unloaded(only_measured: bool) -> Unloaded {
    if only_measured { Unloaded::Absent } else { Unloaded::Refused }
}

/// 互換層が名前 `module` の DLL を作るか ([`crate::win::api::Dll`] にあるか、読み込みとウィンドウのクラスだけを作る
/// [`super::dynamic::CLASS_DLLS`] の DLL か、読み込みと名前だけを作る [`super::dynamic::NAMED_DLLS`] の DLL か)。
///
/// # 契約
/// - 後: `module` が関数かインターフェイスを作る DLL か、クラスだけの DLL か、名前だけの DLL なら true @test(sake::guests loaddx43::the_default_host_matches_windows) @test(sake::guests modules::the_default_host_matches_windows) @test(sake::guests loadpairs::the_default_host_matches_windows) @test(sake::guests richedit::the_default_host_matches_windows) @test(sake::guests loaddmo::the_default_host_matches_windows)
pub(in crate::win) fn served(module: &str) -> bool {
    crate::win::api::Dll::named(module).is_some()
        || super::dynamic::CLASS_DLLS.iter().any(|class| class.name == module)
        || super::dynamic::named_dll(module).is_some()
}

/// ".dll" を外した名前 (互換層の関数の表の DLL の名前)。
///
/// # 契約
/// - 後: 終わりの ".dll" を外した名前。無ければそのまま @test(sake::guests modules::the_default_host_matches_windows)
pub(in crate::win) fn module_stem(name: &str) -> &str {
    name.strip_suffix(".dll").absent(Absent::NotFound, name)
}

/// [`module_stem`] の逆: 表の DLL の名前 `stem` のファイルの名前。拡張子が .dll でない DLL ([`super::dynamic::NAMED_DLLS`] の
/// ksproxy.ax) の名前は拡張子を持ったまま、他 (kernel.appcore など) は ".dll" を外してある。
///
/// # 契約
/// - 後: .ax で終わる名前はそのまま、他は ".dll" を足した名前 @test(module_files_are_the_inverse_of_stems)
pub(in crate::win) fn module_file(stem: &str) -> String {
    match stem.rsplit_once('.') {
        Some((_, "ax")) => stem.to_owned(),
        _ => [stem, ".dll"].concat(),
    }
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn get_module_handle_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (Va,)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "GetModuleHandleA";
    if name.get() == 0 {
        return Ok(Reply::Return(ctx.core().image_base));
    }
    let text = match abi::read_c_string(ctx.process(), ctx.env(), name, MAX_NAME.saturating_add(1)).or_fault()? {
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
pub fn read_wide_name(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: Va) -> Result<Result<String, Reply>, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn get_module_handle_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (Va,)) -> Result<Reply, End> {
    const API: &str = "GetModuleHandleW";
    if name.get() == 0 {
        return Ok(Reply::Return(ctx.core().image_base));
    }
    let text = match read_wide_name(ctx, API, name)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    let found = needs::module_named(ctx, API, &text)?;
    needs::module_reply(ctx, found)
}

/// GetModuleHandleExW の旗。
const PIN: u32 = 1;
const UNCHANGED_REFCOUNT: u32 = 2;
const FROM_ADDRESS: u32 = 4;
/// 測った最大の旗。
const LAST_MEASURED_FLAGS: u32 = 8;

/// 見つけたモジュールの読み込んだ数の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counting {
    /// 一つ増やす (旗 0)。
    Added,
    /// プロセスの終わりまで放さない (GET_MODULE_HANDLE_EX_FLAG_PIN)。
    Pinned,
    /// 変えない (GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT)。
    Unchanged,
}

/// GetModuleHandleExW が引く物。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sought {
    /// 実行ファイル (名前が NULL)。
    Exe,
    /// 名前のモジュール。
    Name,
    /// アドレスを含むモジュール。
    Address,
}

/// GetModuleHandleExW の旗と名前の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExRequest {
    /// NULL を書いて FALSE と ERROR_INVALID_PARAMETER。
    Invalid,
    /// この物を引き、見つけたらこのとおり数える。
    Find(Sought, Counting),
    /// 測っていない旗。
    Unmeasured,
}

/// 旗 `flags` と名前 (かアドレス) `name` の GetModuleHandleExW の答え。
///
/// # 契約
/// - 後: 8 より大きい旗は `Unmeasured`。8、PIN と UNCHANGED_REFCOUNT の組、FROM_ADDRESS で NULL のアドレスは `Invalid`。他は FROM_ADDRESS ならアドレス、名前が NULL なら実行ファイル、そうでなければ名前を、旗の数え方で引く (guest/modex.golden の flags.*) @kani(module_ex_request_rules) @test(sake::guests modex::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗と名前はゲストの値で、u32 の全ての値をとる
const fn ex_request(flags: u32, name: u32) -> ExRequest {
    if flags > LAST_MEASURED_FLAGS {
        return ExRequest::Unmeasured;
    }
    let by_address = flags & FROM_ADDRESS != 0;
    if flags == LAST_MEASURED_FLAGS || by_address && name == 0 {
        return ExRequest::Invalid;
    }
    let counting = match (flags & PIN != 0, flags & UNCHANGED_REFCOUNT != 0) {
        (true, true) => return ExRequest::Invalid,
        (true, false) => Counting::Pinned,
        (false, true) => Counting::Unchanged,
        (false, false) => Counting::Added,
    };
    let sought = match (by_address, name == 0) {
        (true, _) => Sought::Address,
        (false, true) => Sought::Exe,
        (false, false) => Sought::Name,
    };
    ExRequest::Find(sought, counting)
}

/// 名前かアドレスのモジュールの基底を書き、旗のとおりに読み込んだ数を変える。
///
/// # 契約
/// - 拒む: 測っていない旗、互換層の DLL か境界の入口の中のアドレス、GetModuleHandleW が拒む名前、[`count_found`] の拒むものは `Unsupported`。読めない名前と書けない出力先はメモリ例外
/// - 後: 引く物は [`ex_request`]。見つかれば基底を書いて 1 で、最後のエラーは変えない。無ければ NULL を書いて 0 と ERROR_MOD_NOT_FOUND、誤った旗と名前は NULL を書いて 0 と ERROR_INVALID_PARAMETER @test(sake::guests modex::the_default_host_matches_windows) @test(sake::moduleowner measured_owner_results_match_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表の DLL のページを置くか、数えるか、出力先を書いた後で止まる
/// - 順序: 出力先を書いてから数え、最後のエラーを書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Flags, Va, HandleOut)) -> Result<Reply, End>)]
fn get_module_handle_ex_w(ctx: &mut Ctx<'_, '_, Kernel32>, (flags, name, output): (Flags, Va, HandleOut)) -> Result<Reply, End> {
    const API: &str = "GetModuleHandleExW";
    let found = match ex_request(flags.0, name.get()) {
        ExRequest::Unmeasured => return Err(unsupported(API, Kernel32Case::UnmeasuredModuleFlags)),
        ExRequest::Invalid => Err(WinError::INVALID_PARAMETER),
        ExRequest::Find(sought, counting) => {
            let base = match sought {
                Sought::Exe => Some(ctx.core().image_base),
                Sought::Name => {
                    let text = match read_wide_name(ctx, API, name)? {
                        Ok(text) => text,
                        Err(reply) => return Ok(reply),
                    };
                    needs::module_named(ctx, API, &text)?
                }
                Sought::Address => {
                    let image = ctx.core().guest_image_at(name.get()).map(|(base, _, _)| base);
                    if image.is_none() && name.get() > USER_LAST {
                        return Err(unsupported(API, Kernel32Case::AddressInBuiltinDll));
                    }
                    image
                }
            };
            base.map(|base| (base, counting)).ok_or(WinError::MOD_NOT_FOUND)
        }
    };
    let value = match &found {
        Ok((base, _)) => *base,
        Err(WinError { .. }) => 0,
    };
    if let Err(reply) = ctx.write_or_raise(output.at(), &output.encoded(value))? {
        return Ok(reply);
    }
    match found {
        Ok((base, counting)) => Ok(count_found(ctx, API, base, counting)?.absent(Absent::Declined, Reply::Return(TRUE))),
        Err(error) => ctx.fail(error, FALSE),
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::{Counting, ExRequest, Sought, ex_request, module_file, module_stem, served, settled_path, with_extension};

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
    fn flags_choose_what_to_find_and_how_to_count() {
        let address = 0x0040_1000;
        assert_eq!(ex_request(6, address), ExRequest::Find(Sought::Address, Counting::Unchanged));
        assert_eq!(ex_request(5, address), ExRequest::Find(Sought::Address, Counting::Pinned));
        assert_eq!(ex_request(0, address), ExRequest::Find(Sought::Name, Counting::Added));
        assert_eq!(ex_request(2, 0), ExRequest::Find(Sought::Exe, Counting::Unchanged));
        for (flags, name) in [(6, 0), (3, address), (7, address), (8, address)] {
            assert_eq!(ex_request(flags, name), ExRequest::Invalid);
        }
        for flags in [9, u32::MAX] {
            assert_eq!(ex_request(flags, address), ExRequest::Unmeasured);
        }
    }
}
