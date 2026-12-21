//! kernel32 の文字列の関数 (`lstrcpyA`・`lstrcpyW`・`lstrcpynA`・`lstrlenA`・`lstrcatA`)。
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
pub static APIS: [Api; 5] = [
    api!(Kernel32, "lstrcpyA", lstrcpy_a),
    api!(Kernel32, "lstrcpyW", lstrcpy_w),
    api!(Kernel32, "lstrcatA", lstrcat_a),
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

/// 文字の単位 (A の関数は 1 バイト、W の関数は 2 バイトの UTF-16 の単位)。
#[derive(Clone, Copy)]
enum Unit {
    Byte,
    Wide,
}

impl Unit {
    /// 単位のバイト数。
    ///
    /// # 契約
    /// - 後: 1 か 2
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    const fn bytes(self) -> u32 {
        match self {
            Unit::Byte => 1,
            Unit::Wide => 2,
        }
    }

    /// 単位のバイト数 (添字に使う)。
    ///
    /// # 契約
    /// - 後: 1 か 2
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> usize)]
    const fn len(self) -> usize {
        match self {
            Unit::Byte => 1,
            Unit::Wide => 2,
        }
    }

    /// 読んだ単位 `one` (Byte なら先頭の 1 バイトだけを見る) が終わりの 0 か。
    ///
    /// # 契約
    /// - 後: 単位の全てのバイトが 0 なら真
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self, [u8; 2]) -> bool)]
    const fn ends(self, one: [u8; 2]) -> bool {
        let [low, high] = one;
        match self {
            Unit::Byte => low == 0,
            Unit::Wide => low == 0 && high == 0,
        }
    }
}

/// 0 で終わる `unit` の列を、終わりの 0 まで一単位ずつ読んでは書く。
///
/// # 契約
/// - 拒む: 読めない・書けないアドレスに着いたら、そこまでを書いて fault
/// - 後: `from` の 0 で終わる列を `to` へ写した
/// - 変える: mem
/// - 失敗: 変えうる mem — 着いた所までは書いてある
/// - 順序: 一単位読んでは書く
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut abi::Batch, Unit, u32, u32) -> Result<(), MemFault>)]
fn copy_all(mem: &mut abi::Batch<'_, '_>, unit: Unit, to: u32, from: u32) -> Result<(), MemFault> {
    let mut offset = 0u32;
    loop {
        let mut one = [0u8; 2];
        let Some(part) = one.get_mut(..unit.len()) else { return Ok(()) };
        mem.read(Va::new(from.wrapping_add(offset)), part)?;
        mem.write(Va::new(to.wrapping_add(offset)), part)?;
        if unit.ends(one) {
            return Ok(());
        }
        offset = offset.wrapping_add(unit.bytes());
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
    match abi::batch(ctx.process(), ctx.env(), |mem| copy_all(mem, Unit::Byte, to, from))? {
        Ok(()) => Ok(Reply::Return(to)),
        Err(_) => Ok(Reply::Return(0)),
    }
}

/// # 契約
/// - 拒む: メモリの経路の障害なら `End`
/// - 後: 2 バイトの単位で 0 まで写し終えれば `to`。読めない・書けないアドレスに着けば、そこまでを書いて 0 (最後のエラーは変えない) @test(sake::guests lstrw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn lstrcpy_w(ctx: &mut Ctx<'_, '_, Kernel32>, (to, from): (u32, u32)) -> Result<Reply, End> {
    match abi::batch(ctx.process(), ctx.env(), |mem| copy_all(mem, Unit::Wide, to, from))? {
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

/// 書き先の終わりの 0 を探し、読み元を終わりの 0 まで読み切ってから、後ろのバイトから順に書く。
/// Windows は読み元が途中で読めなければ何も書かず (guest/lstr.golden の cat.edge_from)、書き先の後ろが
/// 書けなければ前のバイトも書かない (cat.edge)。lstrcpyA が前から書いて着いた所まで残すのと違う。
///
/// # 契約
/// - 拒む: 書き先か読み元の 0 までに読めないアドレスがあれば何も書かずに fault。書けないアドレスに着いたら、それより後ろだけを書いて fault
/// - 後: `to` の 0 で終わるバイト列の後に `from` の 0 で終わるバイト列を写した
/// - 変える: mem
/// - 失敗: 変えうる mem — 書けない所より後ろのバイトは書いてある
/// - 順序: 書き先の終わりを数え、読み元を読み切ってから、後ろから一バイトずつ書く
fn append(mem: &mut abi::Batch<'_, '_>, to: Va, from: Va) -> Result<(), MemFault> {
    let end = to.get().wrapping_add(length_of(mem, to.get())?);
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
#[flux_rs::sig(fn(u32, &[u8], usize) -> Option<(Va, u8)>)]
fn backward_write(end: u32, tail: &[u8], order: usize) -> Option<(Va, u8)> {
    let offset = tail.len().checked_sub(order)?.checked_sub(1)?;
    let byte = *tail.get(offset)?;
    // 番地は 32 ビットで回るので、ずれの下位 32 ビットを足す。
    let [b0, b1, b2, b3, ..] = offset.to_le_bytes();
    Some((Va::new(end.wrapping_add(u32::from_le_bytes([b0, b1, b2, b3]))), byte))
}

/// 0 で終わるバイト列を、終わりの 0 を含めて読む。
///
/// # 契約
/// - 拒む: 終わりの 0 までに読めないアドレスがあれば fault
/// - 後: 終わりの 0 を含めたバイト列
/// - 変える: mem
/// - 失敗: 変えうる mem — 理由を覚える
///
/// 篩型で絞らない: 読んだバイトはゲストのメモリの値で、u8 の全ての値をとる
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
fn lstrcat_a(ctx: &mut Ctx<'_, '_, Kernel32>, (to, from): (Va, Va)) -> Result<Reply, End> {
    match abi::batch(ctx.process(), ctx.env(), |mem| append(mem, to, from))? {
        Ok(()) => Ok(Reply::Return(to.get())),
        Err(_) => Ok(Reply::Return(0)),
    }
}

#[cfg(kani)]
mod proofs;
