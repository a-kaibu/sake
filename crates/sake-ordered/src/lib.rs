//! 鍵の順に並ぶ対応表 [`BTreeMap`] と集合 [`BTreeSet`]。
//!
//! 標準の `std::collections` の同じ名前の型と同じ操作・同じ答え (差は試験 `tests/model.rs` が無作為な操作の列で比べる) で、
//! 違うのは中の形だけ。標準の B 木は、節の分割・併合・左右からの借りを鍵と値の型の組ごとに作り直すので、sake のように
//! 型の組が百を超えると、配る Wasm のコードの一割を超える (docs/measurements.md「対応表の大きさ」)。
//!
//! ここでは、並べた行の配列を一定の大きさの区切り (chunk) に分けて持つ。深さ 2 の B 木と同じ形で、節の中は
//! `Vec` の挿入と削除、区切りの間は溢れたら半分に割り空になったら捨てるだけなので、型ごとのコードが小さい。
//! 一回の挿入と削除は、二分探索と、高々一つの区切りの中の移動 (約 [`CHUNK_BYTES`] バイト) と、区切りの数の並びの移動で済み、
//! 何万もの行がある表でも遅くならない。

#![no_std]

#[cfg(flux)]
extern crate flux_core;

extern crate alloc;

mod iter;
mod map;
mod set;

pub use self::iter::{IntoIter, Iter, IterMut, Row, Rows};
pub use self::map::{BTreeMap, Entry};
pub use self::set::{BTreeSet, Keys, Pair};

/// 一つの区切りのバイト数の目安。
const CHUNK_BYTES: usize = 1024;
/// 区切りの行の数の下限 (一行が大きい表)。
const FEWEST_ROWS: usize = 8;

/// [`Entry`](map::Entry) で扱える値の大きさの上限 (バイト)。
const ENTRY_VALUE_BYTES: usize = 256;

/// 空の区切りに初めに確保する行の数。標準の B 木の葉と同じ。
const FIRST_ROWS: usize = 11;

/// 一つの区切りに置く行の数の上限: 約 [`CHUNK_BYTES`] バイト分で、[`FEWEST_ROWS`] 以上。
///
/// # 契約
/// - 後: `FEWEST_ROWS` 以上の値 @test(a_chunk_never_holds_more_than_its_capacity)
#[flux_rs::sig(fn<Row>() -> usize{v: v >= 8})]
const fn capacity<Row>() -> usize {
    match CHUNK_BYTES.checked_div(size_of::<Row>()) {
        Some(rows) if rows > FEWEST_ROWS => rows,
        _ => FEWEST_ROWS,
    }
}
