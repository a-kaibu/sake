//! モジュールのハンドル (kernel32 の `GetModuleHandleA`・`GetModuleHandleW`・`GetModuleHandleExW`)。
//!
//! 名前は大文字と小文字を区別せずに、読み込んだモジュール (実行ファイルと、ゲストの中で動く DLL) の
//! ファイルの名前と比べる。拡張子の無い名前には ".dll" を足し、終わりの "." は拡張子が無い印として
//! 外す。見つからなければ NULL と ERROR_MOD_NOT_FOUND。互換層が関数の表で作る DLL (kernel32 など) は
//! ゲストのメモリに像が無いので、その名前は扱わない (guest/modules.golden)。

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;

use sake::win::portable::HandleOut;
use sake_num::{Absent, OrAbsent as _};
use sake::win::args::Flags;
use sake::win::cases::Kernel32Case;
use sake::win::{Reply, USER_LAST, abi, access_violation};
use sake::win::abi::Guest;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::error::WinError;
use sake::end::End;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use sake::win::kernel32::{Kernel32, needs};
use crate::dynamic::counts::count_found;

/// モジュールのハンドルの関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "GetModuleHandleA", portable get_module_handle_a),
    api!(Kernel32, "GetModuleHandleW", portable get_module_handle_w),
    api!(Kernel32, "GetModuleHandleExW", portable get_module_handle_ex_w),
];

/// 名前の長さの上限 (MAX_PATH、0 を含まない)。
const MAX_NAME: usize = 260;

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
