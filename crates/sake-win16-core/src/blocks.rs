//! 大域ヒープ: 一つの塊が一つ (64 KiB を超えれば続き) のセグメント。
//!
//! 領域を取って返すのは使う側で、ここは塊の表とセレクターを合わせて変える。

use core::num::NonZeroU32;

use sake_mem::guest::Va;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_win16::far::FarPointer;
use sake_win16::global;
use sake_win16::selector::{Block, NotHead, Usage};

use crate::system::System;

/// 塊。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Piece {
    /// 頭の番地。
    #[save(1)]
    pub base: Va,
    /// バイト数。
    #[save(2)]
    pub size: u32,
    /// 動かせる (ハンドルはセレクターの最下位を落とした値)。
    #[save(3)]
    pub movable: bool,
    /// 錠の数。
    #[save(4)]
    pub locks: u8,
}

/// 大域ヒープの塊 (鍵は頭のセレクター)。
#[derive(Debug, Default, Save)]
#[save(transparent)]
pub struct Global(BTreeMap<u16, Piece>);

/// 新しい塊にする領域。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    /// 頭の番地。
    pub base: Va,
    /// 塊のバイト数。
    pub size: NonZeroU32,
}

impl Room {
    /// 領域の全てを指すセグメントの範囲。
    const fn block(self) -> Option<Block> {
        Block::new(self.base.get(), self.size, Usage::Data)
    }
}

/// 表とセレクターが食い違っているか、領域が 32 ビットの番地に収まらない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Torn;

impl From<NotHead> for Torn {
    fn from(NotHead: NotHead) -> Torn {
        Torn
    }
}

impl Global {
    /// ハンドルかセレクター `value` の塊の写し。
    ///
    /// # 契約
    /// - 拒む: 塊のハンドルでもセレクターでもなければ `None`
    /// - 後: 塊 @test(blocks_follow_their_model)
    #[must_use]
    pub fn get(&self, value: u32) -> Option<Piece> {
        self.0.get(&global::head(value)).copied()
    }

    /// 塊 `value` の錠を一つ増やす。答えは塊の頭の far の番地。動かせない塊の錠は数えない。
    ///
    /// # 契約
    /// - 拒む: 塊でなければ `None`
    /// - 後: 頭のセレクターの位置 0 @test(blocks_follow_their_model)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<u32>)]
    pub fn lock(&mut self, value: u32) -> Option<u32> {
        let selector = global::head(value);
        let piece = self.0.get_mut(&selector)?;
        if piece.movable {
            piece.locks = piece.locks.saturating_add(1);
        }
        Some(FarPointer { selector, offset: 0 }.to_u32())
    }

    /// 塊 `value` の錠を一つ減らす。答えは残りの錠の数。
    ///
    /// # 契約
    /// - 拒む: 塊でなければ `None`
    /// - 後: 0 より減らない @test(blocks_follow_their_model)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<u8>)]
    pub fn unlock(&mut self, value: u32) -> Option<u8> {
        let piece = self.0.get_mut(&global::head(value))?;
        piece.locks = piece.locks.saturating_sub(1);
        Some(piece.locks)
    }
}

impl System {
    /// 領域 `room` を新しい塊にする。答えはハンドル。
    ///
    /// # 契約
    /// - 拒む: 領域が番地に収まらなければ `Torn`
    /// - 後: 動かせる塊のハンドルはセレクターの最下位を落とした値、固定の塊はセレクターそのもの。セレクターが足りなければ `None` @test(blocks_follow_their_model)
    #[flux_rs::spec(fn(&mut Self, Room, bool) -> Result<Option<u16>, Torn>)]
    pub fn global_place(&mut self, room: Room, movable: bool) -> Result<Option<u16>, Torn> {
        let block = room.block().ok_or(Torn)?;
        let Ok(selector) = self.selectors.place(block) else { return Ok(None) };
        self.global.0.insert(selector.get(), Piece { base: room.base, size: room.size.get(), movable, locks: 0 });
        Ok(Some(global::handle(selector.get(), movable)))
    }

    /// 塊 `handle` を表から外す。答えは空ける領域。塊でなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 表とセレクターが食い違っていれば `Torn`
    /// - 後: セレクターを空け、塊の頭の番地を返す @test(blocks_follow_their_model)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<Option<Va>, Torn>)]
    pub fn global_remove(&mut self, handle: u32) -> Result<Option<Va>, Torn> {
        let selector = global::head(handle);
        let Some(piece) = self.global.0.remove(&selector) else { return Ok(None) };
        self.selectors.release(selector)?;
        Ok(Some(piece.base))
    }

    /// 塊 `handle` を、中身を写し終えた領域 `room` へ移す。答えは、もう使わない領域。
    ///
    /// # 契約
    /// - 拒む: 塊でないか、領域が番地に収まらなければ `Torn`
    /// - 後: 同じハンドルが新しい領域を指し、前の領域を返す。セレクターが足りなければ何も変えず、新しい領域を返す @test(blocks_follow_their_model)
    #[flux_rs::spec(fn(&mut Self, u32, Room) -> Result<Moved, Torn>)]
    pub fn global_move(&mut self, handle: u32, room: Room) -> Result<Moved, Torn> {
        let selector = global::head(handle);
        let piece = self.global.0.get_mut(&selector).ok_or(Torn)?;
        if self.selectors.replace(selector, room.block().ok_or(Torn)?)?.is_err() {
            return Ok(Moved::Refused);
        }
        let old = core::mem::replace(piece, Piece { base: room.base, size: room.size.get(), ..*piece });
        Ok(Moved::From(old.base))
    }
}

/// 塊を移した結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moved {
    /// 移した。塊がいた領域の頭。
    From(Va),
    /// セレクターが足りず、移していない。
    Refused,
}

#[cfg(test)]
mod tests;
