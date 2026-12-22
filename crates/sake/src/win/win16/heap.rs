//! 大域ヒープ: 一つの塊が一つ (64 KiB を超えれば続き) のセグメント。

use std::collections::BTreeMap;

use core::num::NonZeroU32;

use sake_win16::selector::{Block, Usage};

use crate::end::End;
use crate::guest::{PageLen, Va};
use crate::win::env::abi::{self, Guest};
use crate::win::kernel32::vm::Origin;
use crate::win::{Env, Windows, state};

/// 塊。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Piece {
    pub(super) base: Va,
    pub(super) size: u32,
    /// 動かせる (ハンドルはセレクターの最下位を落とした値)。
    pub(super) movable: bool,
    pub(super) locks: u8,
}

/// 大域ヒープの塊 (鍵は頭のセレクター)。
#[derive(Debug, Default)]
pub(super) struct Global(BTreeMap<u16, Piece>);

impl Global {
    /// ハンドルかセレクター `value` の塊の写し。
    ///
    /// # 契約
    /// - 拒む: 塊のハンドルでもセレクターでもなければ `None`
    /// - 後: 塊 @test(sake::win16 the_global_heap_hands_out_selectors)
    ///
    /// 篩型で絞らない: 値はプログラムが渡したまま (塊でなければ None で返す)
    #[flux_rs::spec(fn(&Self, u32) -> Option<Piece>)]
    pub(super) fn get(&self, value: u32) -> Option<Piece> {
        let selector = u16::try_from(value & 0xFFFF).ok()? | 1;
        self.0.get(&selector).copied()
    }

    /// ハンドルかセレクター `value` の塊。
    ///
    /// # 契約
    /// - 拒む: 塊のハンドルでもセレクターでもなければ `None`
    /// - 後: 頭のセレクターと、塊を借りる参照 @test(sake::win16 the_global_heap_hands_out_selectors)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<(u16, &mut Piece)>)]
    pub(super) fn find(&mut self, value: u32) -> Option<(u16, &mut Piece)> {
        let selector = u16::try_from(value & 0xFFFF).ok()? | 1;
        self.0.get_mut(&selector).map(|piece| (selector, piece))
    }
}

/// 塊の大きさ (16 バイトの倍数へ切り上げる)。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: 16 の倍数へ切り上げた大きさ (0 は 16) @test(sake::win16 the_global_heap_hands_out_selectors)
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(u32) -> Option<NonZeroU32>)]
fn rounded(size: u32) -> Option<NonZeroU32> {
    NonZeroU32::new(size.max(1).checked_next_multiple_of(16)?)
}

impl Windows {
    /// 領域を取って、塊の範囲を作る。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`。場所か資源が無ければ `Ok(None)`
    /// - 後: 取った領域の頭と、その範囲
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 領域を取った後で止まる
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, NonZeroU32) -> Result<Option<(Va, Block)>, End>)]
    fn block16(&mut self, env: &mut Env<'_>, size: NonZeroU32) -> Result<Option<(Va, Block)>, End> {
        let Some(len) = PageLen::granules(size.get()) else { return Ok(None) };
        let Ok(base) = self.allocate(env, len, Origin::Virtual)? else { return Ok(None) };
        let block = Block::new(base.get(), size, Usage::Data).ok_or(state("大域ヒープの塊の範囲"))?;
        Ok(Some((base, block)))
    }

    /// 大域ヒープの塊を取る。答えはハンドル (取れなければ 0)。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 動かせる塊のハンドルはセレクターの最下位を落とした値、固定の塊はセレクターそのもの。取れなければ 0 @test(sake::win16 the_global_heap_hands_out_selectors)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 領域を取った後で止まる
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, u32, bool) -> Result<u32, End>)]
    pub(super) fn global_take(&mut self, env: &mut Env<'_>, size: u32, movable: bool) -> Result<u32, End> {
        let Some(size) = rounded(size) else { return Ok(0) };
        let Some((base, block)) = self.block16(env, size)? else { return Ok(0) };
        let system = self.win16.running_mut()?;
        let Ok(selector) = system.selectors.place(block) else {
            self.release(env, base)?;
            return Ok(0);
        };
        system.global.0.insert(selector.get(), Piece { base, size: size.get(), movable, locks: 0 });
        Ok(u32::from(if movable { selector.get() & !1 } else { selector.get() }))
    }

    /// 塊を返す。答えは成り立ったか。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 塊なら領域とセレクターを空けて真 @test(sake::win16 the_global_heap_hands_out_selectors)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 表から外した後で止まる
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, u32) -> Result<bool, End>)]
    pub(super) fn global_drop(&mut self, env: &mut Env<'_>, handle: u32) -> Result<bool, End> {
        let system = self.win16.running_mut()?;
        let Some((selector, _)) = system.global.find(handle) else { return Ok(false) };
        let piece = system.global.0.remove(&selector).ok_or(state("大域ヒープの塊"))?;
        system.selectors.release(selector).map_err(|_| state("大域ヒープのセレクター"))?;
        self.release(env, piece.base)?;
        Ok(true)
    }

    /// 塊の大きさを変える。答えはハンドル (変えられなければ 0)。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 中身を残して大きさを変え、同じハンドルを返す。変えられなければ何も変えず 0 @test(sake::win16 the_global_heap_hands_out_selectors)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 新しい領域を取った後で止まる
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, u32, u32) -> Result<u32, End>)]
    pub(super) fn global_resize(&mut self, env: &mut Env<'_>, handle: u32, size: u32) -> Result<u32, End> {
        let Some(size) = rounded(size) else { return Ok(0) };
        let system = self.win16.running_mut()?;
        let Some((selector, piece)) = system.global.find(handle) else { return Ok(0) };
        let old = *piece;
        let Some((base, block)) = self.block16(env, size)? else { return Ok(0) };
        let mut kept = vec![0; usize::try_from(old.size.min(size.get())).map_err(|_| state("塊の大きさ"))?];
        abi::read_into(self.core.process, env, old.base, &mut kept).or_fault()?.map_err(|_| state("大域ヒープの塊を読めない"))?;
        abi::write_bytes(self.core.process, env, base, &kept).or_fault()?.map_err(|_| state("大域ヒープの塊へ書けない"))?;
        let system = self.win16.running_mut()?;
        let placed = system.selectors.replace(selector, block).map_err(|_| state("大域ヒープのセレクター"))?;
        if placed.is_err() {
            self.release(env, base)?;
            return Ok(0);
        }
        system.global.0.insert(selector, Piece { base, size: size.get(), ..old });
        self.release(env, old.base)?;
        Ok(handle)
    }
}
