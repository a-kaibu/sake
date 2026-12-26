//! 局所ヒープ: 自動データの中の一続きの範囲を、固定か動かせる塊に分ける。
//!
//! 動かせる塊のハンドルは、ヒープの中の欄の位置である。欄の最初の語は塊の位置で、プログラムは `*(char **)h` で塊の位置を
//! 読む。欄の語をゲストのメモリへ書くのと、塊の中身を写すのは使う側が行い、ここは範囲だけを持つ。
//!
//! 塊は 4 の倍数の位置に置き、ハンドルは 4 で割って 2 余る位置にする。固定の塊のハンドルは塊の位置そのものなので、二つは
//! 値だけで分かれる。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_ordered::BTreeMap;
use core::ops::Range;

/// 塊の位置と大きさの刻み。
const GRAIN: u32 = 4;
/// ハンドルが欄の塊の頭から離れるバイト数。
const HANDLE: u16 = 2;

/// 塊の持ち主。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Owner {
    /// 固定の塊。
    #[save(1)]
    Fixed,
    /// ハンドルの欄。
    #[save(2)]
    Slot,
    /// 動かせる塊の中身。
    #[save(3)]
    Movable,
}

/// ヒープの中の一続きの範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Piece {
    #[save(1)]
    owner: Owner,
    /// 求められたバイト数。
    #[save(2)]
    size: u16,
}

/// 動かせる塊。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Movable {
    /// 中身の位置。捨てた塊には無い。
    #[save(1)]
    at: Option<u16>,
    /// 錠の数。
    #[save(2)]
    locks: u8,
}

/// 局所ヒープ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Local {
    #[save(1)]
    first: u32,
    #[save(2)]
    end: u32,
    #[save(3)]
    pieces: BTreeMap<u16, Piece>,
    #[save(4)]
    handles: BTreeMap<u16, Movable>,
}

/// 塊を置ける空きが無い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exhausted;

/// どの塊のハンドルでもない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unknown;

/// 塊の中身の在りか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    /// 位置。捨てた塊には無い。
    pub at: Option<u16>,
    /// 求められたバイト数 (捨てた塊は 0)。
    pub size: u16,
}

/// 塊の大きさを変える求め。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    /// 新しい大きさ。
    pub size: u16,
    /// 別の位置へ移してよい (LMEM_MOVEABLE)。
    pub moveable: bool,
}

/// 大きさを変えた塊。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resized {
    /// 変えた後のハンドル (固定の塊は動くと変わる)。
    pub handle: u16,
    /// 前の在りか。
    pub from: Found,
    /// 今の在りか。
    pub to: Found,
}

/// 求められた `size` バイトの塊が占めるバイト数。
///
/// # 契約
/// - 後: `size` と 1 の大きい方以上の、最も小さい 4 の倍数 @kani(rooms_hold_what_was_asked)
///
/// 篩型で絞らない: 大きさはどの値でも (17 ビットに収まる)
fn room(size: u16) -> u32 {
    u32::from(size.max(1)).next_multiple_of(GRAIN)
}

impl Local {
    /// 番地の範囲 `addresses` の、塊の無いヒープ。
    ///
    /// # 契約
    /// - 後: 塊は全て範囲の中に置く @test(pieces_never_meet)
    ///
    /// 篩型で絞らない: 範囲はどの値でも (空なら何も置けない)
    #[must_use]
    pub fn new(addresses: Range<u16>) -> Local {
        Local { first: u32::from(addresses.start).next_multiple_of(GRAIN), end: u32::from(addresses.end), pieces: BTreeMap::new(), handles: BTreeMap::new() }
    }

    /// `size` バイトの塊を置ける、`from` 以上で最も低い位置。塊 `own` は無いものとして探す。
    ///
    /// # 契約
    /// - 拒む: 空きが無ければ `None`
    /// - 後: 他の塊に重ならない最も低い位置 @test(pieces_never_meet)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (入らなければ None で返す)
    fn gap(&self, from: u32, size: u16, own: Option<u16>) -> Option<u16> {
        let mut at = from;
        for (&start, piece) in &self.pieces {
            if Some(start) == own {
                continue;
            }
            if at.checked_add(room(size))? <= u32::from(start) {
                break;
            }
            at = at.max(u32::from(start).checked_add(room(piece.size))?);
        }
        if at.checked_add(room(size))? > self.end { None } else { u16::try_from(at).ok() }
    }

    /// 塊 `at` を動かさずに `size` バイトにできるか。
    ///
    /// # 契約
    /// - 後: 次の塊かヒープの終わりまでに入るなら真 @test(pieces_grow_in_place_when_they_can)
    ///
    /// 篩型で絞らない: 位置と大きさはどの値でも (比べるだけ)
    fn fits(&self, at: u16, size: u16) -> bool {
        let next = self.pieces.keys().find(|start| **start > at).map(|start| u32::from(*start)).absent(Absent::NotFound, self.end);
        u32::from(at).saturating_add(room(size)) <= next
    }

    /// 固定の塊を取る。答えは塊の位置で、ハンドルでもある。
    ///
    /// # 契約
    /// - 拒む: 空きが無ければ [`Exhausted`]
    /// - 後: 4 の倍数の位置の `size` バイト @test(pieces_never_meet)
    /// - 変える: self.pieces
    /// - 失敗: 何も変えない @test(a_full_heap_refuses)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (入らなければ Err で返す)
    #[flux_rs::spec(fn(&mut Self, u16) -> Result<u16, Exhausted>)]
    pub fn fixed(&mut self, size: u16) -> Result<u16, Exhausted> {
        let at = self.gap(self.first, size, None).ok_or(Exhausted)?;
        self.pieces.insert(at, Piece { owner: Owner::Fixed, size });
        Ok(at)
    }

    /// 動かせる塊を取る。答えはハンドルで、大きさ 0 なら中身の無い (捨てた) 塊。
    ///
    /// # 契約
    /// - 拒む: 欄か中身の空きが無ければ [`Exhausted`]
    /// - 後: 4 で割って 2 余るハンドルと、その中身 @test(pieces_never_meet) @test(handles_and_addresses_are_told_apart)
    /// - 変える: self.pieces, self.handles
    /// - 失敗: 何も変えない @test(a_full_heap_refuses)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (入らなければ Err で返す)
    #[flux_rs::spec(fn(&mut Self, u16) -> Result<u16, Exhausted>)]
    pub fn movable(&mut self, size: u16) -> Result<u16, Exhausted> {
        let slot = self.gap(self.first, 1, None).ok_or(Exhausted)?;
        let handle = slot.checked_add(HANDLE).ok_or(Exhausted)?;
        // 欄は最も低い空きなので、中身を置ける空きは欄の後ろにしか無い。
        let after = u32::from(slot).saturating_add(room(1));
        let at = if size == 0 { None } else { Some(self.gap(after, size, None).ok_or(Exhausted)?) };
        self.pieces.insert(slot, Piece { owner: Owner::Slot, size: 1 });
        if let Some(at) = at {
            self.pieces.insert(at, Piece { owner: Owner::Movable, size });
        }
        self.handles.insert(handle, Movable { at, locks: 0 });
        Ok(handle)
    }

    /// ハンドル `handle` の中身の在りか。
    ///
    /// # 契約
    /// - 拒む: 固定の塊の位置でも動かせる塊のハンドルでもなければ [`Unknown`]
    /// - 後: 中身の位置と求められた大きさ @test(handles_and_addresses_are_told_apart)
    ///
    /// 篩型で絞らない: ハンドルはプログラムが渡したまま (知らなければ Err で返す)
    pub fn find(&self, handle: u16) -> Result<Found, Unknown> {
        let size = |at: u16, owner| self.pieces.get(&at).filter(|piece| piece.owner == owner).map(|piece| piece.size).ok_or(Unknown);
        match self.handles.get(&handle) {
            Some(Movable { at: Some(at), .. }) => Ok(Found { at: Some(*at), size: size(*at, Owner::Movable)? }),
            Some(Movable { at: None, .. }) => Ok(Found { at: None, size: 0 }),
            None => Ok(Found { at: Some(handle), size: size(handle, Owner::Fixed)? }),
        }
    }

    /// 塊 `handle` を返す。錠が掛かっていても返す。
    ///
    /// # 契約
    /// - 拒む: 塊のハンドルでなければ [`Unknown`]
    /// - 後: 塊の範囲 (動かせる塊は欄も) が空く @test(handles_and_addresses_are_told_apart)
    /// - 変える: self.pieces, self.handles
    /// - 失敗: 何も変えない @test(handles_and_addresses_are_told_apart)
    ///
    /// 篩型で絞らない: ハンドルはプログラムが渡したまま (知らなければ Err で返す)
    #[flux_rs::spec(fn(&mut Self, u16) -> Result<(), Unknown>)]
    pub fn free(&mut self, handle: u16) -> Result<(), Unknown> {
        let found = self.find(handle)?;
        if self.handles.remove(&handle).is_some() {
            self.pieces.remove(&handle.saturating_sub(HANDLE));
        }
        if let Some(at) = found.at {
            self.pieces.remove(&at);
        }
        Ok(())
    }

    /// 塊 `handle` を `size` バイトにする。`moveable` (`LMEM_MOVEABLE`) は、固定の塊と錠の掛かった塊を動かすのを許す。
    ///
    /// # 契約
    /// - 拒む: 塊のハンドルでなければ [`Unknown`]。動かせないか空きが無ければ `Ok(Err(Exhausted))`
    /// - 後: 次の塊まで空いていれば同じ位置のまま、無ければ別の位置へ移した在りか。錠の無い動かせる塊を `moveable` で 0 バイトにすると
    ///   中身を捨てる @test(pieces_grow_in_place_when_they_can) @test(locked_and_fixed_pieces_stay) @test(discarding_keeps_the_handle)
    /// - 変える: self.pieces, self.handles
    /// - 失敗: 何も変えない @test(locked_and_fixed_pieces_stay)
    ///
    /// 篩型で絞らない: ハンドルと大きさはプログラムが渡したまま (できなければ Err で返す)
    #[flux_rs::spec(fn(&mut Self, u16, Wanted) -> Result<Result<Resized, Exhausted>, Unknown>)]
    pub fn resize(&mut self, handle: u16, wanted: Wanted) -> Result<Result<Resized, Exhausted>, Unknown> {
        let Wanted { size, moveable } = wanted;
        let from = self.find(handle)?;
        let locks = self.handles.get(&handle).map(|movable| movable.locks);
        let discard = size == 0 && moveable && locks == Some(0);
        let stay = from.at.filter(|at| self.fits(*at, size));
        let to = match (discard, stay) {
            (true, _) => None,
            (false, Some(at)) => Some(at),
            (false, None) => self.gap(self.first, size, from.at).filter(|_| moveable || locks == Some(0)),
        };
        if to.is_none() && !discard {
            return Ok(Err(Exhausted));
        }
        if let Some(at) = from.at {
            self.pieces.remove(&at);
        }
        if let Some(at) = to {
            self.pieces.insert(at, Piece { owner: if locks.is_some() { Owner::Movable } else { Owner::Fixed }, size });
        }
        if let Some(movable) = self.handles.get_mut(&handle) {
            movable.at = to;
        }
        let handle = match (locks, to) {
            (None, Some(at)) => at,
            (Some(_), _) | (None, None) => handle,
        };
        Ok(Ok(Resized { handle, from, to: Found { at: to, size } }))
    }

    /// 塊 `handle` に錠を掛ける。固定の塊と捨てた塊は数えない。
    ///
    /// # 契約
    /// - 拒む: 塊のハンドルでなければ [`Unknown`]
    /// - 後: 錠の数を 1 増やし (255 で止まる)、中身の在りかを返す @test(locks_are_counted)
    /// - 変える: self.handles
    /// - 失敗: 何も変えない @test(locks_are_counted)
    ///
    /// 篩型で絞らない: ハンドルはプログラムが渡したまま (知らなければ Err で返す)
    #[flux_rs::spec(fn(&mut Self, u16) -> Result<Found, Unknown>)]
    pub fn lock(&mut self, handle: u16) -> Result<Found, Unknown> {
        let found = self.find(handle)?;
        if let Some(movable) = self.handles.get_mut(&handle)
            && movable.at.is_some()
        {
            movable.locks = movable.locks.saturating_add(1);
        }
        Ok(found)
    }

    /// 塊 `handle` の錠を外す。
    ///
    /// # 契約
    /// - 拒む: 塊のハンドルでなければ [`Unknown`]
    /// - 後: 錠の数を 1 減らし (0 で止まる)、残りの数を返す。固定の塊は 0 @test(locks_are_counted)
    /// - 変える: self.handles
    /// - 失敗: 何も変えない @test(locks_are_counted)
    ///
    /// 篩型で絞らない: ハンドルはプログラムが渡したまま (知らなければ Err で返す)
    #[flux_rs::spec(fn(&mut Self, u16) -> Result<u8, Unknown>)]
    pub fn unlock(&mut self, handle: u16) -> Result<u8, Unknown> {
        self.find(handle)?;
        let Some(movable) = self.handles.get_mut(&handle) else { return Ok(0) };
        movable.locks = movable.locks.saturating_sub(1);
        Ok(movable.locks)
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
