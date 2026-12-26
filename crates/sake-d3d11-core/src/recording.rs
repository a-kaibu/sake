//! 遅延コンテキストの写し (Map) の帳簿。
//!
//! 写す領域を確保して返すのは `sake-dxgi` で、ここはどの領域がどの番の写しかを持つだけである。帳簿を変える方法は確保できた領域を
//! 受けるので、確保に失敗した写しは帳簿を変えない。

use sake_save::Save;

use crate::lives::Id;

/// 資源の番。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sub {
    /// 資源。
    pub resource: Id,
    /// 番の番号。
    pub sub: u32,
}

/// 写しに渡した領域。
#[derive(Clone, Copy, Debug, Save)]
pub struct Mapped<A> {
    /// 写した資源。
    #[save(1)]
    pub resource: Id,
    /// 写した番。
    #[save(2)]
    pub sub: u32,
    /// 渡したゲストの領域。
    #[save(3)]
    pub memory: A,
    /// 領域のバイト数。
    #[save(4)]
    pub len: u32,
    /// Unmap の前か。
    #[save(5)]
    pub open: bool,
}

/// この列で捨てて写した領域 `maps` (新しい順に後ろ) のうち、番 `at` の今の領域。
fn latest<A>(maps: &mut [Mapped<A>], at: Sub) -> Option<&mut Mapped<A>> {
    maps.iter_mut().rev().find(|mapped| mapped.resource == at.resource && mapped.sub == at.sub)
}

/// WRITE_DISCARD: 番 `at` に、確保した `len` バイトの領域 `memory` を開く。前の領域は閉じ、書かない。
///
/// # 契約
/// - 後: 番の今の領域は `memory` で開いていて、前の領域は閉じている @test(discarding_replaces_the_region_of_the_part)
/// - 変える: maps
/// - 失敗: 無い
///
/// 篩型で絞らない: 長さはどの値でも (持つだけ)
pub fn discard<A>(maps: &mut Vec<Mapped<A>>, at: Sub, memory: A, len: u32) {
    if let Some(previous) = latest(maps, at) {
        previous.open = false;
    }
    maps.push(Mapped { resource: at.resource, sub: at.sub, memory, len, open: true });
}

/// WRITE_NO_OVERWRITE: この列で捨てた番 `at` の領域をもう一度開く。
///
/// # 契約
/// - 後: 捨てた後なら、今の領域を開いてその番地。捨てる前は `None` で何も変えない @test(writing_without_discard_needs_an_earlier_discard)
/// - 変える: maps
/// - 失敗: 変えない
///
/// 篩型で絞らない: 番はどの値でも (探すだけ)
pub fn reopen<A: Copy>(maps: &mut [Mapped<A>], at: Sub) -> Option<A> {
    let mapped = latest(maps, at)?;
    mapped.open = true;
    Some(mapped.memory)
}

/// Unmap: 番 `at` の開いている領域を閉じる。
///
/// # 契約
/// - 後: 開いていれば閉じてその写し (中身を書く命令にする)。開いていなければ `None` @test(closing_returns_each_open_region_once)
/// - 変える: maps
/// - 失敗: 変えない
///
/// 篩型で絞らない: 番はどの値でも (探すだけ)
pub fn close<A: Copy>(maps: &mut [Mapped<A>], at: Sub) -> Option<Mapped<A>> {
    let mapped = latest(maps, at).filter(|mapped| mapped.open)?;
    mapped.open = false;
    Some(*mapped)
}

#[cfg(test)]
mod tests;
