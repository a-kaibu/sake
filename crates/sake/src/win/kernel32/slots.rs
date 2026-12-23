//! スレッドごとの記憶域の番号 (kernel32 の `TlsAlloc`・`TlsFree`・`TlsGetValue`・`TlsSetValue`)。
//!
//! Windows と同じく、番号 0 から 63 の値はスレッド環境の TlsSlots (TEB+0xE10) に、64 から 1087 の値は
//! スレッドごとに初めて書くときに取る 1024 個の欄 (TEB+0xF94 の TlsExpansionSlots が指す) に置く。
//! 番号は空いた最も小さいものを渡し、`TlsFree` は全てのスレッドのその番号の値を 0 にする
//! (guest/slots.golden)。

use crate::win::abi::{self, Guest};
use std::collections::BTreeSet;

use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows, state};
use crate::end::End;
use crate::guest::Va;
use kome::{Resource, ThreadId};
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;
use crate::win::word::Word;

/// スレッドごとの記憶域の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "TlsAlloc", tls_alloc),
    api!(Kernel32, "TlsFree", tls_free),
];

/// スレッド環境の TlsSlots の位置。
const TEB_TLS_SLOTS: u32 = 0xE10;
/// スレッド環境の TlsExpansionSlots (指し先) の位置。
const TEB_TLS_EXPANSION: u32 = 0xF94;
/// x64 のスレッド環境 (TEB64) の同じ欄。
const TEB64_TLS_SLOTS: u32 = 0x1480;
const TEB64_TLS_EXPANSION: u32 = 0x1780;
/// スレッド環境に直接置く番号の数。
const DIRECT: u32 = 64;
/// 番号の全体の数 (直接の 64 と追加の 1024)。
const ALL: u32 = 1088;
/// `TlsAlloc` の失敗 (TLS_OUT_OF_INDEXES)。
const OUT_OF_INDEXES: u32 = 0xFFFF_FFFF;

/// 使っている番号。
#[derive(Debug, Default)]
pub(in crate::win) struct Slots {
    used: BTreeSet<u32>,
}

/// 一つの番号の値の置き場。
enum Cell {
    /// スレッド環境の中。
    Direct(Va),
    /// 追加の欄の中 (欄の先頭からの位置)。
    Expansion(u32),
}

/// スレッドの TLS の置き場。
#[derive(Clone, Copy, Debug)]
pub(in crate::win) struct SlotArea {
    /// アプリの見るスレッド環境。
    pub(in crate::win) teb: Va,
    /// 追加の欄 (まだ無ければ `None`)。
    pub(in crate::win) expansion: Option<Va>,
    /// 一つの欄の幅。
    pub(in crate::win) word: Word,
}

/// 番号 `index` の値の置き場。
///
/// # 契約
/// - 拒む: 番号が TLS の範囲 (ALL) の外なら `None`
/// - 後: 直接の欄 (スレッド環境の中の番地) か、追加の欄の中の位置
///
/// 篩型で絞らない: 添字はどの値でも (届かなければ None)
#[flux_rs::spec(fn(Word, Va, u32) -> Option<Cell>)]
const fn cell(word: Word, teb: Va, index: u32) -> Option<Cell> {
    let slots = match word {
        Word::Narrow => TEB_TLS_SLOTS,
        Word::Wide => TEB64_TLS_SLOTS,
    };
    if index < DIRECT {
        Some(Cell::Direct(teb.wrapping_add(slots.wrapping_add(index.wrapping_mul(word.len())))))
    } else if index < ALL {
        Some(Cell::Expansion(index.wrapping_sub(DIRECT).wrapping_mul(word.len())))
    } else {
        None
    }
}

impl Windows {
    /// スレッドの TLS の置き場。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無ければ `End`
    /// - 後: x64 の形のスレッドなら TEB64 と 8 バイトの欄、他は 32 ビットのスレッド環境と 4 バイトの欄 @test(sake::guests slots::the_default_host_matches_windows) @test(sake::guests x64locks::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    pub(in crate::win) fn slot_area(&self, thread: ThreadId) -> Result<SlotArea, End> {
        if let Some((teb, expansion)) = self.win64.slot_area(thread) {
            return Ok(SlotArea { teb, expansion, word: Word::Wide });
        }
        let entry = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?;
        Ok(SlotArea { teb: entry.teb, expansion: entry.expansion, word: Word::Narrow })
    }

    /// スレッド `thread` の追加の欄 (全て 0) を取り、スレッド環境から指す。取れなければ `Err(資源)`。
    ///
    /// # 契約
    /// - 前: まだ追加の欄が無い @caller
    /// - 拒む: スレッドの状態が無いか、スレッド環境へ書けなければ `End`。追加の欄を取れなければ `Ok(Err(資源))` で何も変えない
    /// - 後: スレッド環境の TlsExpansionSlots が新しい欄を指す @test(sake::guests slots::the_default_host_matches_windows) @test(sake::guests x64locks::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 追加の欄を取った後で止まる
    /// - 順序: 追加の欄を取り、スレッド環境から指してから覚える
    pub(in crate::win) fn expand_slots(&mut self, env: &mut Env<'_>, thread: ThreadId) -> Result<Result<(), Resource>, End> {
        let area = self.slot_area(thread)?;
        let (base, at) = match area.word {
            // x64 のスレッドの追加の欄は、スレッド環境と一緒に取ってある。
            Word::Wide => (area.teb.wrapping_add(crate::win::win64::EXPANSION_AT), TEB64_TLS_EXPANSION),
            Word::Narrow => match self.system_page(env)? {
                Ok(base) => (base, TEB_TLS_EXPANSION),
                Err(resource) => return Ok(Err(resource)),
            },
        };
        abi::write_u32(self.core.process, env, area.teb.wrapping_add(at), base.get()).or_fault()?.map_err(|_| state("スレッド環境へ書けない"))?;
        match area.word {
            Word::Wide => self.win64.expanded(thread, base),
            Word::Narrow => self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.expansion = Some(base),
        }
        Ok(Ok(()))
    }

    /// スレッド `thread` の番号 `index` の値を 0 にする。追加の欄の無いスレッドの追加の番号は既に 0 なので、欄を取らない。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、番号が範囲の外、または欄へ書けなければ `End`
    /// - 後: そのスレッドの番号の値は 0 @test(sake::guests slots::the_default_host_matches_windows) @test(sake::guests x64locks::the_default_host_matches_windows)
    /// - 変える: env
    /// - 失敗: 変えうる env — 書く途中で止まる
    ///
    /// 篩型で絞らない: 番号はどの値でも (範囲の外は断る)
    #[flux_rs::spec(fn(&Self, &mut Env, ThreadId, u32) -> Result<(), End>)]
    pub(in crate::win) fn clear_slot(&self, env: &mut Env<'_>, thread: ThreadId, index: u32) -> Result<(), End> {
        let area = self.slot_area(thread)?;
        let at = match (cell(area.word, area.teb, index), area.expansion) {
            (Some(Cell::Direct(at)), _) => at,
            (Some(Cell::Expansion(offset)), Some(base)) => base.wrapping_add(offset),
            (Some(Cell::Expansion(_)), None) => return Ok(()),
            (None, _) => return Err(state("TLS の番号の範囲")),
        };
        abi::batch(self.core.process, env, |memory| area.word.write(memory, at, 0))?.map_err(|_| state("TLS の値へ書けない"))
    }
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 使っていない一番小さい番号を使うことにして返す。無ければ NOT_ENOUGH_MEMORY で OUT_OF_INDEXES
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
fn tls_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    let Some(index) = (0..ALL).find(|index| !ctx.dll().slots.used.contains(index)) else {
        return ctx.fail(WinError::NOT_ENOUGH_MEMORY, OUT_OF_INDEXES);
    };
    ctx.dll_mut().slots.used.insert(index);
    // 前に同じ番号を使ったスレッドの値は TlsFree が消した。
    Ok(Reply::Return(index))
}

/// # 契約
/// - 拒む: 欄を読み書きできなければ `End`
/// - 後: 使っていない番号なら INVALID_PARAMETER で FALSE。使っていれば放し、全てのスレッドのその番号の値を 0 にして TRUE (追加の欄の無いスレッドには欄を取らない)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番号を放して一部のスレッドの値を 0 にした後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn tls_free(ctx: &mut Ctx<'_, '_, Kernel32>, (index,): (u32,)) -> Result<Reply, End> {
    if !ctx.dll_mut().slots.used.remove(&index) {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let threads: Vec<ThreadId> = ctx.core().threads.keys().copied().collect();
    for thread in threads {
        needs::clear_slot(ctx, thread, index)?;
    }
    Ok(Reply::Return(TRUE))
}

/// `TlsExpand()`: ゲストの TlsSetValue (sake の kernelbase.dll) が、このスレッドで初めて追加の番号 (64 から 1087) へ
/// 書く前に呼ぶ。欄を取ってスレッド環境の TlsExpansionSlots から指す (値はゲストが書く)。
///
/// # 契約
/// - 拒む: スレッド環境へ書けなければ `End`
/// - 後: 呼んだスレッドの追加の欄を取って TRUE。取れなければ NOT_ENOUGH_MEMORY で FALSE @test(sake::guests slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 追加の欄を取った後で止まる
#[flux_rs::sig(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
pub(in crate::win) fn tls_expand(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    match needs::expand_slots(ctx, ctx.thread())? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(_) => ctx.fail(WinError::NOT_ENOUGH_MEMORY, FALSE),
    }
}

#[cfg(kani)]
mod proofs;
