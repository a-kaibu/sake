//! 番地に触れられるかを試す関数 (IsBadReadPtr・IsBadCodePtr・IsBadStringPtrA・IsBadStringPtrW・IsBadWritePtr)。
//!
//! Windows 実機 (guest/badptr.golden) は範囲へ順に触れて確かめ、最後のエラーを変えない。見張りのページは触れたので外れ、
//! 触れられなかったと答える。IsBadWritePtr は書けるかを同じように答え、中身を変えない (guest/shdir.golden)。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::args::DataLength;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use sake_cpu::exec::Access;

/// 番地に触れられるかを試す関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "IsBadCodePtr", is_bad_code_ptr),
    api!(Kernel32, "IsBadReadPtr", is_bad_read_ptr),
    api!(Kernel32, "IsBadStringPtrA", is_bad_string_ptr_a),
    api!(Kernel32, "IsBadStringPtrW", is_bad_string_ptr_w),
    api!(Kernel32, "IsBadWritePtr", is_bad_write_ptr),
];

/// 試す範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    /// 何にも触れない (どの番地でも触れられると答える)。
    Nothing,
    /// 番地の空間の終わりを超える (触れずに触れられないと答える)。
    Wraps,
    /// 続くバイトの数。
    Bytes(u32),
}

/// 番地 `at` からの `bytes` バイトの試す範囲。
///
/// # 契約
/// - 後: 0 バイトなら `Nothing`、最後のバイトの番地が 32 ビットを超えれば `Wraps`、他は `Bytes` @kani(bad_pointer_spans) @test(sake::guests badptr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地と長さはゲストの値で、どの値もとる
const fn asked(at: u32, bytes: u32) -> Asked {
    let Some(rest) = bytes.checked_sub(1) else { return Asked::Nothing };
    match at.checked_add(rest) {
        Some(_) => Asked::Bytes(bytes),
        None => Asked::Wraps,
    }
}

/// `IsBadWritePtr(番地, 大きさ)`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 大きさ 0 か全て書ければ FALSE、他は TRUE。中身と最後のエラーは変えない @test(sake::guests shdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確かめるためにゲストのメモリを借りた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, DataLength)) -> Result<Reply, End>)]
fn is_bad_write_ptr(ctx: &mut Ctx<'_, '_, Kernel32>, (address, size): (Va, DataLength)) -> Result<Reply, End> {
    let bad = match asked(address.get(), size.0) {
        Asked::Nothing => false,
        Asked::Wraps => true,
        Asked::Bytes(bytes) => abi::probe(ctx.process(), ctx.env(), address, host_len(bytes), Access::Write).or_fault()?.is_err(),
    };
    Ok(Reply::Return(if bad { TRUE } else { FALSE }))
}

/// 番地 `at` からの `bytes` バイトを読めなければ TRUE。
///
/// # 契約
/// - 拒む: kome の失敗は `End`
/// - 後: [`asked`] の範囲の全てを読めれば FALSE、読めなければ TRUE。最後のエラーは変えない @test(sake::guests badptr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 触れる途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, u32) -> Result<Reply, End>)]
fn unreadable(ctx: &mut Ctx<'_, '_, Kernel32>, at: Va, bytes: u32) -> Result<Reply, End> {
    let bad = match asked(at.get(), bytes) {
        Asked::Nothing => false,
        Asked::Wraps => true,
        Asked::Bytes(bytes) => abi::probe(ctx.process(), ctx.env(), at, host_len(bytes), Access::Read).or_fault()?.is_err(),
    };
    Ok(Reply::Return(if bad { TRUE } else { FALSE }))
}

/// # 契約
/// - 拒む: [`unreadable`] の拒むもの
/// - 後: [`unreadable`] の答え @test(sake::guests badptr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`unreadable`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, DataLength)) -> Result<Reply, End>)]
fn is_bad_read_ptr(ctx: &mut Ctx<'_, '_, Kernel32>, (at, bytes): (Va, DataLength)) -> Result<Reply, End> {
    unreadable(ctx, at, bytes.0)
}

/// # 契約
/// - 拒む: [`unreadable`] の拒むもの
/// - 後: 1 バイトの [`unreadable`] の答え (実行できるかは見ない) @test(sake::guests badptr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`unreadable`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn is_bad_code_ptr(ctx: &mut Ctx<'_, '_, Kernel32>, (at,): (Va,)) -> Result<Reply, End> {
    unreadable(ctx, at, 1)
}

/// # 契約
/// - 拒む: kome の失敗は `End`
/// - 後: 終わりの 0 か `most` バイトまでを読めれば FALSE (0 バイトならどの番地でも)、読めなければ TRUE。最後のエラーは変えない @test(sake::guests badptr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 触れる途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, DataLength)) -> Result<Reply, End>)]
fn is_bad_string_ptr_a(ctx: &mut Ctx<'_, '_, Kernel32>, (at, most): (Va, DataLength)) -> Result<Reply, End> {
    let bad = most.0 != 0 && abi::read_c_string(ctx.process(), ctx.env(), at, host_len(most.0)).or_fault()?.is_err();
    Ok(Reply::Return(if bad { TRUE } else { FALSE }))
}

/// # 契約
/// - 拒む: kome の失敗は `End`
/// - 後: 終わりの 0 か `most` 文字までを読めれば FALSE (0 文字ならどの番地でも)、読めなければ TRUE。最後のエラーは変えない @test(sake::guests badptr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 触れる途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, DataLength)) -> Result<Reply, End>)]
fn is_bad_string_ptr_w(ctx: &mut Ctx<'_, '_, Kernel32>, (at, most): (Va, DataLength)) -> Result<Reply, End> {
    let bad = most.0 != 0 && abi::read_wide(ctx.process(), ctx.env(), at, host_len(most.0)).or_fault()?.is_err();
    Ok(Reply::Return(if bad { TRUE } else { FALSE }))
}
