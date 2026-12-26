//! kernel32 のアトム: プロセスの表 (AddAtom・FindAtom・GetAtomName・DeleteAtom・InitAtomTable) と、グローバルの表
//! (GlobalAddAtom・GlobalFindAtom・GlobalGetAtomName・GlobalDeleteAtom)。
//!
//! Windows 実機 (guest/atoms.golden・guest/atomsw.golden、1252 の CI) で測った規則:
//! - 二つの表は分かれていて、A 版と W 版は同じ表を使う。
//! - 名前のアトムは 0xC000 から番号を振り、続けて足すと 1 ずつ増える。消した番号は後に消したものから先に使い直す。
//! - 名前は ASCII の大文字と小文字だけを区別せずに比べ (é と É は別の名前)、最初に足したときの綴りを覚える。同じ名前を足すと参照の数が増え、
//!   消す関数は参照の数を減らして 0 で消す (どちらも 0 を返し、最後のエラーは変えない)。消えた番号は
//!   ERROR_INVALID_HANDLE で 0。
//! - "#10 進" の名前と MAKEINTATOM(n) は整数のアトム: 1 から 0xBFFF はその数 (表に足さない)、0 と 0xC000 以上は
//!   ERROR_INVALID_PARAMETER で 0。10 進は 32 ビットで溢れれば上の桁を捨てる ("#4294967303" は 7)。MAKEINTATOM(0) (NULL) は
//!   最後のエラーを変えずに 0。数字でない文字のある "#12a" と "#" は名前のアトム。
//! - 空の名前は ERROR_INVALID_NAME、255 文字を超える名前は ERROR_INVALID_PARAMETER で 0 (プロセスの表を探すときだけは
//!   ERROR_FILE_NOT_FOUND)。読めない名前は例外にならず ERROR_NOACCESS で 0 (guest/rawptr.golden)。
//! - 名前を読む関数の大きさと答えは表と文字の形で違う ([`copy_plan`])。
//! - グローバルの表は、user32.dll を読み込んでいないプロセス (窓の端末につながっていない) では、名前と名前のアトムの全てを
//!   ERROR_ACCESS_DENIED で断る。

#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent as _};
use sake_kernel32_core::atoms::{Atoms, FIRST_STRING_ATOM, NAME_MAX, Named, classify};
use sake::win::args::{DataLength, Scalar};
use sake::win::cases::Kernel32Case;
use kome::ProcessId;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, TRUE, api, unsupported};
use sake::win::error::{Side, WinError};
use sake::win::{Env, Reply, access_violation};
use sake_cpu::exec::MemFault;
use sake::end::End;
use sake::guest::{Va, len32};
use sake::win::ctx::{Ctx, FromArg};
use sake::win::kernel32::Kernel32;
use sake::run::CodePage;
use sake::win::kernel32::codepage;
use sake::win::kernel32::folders::Chars;
use sake::win::kernel32::needs::module_named;

/// アトムの関数。
pub static APIS: [Api; 15] = [
    api!(Kernel32, "AddAtomA", add_atom_a),
    api!(Kernel32, "AddAtomW", add_atom_w),
    api!(Kernel32, "DeleteAtom", delete_atom),
    api!(Kernel32, "FindAtomA", find_atom_a),
    api!(Kernel32, "FindAtomW", find_atom_w),
    api!(Kernel32, "GetAtomNameA", get_atom_name_a),
    api!(Kernel32, "GetAtomNameW", get_atom_name_w),
    api!(Kernel32, "GlobalAddAtomA", global_add_atom_a),
    api!(Kernel32, "GlobalAddAtomW", global_add_atom_w),
    api!(Kernel32, "GlobalDeleteAtom", global_delete_atom),
    api!(Kernel32, "GlobalFindAtomA", global_find_atom_a),
    api!(Kernel32, "GlobalFindAtomW", global_find_atom_w),
    api!(Kernel32, "GlobalGetAtomNameA", global_get_atom_name_a),
    api!(Kernel32, "GlobalGetAtomNameW", global_get_atom_name_w),
    api!(Kernel32, "InitAtomTable", init_atom_table),
];

/// アトムの表。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    /// プロセスの表。
    Local,
    /// グローバルの表。
    Global,
}

/// 引数のアトム。語の下の 16 ビットだけを使う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Atom(u16);


impl FromArg for Atom {
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    fn from_arg(raw: u32) -> Self {
        Self(u16::from_scalar(raw))
    }
}

/// アトムの名前の引数 `addr` を文字の形 `chars` (A 版はコードページ `code_page`) で読む。HIWORD が 0 なら MAKEINTATOM。
///
/// # 契約
/// - 拒む: 触れなければその `MemFault`。コードページ `code_page` に無い字の名前なら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 測った規則の読み方 (モジュールの説明) @test(the_atoms_scenario_translated_matches_windows) @test(sake::guests atomsw::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(ProcessId, &mut Env, &str, u32, (Chars, CodePage)) -> Result<Result<Named, MemFault>, End>)]
pub fn read_atom_name(process: ProcessId, env: &mut Env<'_>, api: &'static str, addr: u32, (chars, code_page): (Chars, CodePage)) -> Result<Result<Named, MemFault>, End> {
    if let Ok(value) = u16::try_from(addr) {
        return Ok(Ok(match value {
            0 => Named::Null,
            FIRST_STRING_ATOM.. => Named::Reserved,
            atom => Named::Integer(atom),
        }));
    }
    let text = match chars {
        // 二バイトの字だけの名前でも、最も長い名前より長いと分かるまで読む。
        Chars::Ansi => match abi::read_c_string(process, env, Va::new(addr), NAME_MAX.saturating_mul(2).saturating_add(1)).or_fault()? {
            Ok(Some(text)) => Some(codepage::wide(&text, code_page).ok_or(unsupported(api, Kernel32Case::AtomNameOutsideCodePage))?),
            Ok(None) => None,
            Err(fault) => return Ok(Err(fault)),
        },
        Chars::Wide => match abi::read_wide(process, env, Va::new(addr), NAME_MAX.saturating_add(1)).or_fault()? {
            Ok(wide) => wide.map(|wide| wide.units().to_vec()),
            Err(fault) => return Ok(Err(fault)),
        },
    };
    Ok(Ok(text.map(classify).absent(Absent::Omitted, Named::Long)))
}

/// 表 `scope` の名前のアトムを使えるか (グローバルの表は user32.dll を読み込んだプロセスだけ)。
///
/// # 契約
/// - 拒む: [`module_named`] の拒むもの
/// - 後: プロセスの表なら真、グローバルの表なら user32.dll を読み込んでいれば真 @test(sake::guests atomsw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`module_named`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Scope) -> Result<bool, End>)]
fn connected(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, scope: Scope) -> Result<bool, End> {
    match scope {
        Scope::Local => Ok(true),
        Scope::Global => Ok(module_named(ctx, api, "user32.dll")?.is_some()),
    }
}

/// 表 `scope` の借り。
///
/// # 契約
/// - 後: プロセスの表かグローバルの表 @test(sake::guests atomsw::the_default_host_matches_windows)
/// - 変える: ctx
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Scope) -> &mut Atoms)]
fn table<'c>(ctx: &'c mut Ctx<'_, '_, Kernel32>, scope: Scope) -> &'c mut Atoms {
    let dll = ctx.dll_mut();
    match scope {
        Scope::Local => &mut dll.local_atoms,
        Scope::Global => &mut dll.atoms,
    }
}

/// 名前の引数を取る関数の目的。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Purpose {
    /// 足す。
    Add,
    /// 探す。
    Find,
}

/// 表 `scope` を引く名前 `name` を読む。引くまでもなく答えの決まる名前は、その返事。
///
/// # 契約
/// - 拒む: [`read_atom_name`] と [`connected`] の拒むものは `End`。表を引かない名前は返事: 読めない名前は ERROR_NOACCESS (見張りなら STATUS_GUARD_PAGE_VIOLATION) で 0。NULL は 0、整数のアトムはその数 (最後のエラーは変えない)。整数のアトムにならない MAKEINTATOM は ERROR_INVALID_PARAMETER で 0。つながっていない表は ERROR_ACCESS_DENIED で 0 (探すときの空の名前は先に ERROR_INVALID_NAME)。空は ERROR_INVALID_NAME、長い名前と整数のアトムにならない "#10 進" は ERROR_INVALID_PARAMETER で 0 (プロセスの表を探すときの長い名前は ERROR_FILE_NOT_FOUND)
/// - 後: 表を引く名前 @test(the_atoms_scenario_translated_matches_windows) @test(sake::guests atomsw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Scope, Chars, u32, Purpose) -> Result<Result<Vec<u16>, Reply>, End>)]
fn wanted(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, scope: Scope, chars: Chars, name: u32, purpose: Purpose) -> Result<Result<Vec<u16>, Reply>, End> {
    let code_page = ctx.core().code_page;
    let named = match read_atom_name(ctx.process(), ctx.env(), api, name, (chars, code_page))? {
        Ok(named) => named,
        Err(fault) => return ctx.fail(WinError::of_buffer(fault, Side::Caught), 0).map(Err),
    };
    if named == Named::Empty && purpose == Purpose::Find {
        return ctx.fail(WinError::INVALID_NAME, 0).map(Err);
    }
    if name >> 16 != 0 && !connected(ctx, api, scope)? {
        return ctx.fail(WinError::ACCESS_DENIED, 0).map(Err);
    }
    let refused = match named {
        Named::Null => return Ok(Err(Reply::Return(0))),
        Named::Integer(atom) => return Ok(Err(Reply::Return(u32::from(atom)))),
        Named::Text(text) => return Ok(Ok(text)),
        Named::Empty => WinError::INVALID_NAME,
        Named::Long if scope == Scope::Local && purpose == Purpose::Find => WinError::FILE_NOT_FOUND,
        Named::Reserved | Named::ReservedText | Named::Long => WinError::INVALID_PARAMETER,
    };
    ctx.fail(refused, 0).map(Err)
}

/// 表 `scope` に名前 `name` を足す。
///
/// # 契約
/// - 拒む: [`wanted`] の拒む名前、番号が尽きるか参照の数があふれれば `End`
/// - 後: [`wanted`] の返事か、[`Atoms::add`] の番号 (最後のエラーは変えない) @test(the_atoms_scenario_translated_matches_windows) @test(sake::guests atomsw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Scope, Chars, u32) -> Result<Reply, End>)]
fn add(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, scope: Scope, chars: Chars, name: u32) -> Result<Reply, End> {
    match wanted(ctx, api, scope, chars, name, Purpose::Add)? {
        Ok(text) => {
            let atom = table(ctx, scope).add(&text).ok_or(unsupported(api, Kernel32Case::AtomsExhausted))?;
            Ok(Reply::Return(u32::from(atom)))
        }
        Err(reply) => Ok(reply),
    }
}

/// 表 `scope` から名前 `name` を探す。
///
/// # 契約
/// - 拒む: [`wanted`] の拒む名前なら `End`
/// - 後: [`wanted`] の返事か、[`Atoms::find`] の番号 (最後のエラーは変えない)。無ければ ERROR_FILE_NOT_FOUND で 0 @test(the_atoms_scenario_translated_matches_windows) @test(sake::guests atomsw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Scope, Chars, u32) -> Result<Reply, End>)]
fn find(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, scope: Scope, chars: Chars, name: u32) -> Result<Reply, End> {
    let text = match wanted(ctx, api, scope, chars, name, Purpose::Find)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    match table(ctx, scope).find(&text) {
        Some(atom) => Ok(Reply::Return(u32::from(atom))),
        None => ctx.fail(WinError::FILE_NOT_FOUND, 0),
    }
}

/// 名前を読む関数の書き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Copy {
    /// 何も書かずに断る。
    Refused(WinError),
    /// 名前の前から `kept` 文字と、`ended` なら終わりの 0 を書き、`whole` なら書いた文字の数を返し、違えば ERROR_MORE_DATA で断る。
    Written {
        /// 書く名前の文字の数。
        kept: usize,
        /// 終わりの 0 を書くか。
        ended: bool,
        /// 成功か。
        whole: bool,
    },
}

/// 長さ `len` の名前を、文字の数 `size` の入れ物へ書くときの書き方。
///
/// # 契約
/// - 後: 大きさ 0 は ERROR_MORE_DATA。プロセスの表は大きさ 1 が ERROR_INSUFFICIENT_BUFFER、他は大きさ - 1 文字までと終わりの 0 で成功。グローバルの表の A 版は入り切らなければ大きさ - 1 文字と終わりの 0 を書いて断り、W 版は負の大きさが ERROR_INSUFFICIENT_BUFFER、他は大きさの文字までを書いて成功 (終わりの 0 は入るときだけ)。W 版の他は、負の大きさは足りる大きさ @kani(atom_copies) @test(sake::guests atomsw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはゲストの値で、どの値もとる
fn copy_plan(scope: Scope, chars: Chars, len: usize, size: u32) -> Copy {
    if size == 0 {
        return Copy::Refused(WinError::MORE_DATA);
    }
    let room = usize::try_from(size).ok();
    let fits = room.is_none_or(|room| room > len);
    let short = room.map(|room| room.saturating_sub(1).min(len)).absent(Absent::Omitted, len);
    match (scope, chars) {
        (Scope::Local, Chars::Ansi | Chars::Wide) if size == 1 => Copy::Refused(WinError::INSUFFICIENT_BUFFER),
        (Scope::Local, Chars::Ansi | Chars::Wide) => Copy::Written { kept: short, ended: true, whole: true },
        (Scope::Global, Chars::Ansi) => Copy::Written { kept: short, ended: true, whole: fits },
        (Scope::Global, Chars::Wide) if size.cast_signed() < 0 => Copy::Refused(WinError::INSUFFICIENT_BUFFER),
        (Scope::Global, Chars::Wide) => Copy::Written { kept: room.map(|room| room.min(len)).absent(Absent::Omitted, len), ended: fits, whole: true },
    }
}

/// 表 `scope` の番号 `atom` の名前を、`size` 文字の入れ物 `buffer` へ書く。
///
/// # 契約
/// - 拒む: 触れない番地は access violation の返事 (プロセスの表の W 版は ERROR_NOACCESS で 0)。A 版で、コードページに無い字の名前は `api` の `Unsupported`。[`connected`] の拒むものと kome の失敗は `End`
/// - 後: 大きさ 0 は ERROR_MORE_DATA、つながっていない表は ERROR_ACCESS_DENIED、番号 0 は ERROR_INVALID_PARAMETER、消えた番号は ERROR_INVALID_HANDLE で 0。他は [`copy_plan`] のとおりに書いて書いた文字の数 (最後のエラーは変えない)。整数のアトムの名前は "#10 進" @test(the_atoms_scenario_translated_matches_windows) @test(sake::guests atomsw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Scope, Chars, (Atom, Va, DataLength)) -> Result<Reply, End>)]
fn name_of(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, scope: Scope, chars: Chars, (atom, buffer, size): (Atom, Va, DataLength)) -> Result<Reply, End> {
    if size.0 == 0 {
        return ctx.fail(WinError::MORE_DATA, 0);
    }
    if !connected(ctx, api, scope)? {
        return ctx.fail(WinError::ACCESS_DENIED, 0);
    }
    let name = match atom.0 {
        0 => return ctx.fail(WinError::INVALID_PARAMETER, 0),
        FIRST_STRING_ATOM.. => match table(ctx, scope).name(atom.0) {
            Some(name) => name.to_vec(),
            None => return ctx.fail(WinError::INVALID_HANDLE, 0),
        },
        atom => format!("#{atom}").encode_utf16().collect(),
    };
    // 書く字 (A 版は既定のコードページのバイト) の並び。
    let letters = match chars {
        Chars::Ansi => {
            let bytes = codepage::ansi(&name, ctx.core().code_page).ok_or(unsupported(api, Kernel32Case::AtomNameOutsideCodePage))?;
            bytes.iter().map(|byte| u16::from(*byte)).collect()
        }
        Chars::Wide => name,
    };
    let (kept, ended, whole) = match copy_plan(scope, chars, letters.len(), size.0) {
        Copy::Refused(error) => return ctx.fail(error, 0),
        Copy::Written { kept, ended, whole } => (kept, ended, whole),
    };
    let mut bytes = Vec::with_capacity(letters.len().saturating_mul(2).saturating_add(2));
    for letter in letters.iter().take(kept).chain(ended.then_some(&0)) {
        let [low, high] = letter.to_le_bytes();
        bytes.push(low);
        if chars == Chars::Wide {
            bytes.push(high);
        }
    }
    if let Err(fault) = abi::write_bytes(ctx.process(), ctx.env(), buffer, &bytes).or_fault()? {
        // プロセスの表の W 版だけは、例外を自分で受けて最後のエラーにする。
        return match (scope, chars) {
            (Scope::Local, Chars::Wide) => ctx.fail(WinError::of_buffer(fault, Side::Caught), 0),
            (Scope::Local, Chars::Ansi) | (Scope::Global, Chars::Ansi | Chars::Wide) => Ok(Reply::Raise(access_violation(ctx.at().eip, fault))),
        };
    }
    match len32(kept) {
        Some(kept) if whole => Ok(Reply::Return(kept)),
        Some(_) | None => ctx.fail(WinError::MORE_DATA, 0),
    }
}

/// 表 `scope` の番号 `atom` の参照の数を減らす。
///
/// # 契約
/// - 拒む: [`connected`] の拒むもの
/// - 後: 0 と整数のアトムは何もせず 0 (最後のエラーは変えない)。つながっていない表は ERROR_ACCESS_DENIED で 0。生きている名前のアトムは [`Atoms::delete`] で 0 (最後のエラーは変えない)、消えた番号は ERROR_INVALID_HANDLE で 0 @test(the_atoms_scenario_translated_matches_windows) @test(sake::guests atomsw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Scope, u16) -> Result<Reply, End>)]
fn delete(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, scope: Scope, atom: u16) -> Result<Reply, End> {
    if atom < FIRST_STRING_ATOM {
        return Ok(Reply::Return(0));
    }
    if !connected(ctx, api, scope)? {
        return ctx.fail(WinError::ACCESS_DENIED, 0);
    }
    if table(ctx, scope).delete(atom) { Ok(Reply::Return(0)) } else { ctx.fail(WinError::INVALID_HANDLE, 0) }
}

/// # 契約
/// - 拒む: [`add`] の拒むもの
/// - 後: [`add`] の答え @test(sake::guests atomsw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`add`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn add_atom_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (Va,)) -> Result<Reply, End> {
    add(ctx, "AddAtomA", Scope::Local, Chars::Ansi, name.get())
}

/// # 契約
/// - 拒む: [`find`] の拒むもの
/// - 後: [`find`] の答え @test(sake::guests atomsw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`find`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn find_atom_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (Va,)) -> Result<Reply, End> {
    find(ctx, "FindAtomA", Scope::Local, Chars::Ansi, name.get())
}

/// # 契約
/// - 拒む: [`name_of`] の拒むもの
/// - 後: [`name_of`] の答え @test(sake::guests atomsw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`name_of`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Atom, Va, DataLength)) -> Result<Reply, End>)]
fn get_atom_name_a(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Atom, Va, DataLength)) -> Result<Reply, End> {
    name_of(ctx, "GetAtomNameA", Scope::Local, Chars::Ansi, args)
}

/// # 契約
/// - 拒む: [`add`] の拒むもの
/// - 後: [`add`] の答え @test(sake::guests atomsw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`add`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn add_atom_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (Va,)) -> Result<Reply, End> {
    add(ctx, "AddAtomW", Scope::Local, Chars::Wide, name.get())
}

/// # 契約
/// - 拒む: [`find`] の拒むもの
/// - 後: [`find`] の答え @test(sake::guests atomsw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`find`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn find_atom_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (Va,)) -> Result<Reply, End> {
    find(ctx, "FindAtomW", Scope::Local, Chars::Wide, name.get())
}

/// # 契約
/// - 拒む: [`name_of`] の拒むもの
/// - 後: [`name_of`] の答え @test(sake::guests atomsw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`name_of`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Atom, Va, DataLength)) -> Result<Reply, End>)]
fn get_atom_name_w(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Atom, Va, DataLength)) -> Result<Reply, End> {
    name_of(ctx, "GetAtomNameW", Scope::Local, Chars::Wide, args)
}

/// # 契約
/// - 拒む: [`delete`] の拒むもの
/// - 後: [`delete`] の答え @test(sake::guests atomsw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`delete`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Atom,)) -> Result<Reply, End>)]
fn delete_atom(ctx: &mut Ctx<'_, '_, Kernel32>, (atom,): (Atom,)) -> Result<Reply, End> {
    delete(ctx, "DeleteAtom", Scope::Local, atom.0)
}

/// # 契約
/// - 拒む: [`add`] の拒むもの
/// - 後: [`add`] の答え @test(sake::guests atomsw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`add`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn global_add_atom_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (Va,)) -> Result<Reply, End> {
    add(ctx, "GlobalAddAtomA", Scope::Global, Chars::Ansi, name.get())
}

/// # 契約
/// - 拒む: [`find`] の拒むもの
/// - 後: [`find`] の答え @test(sake::guests atomsw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`find`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn global_find_atom_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (Va,)) -> Result<Reply, End> {
    find(ctx, "GlobalFindAtomA", Scope::Global, Chars::Ansi, name.get())
}

/// # 契約
/// - 拒む: [`name_of`] の拒むもの
/// - 後: [`name_of`] の答え @test(sake::guests atomsw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`name_of`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Atom, Va, DataLength)) -> Result<Reply, End>)]
fn global_get_atom_name_a(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Atom, Va, DataLength)) -> Result<Reply, End> {
    name_of(ctx, "GlobalGetAtomNameA", Scope::Global, Chars::Ansi, args)
}

/// # 契約
/// - 拒む: [`add`] の拒むもの
/// - 後: [`add`] の答え @test(sake::guests atomsw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`add`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn global_add_atom_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (Va,)) -> Result<Reply, End> {
    add(ctx, "GlobalAddAtomW", Scope::Global, Chars::Wide, name.get())
}

/// # 契約
/// - 拒む: [`find`] の拒むもの
/// - 後: [`find`] の答え @test(sake::guests atomsw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`find`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn global_find_atom_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (Va,)) -> Result<Reply, End> {
    find(ctx, "GlobalFindAtomW", Scope::Global, Chars::Wide, name.get())
}

/// # 契約
/// - 拒む: [`name_of`] の拒むもの
/// - 後: [`name_of`] の答え @test(sake::guests atomsw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`name_of`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Atom, Va, DataLength)) -> Result<Reply, End>)]
fn global_get_atom_name_w(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Atom, Va, DataLength)) -> Result<Reply, End> {
    name_of(ctx, "GlobalGetAtomNameW", Scope::Global, Chars::Wide, args)
}

/// # 契約
/// - 拒む: [`delete`] の拒むもの
/// - 後: [`delete`] の答え @test(sake::guests atomsw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`delete`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Atom,)) -> Result<Reply, End>)]
fn global_delete_atom(ctx: &mut Ctx<'_, '_, Kernel32>, (atom,): (Atom,)) -> Result<Reply, End> {
    delete(ctx, "GlobalDeleteAtom", Scope::Global, atom.0)
}

/// # 契約
/// - 拒む: なし
/// - 変える: なし
/// - 後: 大きさによらず、表を変えずに TRUE (最後のエラーは変えない) @test(sake::guests atomsw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (見ない)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (DataLength,)) -> Result<Reply, End>)]
const fn init_atom_table(_ctx: &mut Ctx<'_, '_, Kernel32>, (_size,): (DataLength,)) -> Result<Reply, End> {
    Ok(Reply::Return(TRUE))
}
