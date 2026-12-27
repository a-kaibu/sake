//! kernel32 の文字列の関数 (`lstrcpyA`・`lstrcpyW`・`lstrcpynA`・`lstrcpynW`・`lstrlenA`・`lstrlenW`・`lstrcatA`)。
//!
//! Windows はこれらを例外を捕まえる枠の中で一バイトずつ読み書きし、読めない・書けないアドレスに
//! 着いたらそこで止めて 0 (NULL) を返す。止まるまでに書いたバイトは残る (guest/lstr.golden の
//! cpy.edge・cpy.edge_from・cpyn.edge)。最後のエラーは変えない。

use crate::win::abi;
use crate::win::api::{Api, api};
use crate::win::args::{Ansi, TextIn, TextOut, Wide};
use crate::win::ctx::Capacity;
use crate::win::Reply;
use crate::end::End;
use crate::guest::Va;
use sake_cpu::exec::MemFault;
use crate::win::ctx::Ctx;
use crate::win::encoding::Encoding;
use crate::win::kernel32::Kernel32;

/// 文字列の関数。
pub static APIS: [Api; 7] = [
    api!(Kernel32, "lstrcpyA", lstrcpy_a),
    api!(Kernel32, "lstrcpyW", portable lstrcpy_w),
    api!(Kernel32, "lstrcatA", lstrcat_a),
    api!(Kernel32, "lstrcpynA", portable lstrcpyn_a),
    api!(Kernel32, "lstrcpynW", portable lstrcpyn_w),
    api!(Kernel32, "lstrlenA", portable lstrlen_a),
    api!(Kernel32, "lstrlenW", portable lstrlen_w),
];

/// 一バイト読む。
#[flux_rs::spec(fn(&mut abi::Batch, u32) -> Result<u8, MemFault>)]
fn byte_at(mem: &mut abi::Batch<'_, '_>, at: u32) -> Result<u8, MemFault> {
    let mut byte = [0];
    mem.read(Va::new(at), &mut byte)?;
    let [byte] = byte;
    Ok(byte)
}

/// 型の文字種の値。
trait Encoded: Copy {
    /// 文字種。
    const ENCODING: Encoding;
}

impl Encoded for Ansi {
    const ENCODING: Encoding = Encoding::Ansi;
}

impl Encoded for Wide {
    const ENCODING: Encoding = Encoding::Wide;
}

/// 0 で終わる型の文字種の列を、終わりの 0 まで一単位ずつ読んでは書く。
#[flux_rs::spec(fn(&mut abi::Batch, TextOut<E>, TextIn<E>) -> Result<(), MemFault>)]
fn copy_all<E: Encoded>(mem: &mut abi::Batch<'_, '_>, to: TextOut<E>, from: TextIn<E>) -> Result<(), MemFault> {
    let encoding = E::ENCODING;
    let mut from = from.va();
    let mut to = to.va();
    loop {
        let mut one = [0u8; 2];
        let Some(part) = one.get_mut(..encoding.unit_len()) else { return Ok(()) };
        mem.read(from, part)?;
        mem.write(to, part)?;
        if encoding.ends(one) {
            return Ok(());
        }
        from = next_unit(encoding, from);
        to = next_unit(encoding, to);
    }
}

/// 長さを限って、一単位ずつ読んでは書く (`count` は終わりの 0 を含めた上限、符号なしで数える)。
/// 長さ 0 なら何も読み書きしない (guest/lstr.golden の cpyn.null_from_zero)。他は残りを確かめる前に
/// 読み元の単位を読む (長さ 1 でも読み元の先頭を読む、cpyn.null_from_one)。
#[flux_rs::spec(fn(&mut abi::Batch, TextOut<E>, TextIn<E>, Capacity) -> Result<(), MemFault>)]
fn copy_counted<E: Encoded>(mem: &mut abi::Batch<'_, '_>, to: TextOut<E>, from: TextIn<E>, Capacity(count): Capacity) -> Result<(), MemFault> {
    if count == 0 {
        return Ok(());
    }
    let encoding = E::ENCODING;
    let (mut to, mut from) = (to.va(), from.va());
    let mut left = count;
    loop {
        let mut one = [0u8; 2];
        let Some(part) = one.get_mut(..encoding.unit_len()) else { return Ok(()) };
        mem.read(from, part)?;
        if encoding.ends(one) || left <= 1 {
            break;
        }
        let Some(part) = one.get(..encoding.unit_len()) else { return Ok(()) };
        mem.write(to, part)?;
        left = left.wrapping_sub(1);
        from = next_unit(encoding, from);
        to = next_unit(encoding, to);
    }
    let zero = [0u8; 2];
    let Some(part) = zero.get(..encoding.unit_len()) else { return Ok(()) };
    mem.write(to, part)
}

/// `encoding` の次の単位の番地。
///
/// # 契約
/// - 後: 一単位のバイト数だけ後ろ (32 ビットで回る) @kani(lstrcpy_unit_ends)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
const fn next_unit(encoding: Encoding, at: Va) -> Va {
    match encoding {
        Encoding::Ansi => at.wrapping_add(1),
        Encoding::Wide => at.wrapping_add(2),
    }
}

/// 0 で終わる `encoding` の列の長さを数える。
#[flux_rs::spec(fn(&mut abi::Batch, Encoding, u32) -> Result<u32, MemFault>)]
pub(super) fn length_of(mem: &mut abi::Batch<'_, '_>, encoding: Encoding, text: u32) -> Result<u32, MemFault> {
    let mut at = Va::new(text);
    let mut len = 0u32;
    loop {
        let mut one = [0u8; 2];
        let Some(part) = one.get_mut(..encoding.unit_len()) else { return Ok(len) };
        mem.read(at, part)?;
        if encoding.ends(one) {
            return Ok(len);
        }
        at = next_unit(encoding, at);
        len = len.wrapping_add(1);
    }
}

/// lstrcpyA と lstrcpyW の答え。
///
/// # 契約
/// - 拒む: メモリの経路の障害なら `End`
/// - 後: 写し終えれば `to`、読めない・書けないアドレスに着けば 0 @test(sake::guests lstr::the_default_host_matches_windows) @test(sake::guests lstrw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, TextOut<E>, TextIn<E>) -> Result<Reply, End>)]
fn copy_to<E: Encoded>(ctx: &mut Ctx<'_, '_, Kernel32>, to: TextOut<E>, from: TextIn<E>) -> Result<Reply, End> {
    match abi::batch(ctx.process(), ctx.env(), |mem| copy_all(mem, to, from))? {
        Ok(()) => Ok(Reply::Return(to.va().get())),
        Err(_) => Ok(Reply::Return(0)),
    }
}

/// # 契約
/// - 拒む: メモリの経路の障害なら `End`
/// - 後: 写し終えれば `to`。読めない・書けないアドレスに着けば、そこまでを書いて 0 (最後のエラーは変えない) @test(sake::guests lstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (TextOut<Ansi>, TextIn<Ansi>)) -> Result<Reply, End>)]
fn lstrcpy_a(ctx: &mut Ctx<'_, '_, Kernel32>, (to, from): (TextOut<Ansi>, TextIn<Ansi>)) -> Result<Reply, End> {
    copy_to(ctx, to, from)
}

/// # 契約
/// - 拒む: メモリの経路の障害なら `End`
/// - 後: 2 バイトの単位で 0 まで写し終えれば `to`。読めない・書けないアドレスに着けば、そこまでを書いて 0 (最後のエラーは変えない) @test(sake::guests lstrw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (TextOut<Wide>, TextIn<Wide>)) -> Result<Reply, End>)]
fn lstrcpy_w(ctx: &mut Ctx<'_, '_, Kernel32>, (to, from): (TextOut<Wide>, TextIn<Wide>)) -> Result<Reply, End> {
    copy_to(ctx, to, from)
}

/// # 契約
/// - 拒む: メモリの経路の障害なら `End`
/// - 後: `count` (符号なし) が 0 なら何もせずに `to`。他は読み元のバイトを読んでは、0 でなく残りが 2 以上の間写し、0 を書いて `to`。読めない・書けないアドレスに着けば、そこまでを書いて 0 (最後のエラーは変えない) @test(sake::guests lstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (TextOut<Ansi>, TextIn<Ansi>, Capacity)) -> Result<Reply, End>)]
fn lstrcpyn_a(ctx: &mut Ctx<'_, '_, Kernel32>, (to, from, count): (TextOut<Ansi>, TextIn<Ansi>, Capacity)) -> Result<Reply, End> {
    copy_up_to(ctx, to, from, count)
}

/// # 契約
/// - 拒む: メモリの経路の障害なら `End`
/// - 後: 2 バイトの単位で [`lstrcpyn_a`] と同じ @test(sake::guests x64text::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (TextOut<Wide>, TextIn<Wide>, Capacity)) -> Result<Reply, End>)]
fn lstrcpyn_w(ctx: &mut Ctx<'_, '_, Kernel32>, (to, from, count): (TextOut<Wide>, TextIn<Wide>, Capacity)) -> Result<Reply, End> {
    copy_up_to(ctx, to, from, count)
}

/// lstrcpynA と lstrcpynW の答え。
///
/// # 契約
/// - 拒む: メモリの経路の障害なら `End`
/// - 後: [`copy_counted`] で写し終えれば `to`、読めない・書けないアドレスに着けば 0 @test(sake::guests lstr::the_default_host_matches_windows) @test(sake::guests x64text::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, TextOut<E>, TextIn<E>, Capacity) -> Result<Reply, End>)]
fn copy_up_to<E: Encoded>(ctx: &mut Ctx<'_, '_, Kernel32>, to: TextOut<E>, from: TextIn<E>, count: Capacity) -> Result<Reply, End> {
    match abi::batch(ctx.process(), ctx.env(), |mem| copy_counted(mem, to, from, count))? {
        Ok(()) => Ok(Reply::Return(to.va().get())),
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (TextIn<Ansi>,)) -> Result<Reply, End>)]
fn lstrlen_a(ctx: &mut Ctx<'_, '_, Kernel32>, (text,): (TextIn<Ansi>,)) -> Result<Reply, End> {
    let counted = abi::batch(ctx.process(), ctx.env(), |mem| length_of(mem, Encoding::Ansi, text.va().get()))?;
    Ok(Reply::Return(match counted {
        Ok(count) => count,
        Err(MemFault { .. }) => 0,
    }))
}

/// # 契約
/// - 拒む: メモリの経路の障害なら `End`
/// - 後: 終わりの 0 を含めないUTF-16 の単位の数。NULL か、終わりまでに読めないアドレスがあれば 0 (最後のエラーは変えない) @test(sake::guests cmpw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (TextIn<Wide>,)) -> Result<Reply, End>)]
fn lstrlen_w(ctx: &mut Ctx<'_, '_, Kernel32>, (text,): (TextIn<Wide>,)) -> Result<Reply, End> {
    let counted = abi::batch(ctx.process(), ctx.env(), |mem| length_of(mem, Encoding::Wide, text.va().get()))?;
    Ok(Reply::Return(match counted {
        Ok(count) => count,
        Err(MemFault { .. }) => 0,
    }))
}

/// 書き先の終わりの 0 を探し、読み元を終わりの 0 まで読み切ってから、後ろのバイトから順に書く。
/// Windows は読み元が途中で読めなければ何も書かず (guest/lstr.golden の cat.edge_from)、書き先の後ろが
/// 書けなければ前のバイトも書かない (cat.edge)。lstrcpyA が前から書いて着いた所まで残すのと違う。
fn append(mem: &mut abi::Batch<'_, '_>, to: TextOut<Ansi>, from: TextIn<Ansi>) -> Result<(), MemFault> {
    let (to, from) = (to.va(), from.va());
    let end = to.get().wrapping_add(length_of(mem, Encoding::Ansi, to.get())?);
    let tail = terminated(mem, from)?;
    for order in 0..tail.len() {
        if let Some((place, byte)) = backward_write(end, &tail, order) {
            mem.write(place, &[byte])?;
        }
    }
    Ok(())
}

/// `end` から `tail` を後ろのバイトから順に置くときの、`order` 番目の書き込み。
///
/// # 契約
/// - 拒む: `order` が長さ以上なら None
/// - 後: `end` + (長さ - 1 - `order`) (32 ビットで回る) の番地と `tail` の (長さ - 1 - `order`) 番目のバイト @kani(lstrcat_backward_writes)
///
/// 篩型で絞らない: 番地はゲストの値で u32 の全ての値をとり、バイトはゲストのメモリの値
fn backward_write(end: u32, tail: &[u8], order: usize) -> Option<(Va, u8)> {
    let offset = tail.len().checked_sub(order)?.checked_sub(1)?;
    let byte = *tail.get(offset)?;
    // 番地は 32 ビットで回るので、ずれの下位 32 ビットを足す。
    let [b0, b1, b2, b3, ..] = offset.to_le_bytes();
    Some((Va::new(end.wrapping_add(u32::from_le_bytes([b0, b1, b2, b3]))), byte))
}

/// 0 で終わるバイト列を、終わりの 0 を含めて読む。
#[flux_rs::sig(fn(&mut abi::Batch, Va) -> Result<Vec<u8>, MemFault>)]
fn terminated(mem: &mut abi::Batch<'_, '_>, text: Va) -> Result<Vec<u8>, MemFault> {
    let mut bytes = Vec::new();
    let mut at = text.get();
    loop {
        let byte = byte_at(mem, at)?;
        bytes.push(byte);
        if byte == 0 {
            return Ok(bytes);
        }
        at = at.wrapping_add(1);
    }
}

/// # 契約
/// - 拒む: メモリの経路の障害なら `End`
/// - 後: 書き先の終わりに読み元を写し終えれば `to`。読めない・書けないアドレスに着けば 0 (読み元が読めなければ何も書かない) (最後のエラーは変えない) @test(sake::guests lstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
fn lstrcat_a(ctx: &mut Ctx<'_, '_, Kernel32>, (to, from): (TextOut<Ansi>, TextIn<Ansi>)) -> Result<Reply, End> {
    match abi::batch(ctx.process(), ctx.env(), |mem| append(mem, to, from))? {
        Ok(()) => Ok(Reply::Return(to.va().get())),
        Err(_) => Ok(Reply::Return(0)),
    }
}

#[cfg(kani)]
mod proofs;
