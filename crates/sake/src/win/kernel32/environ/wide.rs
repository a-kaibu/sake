//! 環境変数の値を UTF-16 で読む関数 (kernel32 の `GetEnvironmentVariableW`)。
//!
//! Windows 実機 (guest/wideenv.golden の env.*) で測った規則は `GetEnvironmentVariableA` と同じで、大きさと長さを単位で
//! 数える。足りない入れ物の先頭に 0 を書くところだけが違う (ANSI の関数は何も書かない)。環境は ANSI のバイトで持つ: 変数を入れる関数は ANSI だけなので、既定の ANSI コードページのバイトへ
//! 往復しない名前の変数は無い。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::codepage::{ansi, wide};
use crate::win::{access_violation, state};

use super::{MAX_TEXT, widen};

/// UTF-16 で環境を読む関数。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "GetEnvironmentVariableW", get_environment_variable_w),
];

/// UTF-16 の名前 `name` の、環境を引くための ANSI のバイト。
///
/// # 契約
/// - 拒む: ANSI のコードページのバイトにして戻すと違う文字になる名前は `None` (そういう名前の変数は無い)
/// - 後: 既定の ANSI コードページのバイト @test(sake::guests wideenv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u16], crate::run::CodePage) -> Option<Vec<u8>>)]
fn stored_name(name: &[u16], code_page: crate::run::CodePage) -> Option<Vec<u8>> {
    let bytes = ansi(name, code_page)?;
    (wide(&bytes, code_page).as_deref() == Some(name)).then_some(bytes)
}

/// 入れ物へ書くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Written {
    /// 値と終わりの 0。
    Value,
    /// 終わりの 0 だけ。
    Empty,
    /// 何も書かない (大きさ 0)。
    Nothing,
}

/// 終わりの 0 を含めて `whole` 単位の値を、大きさ `size` 単位の入れ物へ読むときに書くものと、返す値。
///
/// # 契約
/// - 後: 収まれば値と `whole - 1`、収まらなければ終わりの 0 だけ (大きさ 0 なら何も書かない) と `whole` @kani(environ_wide_answer) @test(sake::guests wideenv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはゲストの値で、u32 の全ての値をとる
#[flux_rs::spec(fn(u32, u32) -> (Written, u32))]
const fn answer(whole: u32, size: u32) -> (Written, u32) {
    match size {
        0 => (Written::Nothing, whole),
        _ if whole <= size => (Written::Value, whole.saturating_sub(1)),
        _ => (Written::Empty, whole),
    }
}

/// # 契約
/// - 拒む: 名前が長すぎる、または値を UTF-16 にできなければ `End`。名前を読めないか書けなければ例外
/// - 後: 無い変数は ENVVAR_NOT_FOUND で 0。収まらなければ先頭に 0 だけを書いて (大きさ 0 なら書かない) 0 を含めた要る単位の数。収まれば 0 で終えて書き、長さを返す。変数があれば最後のエラーは変えない @test(sake::guests wideenv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_environment_variable_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name, buffer, size): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetEnvironmentVariableW";
    let at = ctx.at();
    let name = match abi::read_wide(ctx.process(), ctx.env(), Va::new(name), MAX_TEXT.saturating_add(1)).or_fault()? {
        Ok(Some(name)) => name.into_units(),
        Ok(None) => return Err(unsupported(API, Kernel32Case::NameOver32767Chars)),
        Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
    };
    let code_page = ctx.core().code_page;
    let Some(value) = stored_name(&name, code_page).and_then(|name| ctx.dll().environment.value(&name).map(<[u8]>::to_vec)) else {
        return ctx.fail(WinError::ENVVAR_NOT_FOUND, 0);
    };
    let bytes = widen(&[value.as_slice(), &[0]].concat(), code_page)?;
    let whole = u32::try_from(bytes.as_chunks::<2>().0.len()).map_err(|_| state("値の長さ"))?;
    let (written, returned) = answer(whole, size);
    let text = match written {
        Written::Value => bytes.as_slice(),
        Written::Empty => &[0, 0],
        Written::Nothing => return Ok(Reply::Return(returned)),
    };
    Ok(ctx.write_or_raise(Va::new(buffer), text)?.err().unwrap_or(Reply::Return(returned)))
}

#[cfg(kani)]
mod proofs;
