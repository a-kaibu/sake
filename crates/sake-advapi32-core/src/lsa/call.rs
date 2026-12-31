//! LSA の問い合わせの関数に共通の、ハンドルの確かめと、ブロックを取ってから書く続き。

#[cfg(test)]
mod tests;

use sake_winapi::word::Word;
use sake_save::Save;
use sake_winapi::alloc::Allocate;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Step};

use super::blocks::{Field, encode};
use super::{Access, Policies};
use crate::cases::LsaCase;

/// NULL のハンドルの NTSTATUS。
pub const INVALID_HANDLE: u32 = 0xC000_0008;
/// 閉じたハンドルを使ったときの RPC の NTSTATUS。
pub const CLOSED_CONTEXT: u32 = 0xC003_0004;

/// 問い合わせの関数の借りる状態。
pub struct Lsa<'a> {
    /// 開いたポリシー。
    pub policies: &'a Policies,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// ハンドル `handle` の指すもの。
///
/// # 契約
/// - 拒む: NULL は [`INVALID_HANDLE`]、閉じたハンドルは [`CLOSED_CONTEXT`] の NTSTATUS。開いたことの無いものは `Err(None)`
/// - 後: 開いているハンドルは開いたときの権利 @test(only_an_open_handle_has_rights)
pub fn access(policies: &Policies, handle: u32) -> Result<Access, Option<u32>> {
    match policies.access(handle) {
        Some(access) => Ok(access),
        None if handle == 0 => Err(Some(INVALID_HANDLE)),
        None if policies.closed(handle) => Err(Some(CLOSED_CONTEXT)),
        None => Err(None),
    }
}

/// ハンドル `handle` の権利か、呼び出しがそのまま答える NTSTATUS。
///
/// # 契約
/// - 拒む: 開いたことの無いハンドル
/// - 後: [`access`] の分け方と同じ @test(only_an_open_handle_has_rights)
pub fn granted(policies: &Policies, handle: u32) -> Result<Result<Access, u32>, Halt> {
    match access(policies, handle) {
        Ok(access) => Ok(Ok(access)),
        Err(Some(status)) => Ok(Err(status)),
        Err(None) => Err(unknown()),
    }
}

/// 開いたことの無いハンドル。
#[must_use]
pub fn unknown() -> Halt {
    Halt::Refused(LsaCase::UnknownPolicy.into())
}

/// ブロックの番地を受け取る所と、その中身。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Block {
    /// 番地を書く所。
    pub out: WordOut,
    /// ブロックの欄の並び。
    pub fields: Vec<Field>,
}

/// ブロックを取った後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Pending {
    /// 取るブロック。
    blocks: Vec<Block>,
    /// 答える NTSTATUS。
    status: u32,
    /// 32 ビットの値を書く所と値。
    count: Option<(Va, u32)>,
}

/// 呼んだプログラムの番地の幅。
#[must_use]
pub const fn width(out: WordOut) -> Word {
    if out.is_narrow() { Word::Narrow } else { Word::Wide }
}

/// `out` へ番地 `value` を書く。
///
/// # Errors
///
/// 書けなければ [`Halt::Fault`]。
pub fn point(guest: &mut Guest<'_>, out: WordOut, value: u32) -> Result<(), Halt> {
    guest.write(out.at(), &out.encoded(value))
}

/// `blocks` を取って書いた後に `status` を答える続き。`count` は番地の後で書く 32 ビットの値。
///
/// # Errors
///
/// 中身がブロックに収まらない。
pub fn give(blocks: Vec<Block>, status: u32, count: Option<(Va, u32)>) -> Result<Step<Allocate, Pending>, Halt> {
    let mut sizes = Vec::new();
    for block in &blocks {
        let bytes = encode(&block.fields, 0, width(block.out)).ok_or(Halt::Refused(LsaCase::HeapExhausted.into()))?;
        sizes.push(u32::try_from(bytes.len()).map_err(|_| Halt::Refused(LsaCase::HeapExhausted.into()))?);
    }
    Ok(Step::Ask(Allocate(sizes), Pending { blocks, status, count }))
}

/// 取れたブロックへ中身を書き、番地と数を渡す。
///
/// # 契約
/// - 後: それぞれの番地を受け取る所にブロックの番地を書き、決めた NTSTATUS を答える @test(every_block_is_written_and_handed_out)
///
/// # Errors
///
/// 取れなかったか、書けない。
pub fn finish(mut guest: Guest<'_>, pending: Pending, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Pending>, Halt> {
    let exhausted = || Halt::Refused(LsaCase::HeapExhausted.into());
    let taken = reply.ok_or_else(exhausted)?;
    for (block, at) in pending.blocks.iter().zip(taken) {
        let bytes = encode(&block.fields, at, width(block.out)).ok_or_else(exhausted)?;
        guest.write(Va::new(at), &bytes)?;
        point(&mut guest, block.out, at)?;
    }
    if let Some((at, value)) = pending.count {
        guest.write(at, &value.to_le_bytes())?;
    }
    Ok(Step::Done(Answer::new(pending.status)))
}
