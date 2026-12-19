//! kernel32 の文字列の関数 (`lstrcpyA`・`lstrcpynA`・`lstrlenA`)。
//!
//! Windows はこれらを例外を捕まえる枠の中で一バイトずつ読み書きし、読めない・書けないアドレスに
//! 着いたらそこで止めて 0 (NULL) を返す。止まるまでに書いたバイトは残る (guest/lstr.golden の
//! cpy.edge・cpy.edge_from・cpyn.edge)。最後のエラーは変えない。

use crate::win::abi;
use crate::win::api::{Api, api};
use crate::win::Reply;
use crate::end::End;
use crate::guest::Va;
use sake_cpu::exec::MemFault;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 文字列の関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "lstrcpyA", lstrcpy_a),
    api!(Kernel32, "lstrcpynA", lstrcpyn_a),
    api!(Kernel32, "lstrlenA", lstrlen_a),
];

/// 一バイト読む。
///
/// # 契約
/// - 拒む: 読めなければ fault
/// - 後: `at` のバイト
/// - 変える: mem
/// - 失敗: 変えうる mem — 理由を覚える
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut abi::Batch, u32) -> Result<u8, MemFault>)]
fn byte_at(mem: &mut abi::Batch<'_, '_>, at: u32) -> Result<u8, MemFault> {
    let mut byte = [0];
    mem.read(Va::new(at), &mut byte)?;
    let [byte] = byte;
    Ok(byte)
}

/// 0 で終わるバイト列を、終わりの 0 まで一バイトずつ読んでは書く。
///
/// # 契約
/// - 拒む: 読めない・書けないアドレスに着いたら、そこまでを書いて fault
/// - 後: `from` の 0 で終わるバイト列を `to` へ写した
/// - 変える: mem
/// - 失敗: 変えうる mem — 着いた所までは書いてある
/// - 順序: 一バイト読んでは書く
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut abi::Batch, u32, u32) -> Result<(), MemFault>)]
fn copy_all(mem: &mut abi::Batch<'_, '_>, to: u32, from: u32) -> Result<(), MemFault> {
    let mut offset = 0u32;
    loop {
        let byte = byte_at(mem, from.wrapping_add(offset))?;
        mem.write(Va::new(to.wrapping_add(offset)), &[byte])?;
        if byte == 0 {
            return Ok(());
        }
        offset = offset.wrapping_add(1);
    }
}

/// 長さを限って、一バイトずつ読んでは書く (`count` は終わりの 0 を含めた上限、符号なしで数える)。
/// 長さ 0 なら何も読み書きしない (guest/lstr.golden の cpyn.null_from_zero)。他は残りを確かめる前に
/// 読み元のバイトを読む (長さ 1 でも読み元の先頭を読む、cpyn.null_from_one)。
///
/// # 契約
/// - 拒む: 読めない・書けないアドレスに着いたら、そこまでを書いて fault
/// - 後: `count` が 0 なら何もしない。他は読んだバイトが 0 でなく残りが 2 以上の間それを写し、0 を書いた
/// - 変える: mem
/// - 失敗: 変えうる mem — 着いた所までは書いてある
/// - 順序: 一バイト読んでから、0 か残りが 1 以下かを確かめ、そうでなければ書く
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut abi::Batch, u32, u32, u32) -> Result<(), MemFault>)]
fn copy_counted(mem: &mut abi::Batch<'_, '_>, to: u32, from: u32, count: u32) -> Result<(), MemFault> {
    if count == 0 {
        return Ok(());
    }
    let mut left = count;
    let mut offset = 0u32;
    loop {
        let byte = byte_at(mem, from.wrapping_add(offset))?;
        if byte == 0 || left <= 1 {
            break;
        }
        mem.write(Va::new(to.wrapping_add(offset)), &[byte])?;
        left = left.wrapping_sub(1);
        offset = offset.wrapping_add(1);
    }
    mem.write(Va::new(to.wrapping_add(offset)), &[0])
}

/// 0 で終わるバイト列の長さを数える。
///
/// # 契約
/// - 拒む: 終わりの 0 までに読めないアドレスがあれば fault
/// - 後: 終わりの 0 を含めない長さ
/// - 変える: mem
/// - 失敗: 変えうる mem — 理由を覚える
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut abi::Batch, u32) -> Result<u32, MemFault>)]
fn length_of(mem: &mut abi::Batch<'_, '_>, text: u32) -> Result<u32, MemFault> {
    let mut len = 0u32;
    while byte_at(mem, text.wrapping_add(len))? != 0 {
        len = len.wrapping_add(1);
    }
    Ok(len)
}

/// # 契約
/// - 拒む: メモリの経路の障害なら `End`
/// - 後: 写し終えれば `to`。読めない・書けないアドレスに着けば、そこまでを書いて 0 (最後のエラーは変えない) @test(sake::guests lstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn lstrcpy_a(ctx: &mut Ctx<'_, '_, Kernel32>, (to, from): (u32, u32)) -> Result<Reply, End> {
    match abi::batch(ctx.process(), ctx.env(), |mem| copy_all(mem, to, from))? {
        Ok(()) => Ok(Reply::Return(to)),
        Err(_) => Ok(Reply::Return(0)),
    }
}

/// # 契約
/// - 拒む: メモリの経路の障害なら `End`
/// - 後: `count` (符号なし) が 0 なら何もせずに `to`。他は読み元のバイトを読んでは、0 でなく残りが 2 以上の間写し、0 を書いて `to`。読めない・書けないアドレスに着けば、そこまでを書いて 0 (最後のエラーは変えない) @test(sake::guests lstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn lstrcpyn_a(ctx: &mut Ctx<'_, '_, Kernel32>, (to, from, count): (u32, u32, u32)) -> Result<Reply, End> {
    match abi::batch(ctx.process(), ctx.env(), |mem| copy_counted(mem, to, from, count))? {
        Ok(()) => Ok(Reply::Return(to)),
        Err(_) => Ok(Reply::Return(0)),
    }
}

/// # 契約
/// - 拒む: メモリの経路の障害なら `End`
/// - 後: 終わりの 0 を含めないバイトの数。NULL か、終わりまでに読めないアドレスがあれば 0 (最後のエラーは変えない) @test(sake::guests lstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn lstrlen_a(ctx: &mut Ctx<'_, '_, Kernel32>, (text,): (u32,)) -> Result<Reply, End> {
    match abi::batch(ctx.process(), ctx.env(), |mem| length_of(mem, text))? {
        Ok(len) => Ok(Reply::Return(len)),
        Err(_) => Ok(Reply::Return(0)),
    }
}
