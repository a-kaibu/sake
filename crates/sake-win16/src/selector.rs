//! セレクターの表: 16 ビットのプログラムが見る番地 (セレクターと位置) を、32 ビットの番地へ結ぶ。
//!
//! セレクターは、下の 2 ビットが特権の要求、次の 1 ビットが表の種類 (LDT は 1)、上の 13 ビットが表の中の位置である。
//! メモリの塊は 64 KiB ごとに続きの位置のセレクターを持つので、プログラムは `__AHINCR` (8) を足して次の 64 KiB へ進める。

use core::num::NonZeroU32;

/// 一つのセレクターで届く大きさ。塊はこの大きさごとに次のセレクターを持つ。
const TILE: u32 = 0x1_0000;
/// 表の種類が LDT で、特権の要求が 3。
const LDT_RING3: u16 = 7;
/// 表の種類のビット (LDT は 1)。
const LDT: u16 = 4;
/// LDT に入る記述子の数。
const CAPACITY: usize = 0x2000;
/// 配り始める位置。32 より小さいモジュールとインスタンスの番号は `LoadLibrary` と `WinExec` の失敗を表すので、
/// そこに当たるセレクターは配らない。
const FIRST: usize = 4;

/// メモリの塊の使い道。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Usage {
    /// 読んで実行できる。書けない。
    Code,
    /// 読み書きできる。実行できない。
    Data,
}

/// 32 ビットの番地の空間に収まるメモリの塊。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    base: u32,
    length: NonZeroU32,
    usage: Usage,
}

impl Block {
    /// `base` からの `length` バイト。
    ///
    /// # 契約
    /// - 拒む: 終わりが 32 ビットの番地の空間を越えるなら `None`
    /// - 後: 渡した範囲と使い道を持つ @kani(tiles_cover_the_block)
    ///
    /// 篩型で絞らない: 範囲はどの値でも (越えるなら None で返す)
    #[flux_rs::spec(fn(u32, NonZeroU32, Usage) -> Option<Block>)]
    #[must_use]
    pub const fn new(base: u32, length: NonZeroU32, usage: Usage) -> Option<Block> {
        match base.checked_add(length.get().saturating_sub(1)) {
            Some(_) => Some(Block { base, length, usage }),
            None => None,
        }
    }

    /// 塊の頭から `index` 番目のセレクターの記述子。
    ///
    /// # 契約
    /// - 拒む: 頭がその位置に届かなければ `None`
    /// - 後: 頭から 64 KiB × `index` の番地から、塊の終わりまで @kani(tiles_cover_the_block)
    ///
    /// 篩型で絞らない: 位置はどの値でも (届かなければ None で返す)
    #[flux_rs::spec(fn(Self, u32) -> Option<Descriptor>)]
    const fn tile(self, index: u32) -> Option<Descriptor> {
        let Some(offset) = index.checked_mul(TILE) else { return None };
        let last = self.length.get().saturating_sub(1);
        match (self.base.checked_add(offset), last.checked_sub(offset)) {
            (Some(base), Some(last)) => Some(Descriptor { base, last, usage: self.usage }),
            _ => None,
        }
    }
}

/// 一つのセレクターが指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Descriptor {
    /// 位置 0 の番地。
    pub base: u32,
    /// 届く最後の位置。
    pub last: u32,
    /// 使い道。
    pub usage: Usage,
}

/// 表が配ったセレクター。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selector(u16);

impl Selector {
    /// 表の `index` 番目を指すセレクター。
    ///
    /// # 契約
    /// - 拒む: 表の大きさを越える位置なら `None`
    /// - 後: [`place_of`] が `index` に戻す @kani(selectors_name_their_place)
    ///
    /// 篩型で絞らない: 位置はどの値でも (越えるなら None で返す)
    #[flux_rs::spec(fn(usize) -> Option<Selector>)]
    fn of(index: usize) -> Option<Selector> {
        if index >= CAPACITY {
            return None;
        }
        let index = u16::try_from(index).ok()?;
        Some(Selector(index.checked_mul(8)?.checked_add(LDT_RING3)?))
    }

    /// セグメントレジスタに入れる値。
    ///
    /// # 契約
    /// - 後: LDT を指し、特権の要求は 3 @kani(selectors_name_their_place)
    ///
    /// 篩型で絞らない: 値は作るときに決めたまま
    #[flux_rs::spec(fn(Self) -> u16)]
    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }
}

/// セグメントレジスタの値 `value` が指す、表の中の位置。
///
/// # 契約
/// - 拒む: LDT を指さなければ `None`
/// - 後: 特権の要求によらない位置で、表の大きさより小さい @kani(selectors_name_their_place)
///
/// 篩型で絞らない: 値はプログラムが作ったまま (どの値でもありうる)
#[flux_rs::spec(fn(u16) -> Option<usize>)]
fn place_of(value: u16) -> Option<usize> {
    if value & LDT == 0 { None } else { Some(usize::from(value >> 3)) }
}

/// 表の一つの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    /// 空き。
    Free,
    /// 塊の頭。
    Head(Descriptor),
    /// 前の欄と同じ塊の続き。
    Rest(Descriptor),
}

/// 続きの空きが足りない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Full;

/// 塊の頭のセレクターではない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotHead;

/// セレクターの表。
#[derive(Clone, Debug)]
pub struct Selectors {
    slots: Vec<Slot>,
}

impl Default for Selectors {
    /// 空の表。
    ///
    /// # 契約
    /// - 後: 何も配っていない @test(blocks_take_the_first_run_that_fits)
    fn default() -> Selectors {
        Selectors { slots: vec![Slot::Free; CAPACITY] }
    }
}

impl Selectors {
    /// `block` に続きのセレクターを配り、頭のセレクターを返す。
    ///
    /// # 契約
    /// - 拒む: 続きの空きが足りなければ [`Full`]
    /// - 後: 収まる最初の空きを使い、64 KiB ごとに一つずつ配る @test(blocks_take_the_first_run_that_fits)
    /// - 変える: self.slots
    /// - 失敗: 何も変えない @test(a_full_table_refuses)
    ///
    /// 篩型で絞らない: 塊はどの大きさでも (入らなければ Err で返す)
    #[flux_rs::spec(fn(&mut Self, Block) -> Result<Selector, Full>)]
    pub fn place(&mut self, block: Block) -> Result<Selector, Full> {
        let count = usize::try_from(block.length.get().div_ceil(TILE)).map_err(|_| Full)?;
        let first = self.run(count).ok_or(Full)?;
        let selector = Selector::of(first).ok_or(Full)?;
        for (index, slot) in (0..).zip(self.slots.iter_mut().skip(first).take(count)) {
            if let Some(descriptor) = block.tile(index) {
                *slot = if index == 0 { Slot::Head(descriptor) } else { Slot::Rest(descriptor) };
            }
        }
        Ok(selector)
    }

    /// 空きが `count` 個続く最初の位置。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: [`FIRST`] からの位置 @test(blocks_take_the_first_run_that_fits)
    ///
    /// 篩型で絞らない: 数はどの値でも (無ければ None で返す)
    #[flux_rs::spec(fn(&Self, usize) -> Option<usize>)]
    fn run(&self, count: usize) -> Option<usize> {
        let mut free = 0_usize;
        for (index, slot) in self.slots.iter().enumerate().skip(FIRST) {
            free = if matches!(slot, Slot::Free) { free.saturating_add(1) } else { 0 };
            if free >= count {
                return index.checked_add(1)?.checked_sub(count);
            }
        }
        None
    }

    /// セグメントレジスタの値 `value` が指すもの。
    ///
    /// # 契約
    /// - 拒む: 配っていない値なら `None`
    /// - 後: 塊の、そのセレクターから終わりまで。特権の要求の 2 ビットは見ない @test(blocks_take_the_first_run_that_fits)
    ///
    /// 篩型で絞らない: 値はプログラムが作ったまま (どの値でもありうる)
    #[flux_rs::spec(fn(&Self, u16) -> Option<Descriptor>)]
    #[must_use]
    pub fn find(&self, value: u16) -> Option<Descriptor> {
        match self.slots.get(place_of(value)?)? {
            Slot::Head(descriptor) | Slot::Rest(descriptor) => Some(*descriptor),
            Slot::Free => None,
        }
    }

    /// `value` を頭とする塊の先を `block` に替える。頭のセレクターは変わらない。
    ///
    /// # 契約
    /// - 拒む: 塊の頭でなければ [`NotHead`]。増えた分のセレクターを頭の続きに置けなければ `Ok(Err(Full))`
    /// - 後: 塊のセレクターは `block` の 64 KiB ごとを指し、余ったセレクターは空く @test(replacing_keeps_the_first_selector)
    /// - 変える: self.slots
    /// - 失敗: 何も変えない @test(replacing_keeps_the_first_selector)
    ///
    /// 篩型で絞らない: 値はプログラムが作ったまま (塊の頭でなければ Err で返す)
    #[flux_rs::spec(fn(&mut Self, u16, Block) -> Result<Result<(), Full>, NotHead>)]
    pub fn replace(&mut self, value: u16, block: Block) -> Result<Result<(), Full>, NotHead> {
        let first = place_of(value).ok_or(NotHead)?;
        if !matches!(self.slots.get(first), Some(Slot::Head(_))) {
            return Err(NotHead);
        }
        let old = self.slots.iter().skip(first).skip(1).take_while(|slot| matches!(slot, Slot::Rest(_))).count().saturating_add(1);
        let free = self.slots.iter().skip(first).skip(old).take_while(|slot| matches!(slot, Slot::Free)).count();
        let Ok(count) = usize::try_from(block.length.get().div_ceil(TILE)) else { return Ok(Err(Full)) };
        if count > old.saturating_add(free) {
            return Ok(Err(Full));
        }
        for (index, slot) in (0..).zip(self.slots.iter_mut().skip(first).take(old.max(count))) {
            *slot = match block.tile(index) {
                Some(descriptor) if index == 0 => Slot::Head(descriptor),
                Some(descriptor) => Slot::Rest(descriptor),
                None => Slot::Free,
            };
        }
        Ok(Ok(()))
    }

    /// `value` を頭とする塊のセレクターを全て空きに戻す。
    ///
    /// # 契約
    /// - 拒む: 塊の頭でなければ [`NotHead`]
    /// - 後: 塊の全てのセレクターが何も指さず、隣の塊はそのまま @test(releasing_frees_one_block)
    /// - 変える: self.slots
    /// - 失敗: 何も変えない @test(releasing_frees_one_block)
    ///
    /// 篩型で絞らない: 値はプログラムが作ったまま (塊の頭でなければ Err で返す)
    #[flux_rs::spec(fn(&mut Self, u16) -> Result<(), NotHead>)]
    pub fn release(&mut self, value: u16) -> Result<(), NotHead> {
        let Some(first) = place_of(value) else { return Err(NotHead) };
        if !matches!(self.slots.get(first), Some(Slot::Head(_))) {
            return Err(NotHead);
        }
        for (index, slot) in self.slots.iter_mut().skip(first).enumerate() {
            if index != 0 && !matches!(slot, Slot::Rest(_)) {
                break;
            }
            *slot = Slot::Free;
        }
        Ok(())
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
