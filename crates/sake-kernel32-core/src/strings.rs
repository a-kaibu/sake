//! 文字列の関数 (`lstrcpyA`・`lstrcpyW`・`lstrcpynA`・`lstrcpynW`・`lstrlenA`・`lstrlenW`・`lstrcatA`・`lstrcatW`)。
//!
//! Windows はこれらを例外を捕まえる枠の中で一単位ずつ読み書きし、読めない・書けないアドレスに
//! 着いたらそこで止めて 0 (NULL) を返す。止まるまでに書いたバイトは残る (guest/lstr.golden の
//! cpy.edge・cpy.edge_from・cpyn.edge)。最後のエラーは変えない。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_winapi::args::{Ansi, Capacity, TextIn, TextOut, Wide};
use sake_winapi::guest::{Guest, OrFault, Va};
use sake_winapi::step::{Answer, Halt};

use crate::memory::regions::At;

/// NULL (読み書きが止まったときの答え)。
const STOPPED: Answer = Answer::new(0);

/// 触れられないアドレスで止まれば 0、他は `to` を答える。
fn answer(copied: Result<(), Halt>, to: Va) -> Result<Answer, Halt> {
    Ok(match copied.or_fault()? {
        Ok(()) => Answer::new(to.get()),
        Err(_) => STOPPED,
    })
}

/// 単位の番地を `N` バイト進める (32 ビットで回る)。
fn next<const N: usize>(at: Va) -> Va {
    at.wrapping_add(if N == 1 { 1 } else { 2 })
}

/// 0 で終わる `N` バイトの単位の列を、終わりの 0 まで一単位ずつ読んでは書く。
fn copy_all<const N: usize>(guest: &mut Guest<'_>, to: Va, from: Va) -> Result<(), Halt> {
    let (mut to, mut from) = (to, from);
    loop {
        let unit = guest.read::<N>(from)?;
        guest.write(to, &unit)?;
        if unit == [0; N] {
            return Ok(());
        }
        from = next::<N>(from);
        to = next::<N>(to);
    }
}

/// 長さを限って写す (`count` は終わりの 0 を含めた上限、符号なし)。長さ 0 なら何も読み書きしない (guest/lstr.golden の
/// cpyn.null_from_zero)。他は残りを確かめる前に読み元の単位を読む (長さ 1 でも読み元の先頭を読む、cpyn.null_from_one)。
fn copy_counted<const N: usize>(guest: &mut Guest<'_>, to: Va, from: Va, count: u32) -> Result<(), Halt> {
    if count == 0 {
        return Ok(());
    }
    let (mut to, mut from) = (to, from);
    let mut left = count;
    loop {
        let unit = guest.read::<N>(from)?;
        if unit == [0; N] || left <= 1 {
            break;
        }
        guest.write(to, &unit)?;
        left = left.wrapping_sub(1);
        from = next::<N>(from);
        to = next::<N>(to);
    }
    guest.write(to, &[0; N])
}

/// 0 で終わる `N` バイトの単位の列の、終わりの 0 を含めない単位の数。
pub(crate) fn length<const N: usize>(guest: &mut Guest<'_>, text: Va) -> Result<u32, Halt> {
    let mut at = text;
    let mut units = 0u32;
    while guest.read::<N>(at)? != [0; N] {
        at = next::<N>(at);
        units = units.wrapping_add(1);
    }
    Ok(units)
}

/// 数えられなければ 0 を答える。
fn counted(units: Result<u32, Halt>) -> Result<Answer, Halt> {
    Ok(match units.or_fault()? {
        Ok(units) => Answer::new(units),
        Err(_) => STOPPED,
    })
}

/// 書き先の終わりの 0 を探し、読み元を終わりの 0 まで読み切ってから、後ろのバイトから順に書く。
/// Windows は読み元が途中で読めなければ何も書かず (guest/lstr.golden の cat.edge_from)、書き先の後ろが
/// 書けなければ前のバイトも書かない (cat.edge)。lstrcpyA が前から書いて着いた所まで残すのと違う。lstrcatW も同じ
/// (guest/lstrw.golden の cat.edge と cat.edge_from)。
fn append<const N: usize>(guest: &mut Guest<'_>, to: Va, from: Va) -> Result<(), Halt> {
    let size: u32 = if N == 1 { 1 } else { 2 };
    let end = At { base: to.get(), offset: length::<N>(guest, to)?.wrapping_mul(size) }.address();
    let mut tail = Vec::new();
    let mut at = from;
    loop {
        let unit = guest.read::<N>(at)?;
        tail.extend_from_slice(&unit);
        if unit == [0; N] {
            break;
        }
        at = next::<N>(at);
    }
    for order in 0..tail.len() {
        if let Some((place, byte)) = backward_write(end, &tail, order) {
            guest.write(place, &[byte])?;
        }
    }
    Ok(())
}

/// `end` から `tail` を後ろのバイトから順に置くときの、`order` 番目の書き込み。
///
/// # 契約
/// - 拒む: `order` が長さ以上なら None
/// - 後: `end` + (長さ - 1 - `order`) (32 ビットで回る) の番地と `tail` の (長さ - 1 - `order`) 番目のバイト @kani(lstrcat_backward_writes)
fn backward_write(end: u32, tail: &[u8], order: usize) -> Option<(Va, u8)> {
    let (offset, &byte) = tail.iter().enumerate().rev().nth(order)?;
    // 番地は 32 ビットで回るので、ずれの下位 32 ビットを足す。
    let [b0, b1, b2, b3, ..] = offset.to_le_bytes();
    Some((Va::new(At { base: end, offset: u32::from_le_bytes([b0, b1, b2, b3]) }.address()), byte))
}

/// `lstrcpyA`: 写し終えれば `to`。
///
/// # Errors
///
/// 内部の障害。
///
/// # 契約
/// - 後: 上の通り @test(a_copy_stops_where_it_cannot_write) @test(sake::guests lstr::the_default_host_matches_windows)
pub fn lstrcpy_a(mut guest: Guest<'_>, (to, from): (TextOut<Ansi>, TextIn<Ansi>)) -> Result<Answer, Halt> {
    answer(copy_all::<1>(&mut guest, to.va(), from.va()), to.va())
}

/// `lstrcpyW`: 2 バイトの単位で [`lstrcpy_a`] と同じ。
///
/// # Errors
///
/// 内部の障害。
///
/// # 契約
/// - 後: 上の通り @test(a_wide_copy_keeps_the_units) @test(sake::guests lstrw::the_default_host_matches_windows)
pub fn lstrcpy_w(mut guest: Guest<'_>, (to, from): (TextOut<Wide>, TextIn<Wide>)) -> Result<Answer, Halt> {
    answer(copy_all::<2>(&mut guest, to.va(), from.va()), to.va())
}

/// `lstrcpynA`: `count` が 0 なら何もせず、他は終わりの 0 を含めて `count` バイトまで写して `to`。
///
/// # Errors
///
/// 内部の障害。
///
/// # 契約
/// - 後: 上の通り @test(a_counted_copy_ends_with_zero) @test(sake::guests lstr::the_default_host_matches_windows)
pub fn lstrcpyn_a(mut guest: Guest<'_>, (to, from, Capacity(count)): (TextOut<Ansi>, TextIn<Ansi>, Capacity)) -> Result<Answer, Halt> {
    answer(copy_counted::<1>(&mut guest, to.va(), from.va(), count), to.va())
}

/// `lstrcpynW`: 2 バイトの単位で [`lstrcpyn_a`] と同じ。
///
/// # Errors
///
/// 内部の障害。
///
/// # 契約
/// - 後: 上の通り @test(a_counted_copy_ends_with_zero) @test(sake::guests x64text::the_default_host_matches_windows)
pub fn lstrcpyn_w(mut guest: Guest<'_>, (to, from, Capacity(count)): (TextOut<Wide>, TextIn<Wide>, Capacity)) -> Result<Answer, Halt> {
    answer(copy_counted::<2>(&mut guest, to.va(), from.va(), count), to.va())
}

/// `lstrcatA`: 書き先の終わりに読み元を写し終えれば `to`。
///
/// # Errors
///
/// 内部の障害。
///
/// # 契約
/// - 後: 上の通り @test(an_append_writes_nothing_from_an_unreadable_source) @test(sake::guests lstr::the_default_host_matches_windows)
pub fn lstrcat_a(mut guest: Guest<'_>, (to, from): (TextOut<Ansi>, TextIn<Ansi>)) -> Result<Answer, Halt> {
    answer(append::<1>(&mut guest, to.va(), from.va()), to.va())
}

/// `lstrcatW`: 2 バイトの単位で [`lstrcat_a`] と同じ。
///
/// # Errors
///
/// 内部の障害。
///
/// # 契約
/// - 後: 上の通り @test(a_wide_append_keeps_the_units) @test(sake::guests lstrw::the_default_host_matches_windows)
pub fn lstrcat_w(mut guest: Guest<'_>, (to, from): (TextOut<Wide>, TextIn<Wide>)) -> Result<Answer, Halt> {
    answer(append::<2>(&mut guest, to.va(), from.va()), to.va())
}

/// `lstrlenA`: バイトの数。
///
/// # Errors
///
/// 内部の障害。
///
/// # 契約
/// - 後: 終わりの 0 を含めない数。NULL か、終わりまでに読めないアドレスがあれば 0 @test(lengths_count_units) @test(sake::guests lstr::the_default_host_matches_windows)
pub fn lstrlen_a(mut guest: Guest<'_>, (text,): (TextIn<Ansi>,)) -> Result<Answer, Halt> {
    counted(length::<1>(&mut guest, text.va()))
}

/// `lstrlenW`: 2 バイトの単位の数。
///
/// # Errors
///
/// 内部の障害。
///
/// # 契約
/// - 後: [`lstrlen_a`] と同じ @test(lengths_count_units) @test(sake::guests cmpw::the_default_host_matches_windows)
pub fn lstrlen_w(mut guest: Guest<'_>, (text,): (TextIn<Wide>,)) -> Result<Answer, Halt> {
    counted(length::<2>(&mut guest, text.va()))
}
