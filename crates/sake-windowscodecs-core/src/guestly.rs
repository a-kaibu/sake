//! ゲストのメモリから方法の呼び先と矩形を読む。

use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke};
use sake_winapi::step::Halt;

use crate::grid::Grid;
use crate::rect::Words;

/// 物 `this` の今の表の `slot` 番目の方法を、`args` で呼ぶ頼み。表を読めなければ access violation。
pub(crate) fn method(guest: &mut Guest<'_>, this: u32, slot: u32, args: Vec<Argument>) -> Result<Invoke, Halt> {
    let table = u32::from_le_bytes(guest.read::<4>(Va::new(this))?);
    let target = u32::from_le_bytes(guest.read::<4>(Va::new(Grid { at: table, stride: 4 }.row(slot)))?);
    Ok(Invoke { target, args })
}

/// 番地 `rect` の WICRect の四つの語。読めなければ access violation。
pub(crate) fn words_at(guest: &mut Guest<'_>, rect: Va) -> Result<Words, Halt> {
    let bytes = guest.read::<16>(rect)?;
    let (edges, _) = bytes.as_chunks::<4>();
    let mut words = [0; 4];
    for (word, edge) in words.iter_mut().zip(edges) {
        *word = i32::from_le_bytes(*edge);
    }
    Ok(words)
}
