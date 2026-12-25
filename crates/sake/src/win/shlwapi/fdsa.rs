//! 大きさの決まった要素の動く配列 FDSA (序数 208 から 211 の `FDSA_Initialize`・`FDSA_Destroy`・`FDSA_InsertItem`・
//! `FDSA_DeleteItem`)。構造体は呼び手が持つ 16 バイト。
//!
//! Windows 実機 (guest/shlmisc.golden・shlmisc.ja-golden) で測った決まり:
//! - Initialize は、伸ばす数 (1 より小さければ 1) で初めの配列の数が割り切れなければ FALSE で何も書かない。割り切れれば初めの配列を 0
//!   で埋め、数 0 の構造体を書いて TRUE。構造体の伸ばす数と要素の大きさは 8 ビットに切る。
//! - InsertItem は、番号が数より大きければ終わりに、負なら入れずに -1。一杯なら伸ばす数だけ大きいヒープの配列 (増えた所は 0) に
//!   移してから入れ、入れた番号を返す。伸ばす数が 0 なら -1。
//! - DeleteItem は後ろを詰めて TRUE (終わりの要素の跡は残る)。番号が範囲の外なら FALSE。
//! - Destroy は、ヒープの配列なら返して FALSE、初めの配列のままなら TRUE。構造体は変えない。
//! - どれも最後のエラーを変えない。印だけがあってヒープの配列の番地が 0xFFFFFFFF の Destroy は、解放に失敗して TRUE と
//!   ERROR_INVALID_HANDLE。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::ShlwapiCase;
use crate::win::ctx::Ctx;
use crate::win::env::abi::{self, Guest};
use crate::win::error::WinError;

use super::{Shlwapi, needs};

/// 動く配列の関数。
pub static APIS: [Api; 4] = [
    api!(Shlwapi, "FDSA_DeleteItem", fdsa_delete_item),
    api!(Shlwapi, "FDSA_Destroy", fdsa_destroy),
    api!(Shlwapi, "FDSA_Initialize", fdsa_initialize),
    api!(Shlwapi, "FDSA_InsertItem", fdsa_insert_item),
];

/// 無い番号 (-1)。
const NOWHERE: u32 = u32::MAX;
/// 配列がヒープにある印。
const ON_HEAP: u8 = 1;
/// 0xFF で埋めた構造体の配列の番地。
const FILLED: u32 = u32::MAX;

/// 構造体 FDSA。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Array {
    /// 要素の数。
    count: i32,
    /// 配列の番地。
    items: u32,
    /// 持てる要素の数。
    capacity: i32,
    /// 一杯のときに伸ばす数。
    grow: u8,
    /// 要素の大きさ。
    size: u8,
    /// 印 ([`ON_HEAP`])。
    flags: u8,
    /// 使わない一バイト。
    rest: u8,
}

/// InsertItem の働き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Insert {
    /// 入れない (-1)。
    Refused,
    /// 番号 `index` に入れる。`capacity` が今と違えば、先にその数のヒープの配列へ移す。
    At {
        /// 入れる番号。
        index: i32,
        /// 入れた後の持てる数。
        capacity: i32,
    },
}

impl Array {
    /// ゲストの 16 バイトから読む。
    ///
    /// # 契約
    /// - 後: [`Array::bytes`] の逆 @kani(fdsa_round_trip)
    ///
    /// 篩型で絞らない: バイトはどの値でも (分けるだけ)
    #[flux_rs::spec(fn([u8; 16]) -> Self)]
    const fn from_bytes(bytes: [u8; 16]) -> Self {
        let [c0, c1, c2, c3, i0, i1, i2, i3, a0, a1, a2, a3, grow, size, flags, rest] = bytes;
        Array {
            count: i32::from_le_bytes([c0, c1, c2, c3]),
            items: u32::from_le_bytes([i0, i1, i2, i3]),
            capacity: i32::from_le_bytes([a0, a1, a2, a3]),
            grow,
            size,
            flags,
            rest,
        }
    }

    /// ゲストの 16 バイト。
    ///
    /// # 契約
    /// - 後: 数・番地・持てる数の小さい端の順の語と、四つのバイト @kani(fdsa_round_trip)
    ///
    /// 篩型で絞らない: 欄はどの値でも (並べるだけ)
    #[flux_rs::spec(fn(Self) -> [u8; 16])]
    const fn bytes(self) -> [u8; 16] {
        let [c0, c1, c2, c3] = self.count.to_le_bytes();
        let [i0, i1, i2, i3] = self.items.to_le_bytes();
        let [a0, a1, a2, a3] = self.capacity.to_le_bytes();
        [c0, c1, c2, c3, i0, i1, i2, i3, a0, a1, a2, a3, self.grow, self.size, self.flags, self.rest]
    }

    /// `index` 番目の要素の、配列の初めからの位置 (バイトの数)。
    ///
    /// # 契約
    /// - 拒む: 負の番号と、32 ビットに収まらない位置は `None`
    /// - 後: 番号と大きさの積 @kani(fdsa_inserts)
    ///
    /// 篩型で絞らない: 番号はどの値でも (あふれれば拒む)
    #[flux_rs::spec(fn(Self, i32) -> Option<u32>)]
    fn offset(self, index: i32) -> Option<u32> {
        u32::try_from(index).ok()?.checked_mul(u32::from(self.size))
    }

    /// 番号 `index` への InsertItem の働き。
    ///
    /// # 契約
    /// - 拒む: 数が負でなくて、持てる数より多いか持てる数があふれる構造体は `None` (測っていない)
    /// - 後: 負の番号と、伸ばす数が 0 の一杯の配列は `Refused`。他は数を越えない番号で、持てる数は一杯なら伸ばす数だけ多い @kani(fdsa_inserts) @test(sake::guests shlmisc::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (範囲を確かめるだけ)
    #[flux_rs::spec(fn(Self, i32) -> Option<Insert>)]
    fn insert(self, index: i32) -> Option<Insert> {
        let index = index.min(self.count);
        if index < 0 {
            return Some(Insert::Refused);
        }
        if self.count > self.capacity {
            return None;
        }
        if self.count < self.capacity {
            return Some(Insert::At { index, capacity: self.capacity });
        }
        if self.grow == 0 {
            return Some(Insert::Refused);
        }
        let capacity = self.capacity.checked_add(i32::from(self.grow))?;
        Some(Insert::At { index, capacity })
    }

    /// 番号 `index` の要素を消せるか。
    ///
    /// # 契約
    /// - 後: 0 以上で数より小さい番号なら真 @kani(fdsa_deletes)
    ///
    /// 篩型で絞らない: 番号はどの値でも (範囲を確かめるだけ)
    #[flux_rs::spec(fn(Self, i32) -> bool)]
    const fn holds(self, index: i32) -> bool {
        index >= 0 && index < self.count
    }
}

/// Initialize の書く構造体と、初めの配列の 0 で埋めるバイトの数。
///
/// # 契約
/// - 拒む: 伸ばす数で割り切れない `count` は `None` (FALSE)
/// - 後: 数 0 で `items` の構造体と、大きさと数の積 (負と、32 ビットに収まらない積は `Err`) @kani(fdsa_starts) @test(sake::guests shlmisc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (範囲を確かめるだけ)
#[flux_rs::spec(fn(i32, i32, u32, i32) -> Option<(Array, Option<u32>)>)]
fn started(size: i32, grow: i32, items: u32, count: i32) -> Option<(Array, Option<u32>)> {
    let grow = grow.max(1);
    if count.checked_rem(grow) != Some(0) {
        return None;
    }
    let [grow, ..] = grow.to_le_bytes();
    let [low, ..] = size.to_le_bytes();
    let array = Array { count: 0, items, capacity: count, grow, size: low, flags: 0, rest: 0 };
    let zeroed = if items == 0 { Some(0) } else { size.checked_mul(count).and_then(|bytes| u32::try_from(bytes).ok()) };
    Some((array, zeroed))
}

/// 配列の番地 `at` を読む。
///
/// # 契約
/// - 拒む: kome の失敗は `End`、読めない構造体はアクセス違反の答え
/// - 後: 構造体 @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
fn read(ctx: &mut Ctx<'_, '_, Shlwapi>, at: Va) -> Result<Result<Array, Reply>, End> {
    Ok(ctx.read_or_raise::<[u8; 16]>(at)?.map(Array::from_bytes))
}

/// `from` から `len` バイトを `to` へ写す (重なってもよい)。
///
/// # 契約
/// - 拒む: 触れられない配列は `Unsupported` (測っていない)、kome の失敗は `End`
/// - 後: `to` に写す前の `from` のバイト @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, u32, u32, u32) -> Result<(), End>)]
fn moved(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, from: u32, to: u32, len: u32) -> Result<(), End> {
    let bytes = abi::read_vec(ctx.process(), ctx.env(), Va::new(from), crate::guest::host_len(len)).or_unsupported(api, ShlwapiCase::FdsaShape)?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(to), &bytes).or_unsupported(api, ShlwapiCase::FdsaShape)
}

/// FDSA_Initialize (呼び手の構造体と初めの配列から始める)。
///
/// # 契約
/// - 拒む: 初めの配列の大きさが負か 32 ビットに収まらないか、書けなければ `Unsupported` (Windows 自身が落ちる)。kome の失敗は `End`。書けない構造体はアクセス違反の答え
/// - 後: [`started`] の構造体を書き、初めの配列を 0 で埋めて TRUE。拒む数は何も書かずに FALSE @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (i32, i32, Va, u32, i32)) -> Result<Reply, End>)]
fn fdsa_initialize(ctx: &mut Ctx<'_, '_, Shlwapi>, (size, grow, at, items, count): (i32, i32, Va, u32, i32)) -> Result<Reply, End> {
    const API: &str = "FDSA_Initialize";
    let Some((array, zeroed)) = started(size, grow, items, count) else { return Ok(Reply::Return(FALSE)) };
    let zeroed = zeroed.ok_or(unsupported(API, ShlwapiCase::FdsaShape))?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(items), &vec![0; crate::guest::host_len(zeroed)]).or_unsupported(API, ShlwapiCase::FdsaShape)?;
    Ok(match ctx.write_or_raise(at, &array.bytes())? {
        Ok(()) => Reply::Return(TRUE),
        Err(raise) => raise,
    })
}

/// FDSA_Destroy (ヒープの配列を返す)。
///
/// # 契約
/// - 拒む: 印のある、ヒープのブロックでない配列 (0xFFFFFFFF の他は測っていない) は `Unsupported`。kome の失敗は `End`、読めない構造体はアクセス違反の答え
/// - 後: 印があれば配列を返して FALSE、無ければ TRUE。0xFFFFFFFF の配列は TRUE で、最後のエラーは ERROR_INVALID_HANDLE @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn fdsa_destroy(ctx: &mut Ctx<'_, '_, Shlwapi>, (at,): (Va,)) -> Result<Reply, End> {
    let array = match read(ctx, at)? {
        Ok(array) => array,
        Err(raise) => return Ok(raise),
    };
    if array.flags & ON_HEAP == 0 {
        return Ok(Reply::Return(TRUE));
    }
    if array.items == FILLED {
        return ctx.fail(WinError::INVALID_HANDLE, TRUE);
    }
    if !needs::heap_free(ctx, array.items) {
        return Err(unsupported("FDSA_Destroy", ShlwapiCase::FdsaForeignItems));
    }
    Ok(Reply::Return(FALSE))
}

/// FDSA_InsertItem (番号の所に要素を写して入れる)。
///
/// # 契約
/// - 拒む: [`Array::insert`] の拒む構造体、触れられない配列と要素、確保できない大きさは `Unsupported`。kome の失敗は `End`、読めない構造体はアクセス違反の答え
/// - 後: [`Array::insert`] の番号に要素を入れ、後ろを一つずらし、数を一つ増やして番号を返す。伸ばしたら配列はヒープにあり、増えた所は 0。入れないなら -1 @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 配列を移した後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, i32, u32)) -> Result<Reply, End>)]
fn fdsa_insert_item(ctx: &mut Ctx<'_, '_, Shlwapi>, (at, index, item): (Va, i32, u32)) -> Result<Reply, End> {
    const API: &str = "FDSA_InsertItem";
    let shape = unsupported(API, ShlwapiCase::FdsaShape);
    let mut array = match read(ctx, at)? {
        Ok(array) => array,
        Err(raise) => return Ok(raise),
    };
    let (index, capacity) = match array.insert(index).ok_or(shape.clone())? {
        Insert::Refused => return Ok(Reply::Return(NOWHERE)),
        Insert::At { index, capacity } => (index, capacity),
    };
    let used = array.offset(array.count).ok_or(shape.clone())?;
    let place = array.offset(index).ok_or(shape.clone())?;
    if capacity != array.capacity {
        let whole = array.offset(capacity).ok_or(shape.clone())?;
        let items = needs::heap_alloc(ctx, whole, true)?.ok_or(unsupported(API, ShlwapiCase::OutOfHeap))?;
        moved(ctx, API, array.items, items, used)?;
        if array.flags & ON_HEAP != 0 && !needs::heap_free(ctx, array.items) {
            return Err(unsupported(API, ShlwapiCase::FdsaForeignItems));
        }
        array.items = items;
        array.capacity = capacity;
        array.flags |= ON_HEAP;
    }
    let from = array.items.wrapping_add(place);
    let size = u32::from(array.size);
    moved(ctx, API, from, from.wrapping_add(size), used.saturating_sub(place))?;
    moved(ctx, API, item, from, size)?;
    array.count = array.count.checked_add(1).ok_or(shape)?;
    Ok(match ctx.write_or_raise(at, &array.bytes())? {
        Ok(()) => Reply::Return(index.cast_unsigned()),
        Err(raise) => raise,
    })
}

/// FDSA_DeleteItem (番号の要素を消し、後ろを詰める)。
///
/// # 契約
/// - 拒む: 触れられない配列は `Unsupported`。kome の失敗は `End`、読めない構造体はアクセス違反の答え
/// - 後: [`Array::holds`] の番号なら後ろを一つ前へ写し、数を一つ減らして TRUE (終わりの要素の跡は残る)。他は FALSE @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 詰めた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, i32)) -> Result<Reply, End>)]
fn fdsa_delete_item(ctx: &mut Ctx<'_, '_, Shlwapi>, (at, index): (Va, i32)) -> Result<Reply, End> {
    const API: &str = "FDSA_DeleteItem";
    let shape = unsupported(API, ShlwapiCase::FdsaShape);
    let mut array = match read(ctx, at)? {
        Ok(array) => array,
        Err(raise) => return Ok(raise),
    };
    if !array.holds(index) {
        return Ok(Reply::Return(FALSE));
    }
    let last = array.offset(array.count.saturating_sub(1)).ok_or(shape.clone())?;
    let place = array.offset(index).ok_or(shape)?;
    let to = array.items.wrapping_add(place);
    moved(ctx, API, to.wrapping_add(u32::from(array.size)), to, last.saturating_sub(place))?;
    array.count = array.count.saturating_sub(1);
    Ok(match ctx.write_or_raise(at, &array.bytes())? {
        Ok(()) => Reply::Return(TRUE),
        Err(raise) => raise,
    })
}
