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

/// スレッドごとの記憶域の関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "TlsAlloc", tls_alloc),
    api!(Kernel32, "TlsFree", tls_free),
    api!(Kernel32, "TlsGetValue", tls_get_value),
    api!(Kernel32, "TlsSetValue", tls_set_value),
];

/// スレッド環境の TlsSlots の位置。
const TEB_TLS_SLOTS: u32 = 0xE10;
/// スレッド環境の TlsExpansionSlots (指し先) の位置。
const TEB_TLS_EXPANSION: u32 = 0xF94;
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

/// 番号 `index` の値の置き場。範囲の外なら `None`。
///
/// # 契約
/// - 拒む: 番号が TLS の範囲 (ALL) の外なら `None`
/// - 後: 直接の欄 (スレッド環境の中の番地) か、追加の欄の中の位置
///
/// 篩型で絞らない: 添字はどの値でも (届かなければ None)
#[flux_rs::spec(fn(Va, u32) -> Option<Cell>)]
const fn cell(teb: Va, index: u32) -> Option<Cell> {
    if index < DIRECT {
        Some(Cell::Direct(teb.wrapping_add(TEB_TLS_SLOTS.wrapping_add(index.wrapping_mul(4)))))
    } else if index < ALL {
        Some(Cell::Expansion(index.wrapping_sub(DIRECT).wrapping_mul(4)))
    } else {
        None
    }
}

impl Windows {
    /// スレッドの環境と、追加の欄 (まだ無ければ `None`)。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無ければ `End`
    /// - 後: スレッドの環境の番地と、追加の欄の番地 (まだ無ければ `None`)
    /// - 失敗: 何も変えない
    pub(in crate::win) fn slot_area(&self, thread: ThreadId) -> Result<(Va, Option<Va>), End> {
        let entry = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?;
        Ok((entry.teb, entry.expansion))
    }

    /// スレッド `thread` の番号 `index` の値を読む。追加の欄がまだ無ければ 0。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、番号が範囲の外、または読めなければ `End`
    /// - 後: スレッド `thread` の番号 `index` の値。追加の欄がまだ無ければ 0
    /// - 変える: env
    /// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
    ///
    /// 篩型で絞らない: 添字はどの値でも (読むだけ)
    #[flux_rs::spec(fn(&Self, &mut Env, ThreadId, u32) -> Result<u32, End>)]
    pub(in crate::win) fn read_slot(&self, env: &mut Env<'_>, thread: ThreadId, index: u32) -> Result<u32, End> {
        let (teb, expansion) = self.slot_area(thread)?;
        let at = match (cell(teb, index), expansion) {
            (Some(Cell::Direct(at)), _) => at,
            (Some(Cell::Expansion(offset)), Some(base)) => base.wrapping_add(offset),
            (Some(Cell::Expansion(_)), None) => return Ok(0),
            (None, _) => return Err(state("TLS の番号の範囲")),
        };
        abi::read_value::<u32>(self.core.process, env, at).or_fault()?.map_err(|_| state("TLS の値を読めない"))
    }

    /// スレッド `thread` の番号 `index` へ書く。追加の欄が要れば取る。取れなければ `Err(資源)`。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、番号が範囲の外、またはスレッド環境や欄へ書けなければ `End`。追加の欄を取れなければ `Ok(Err(資源))` で何も変えない
    /// - 後: スレッド `thread` の番号 `index` へ `value` を書く。追加の欄が要れば取ってスレッド環境から指す
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 追加の欄を取ってスレッド環境へ書いた後で止まる
    /// - 順序: 追加の欄を取り、スレッド環境から指し、覚えてから値を書く
    ///
    /// 篩型で絞らない: 添字と語はどの値でも (書くだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, u32) -> Result<Result<(), Resource>, End>)]
    pub(in crate::win) fn write_slot(&mut self, env: &mut Env<'_>, thread: ThreadId, index: u32, value: u32) -> Result<Result<(), Resource>, End> {
        let (teb, expansion) = self.slot_area(thread)?;
        let at = match (cell(teb, index), expansion) {
            (Some(Cell::Direct(at)), _) => at,
            (Some(Cell::Expansion(offset)), Some(base)) => base.wrapping_add(offset),
            (Some(Cell::Expansion(offset)), None) => {
                let base = match self.system_page(env)? {
                    Ok(base) => base,
                    Err(resource) => return Ok(Err(resource)),
                };
                abi::write_u32(self.core.process, env, teb.wrapping_add(TEB_TLS_EXPANSION), base.get()).or_fault()?
                    .map_err(|_| state("スレッド環境へ書けない"))?;
                self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.expansion = Some(base);
                base.wrapping_add(offset)
            }
            (None, _) => return Err(state("TLS の番号の範囲")),
        };
        abi::write_u32(self.core.process, env, at, value).or_fault()?.map_err(|_| state("TLS の値へ書けない"))?;
        Ok(Ok(()))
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
        // 追加の欄の無いスレッドの値は既に 0 (欄を取らない)。
        let (_, expansion) = needs::slot_area(ctx, thread)?;
        if index < DIRECT || expansion.is_some() {
            needs::write_slot(ctx, thread, index, 0)?.map_err(|_| state("既にある TLS の欄へ書けない"))?;
        }
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 欄を読めない、または最後のエラーを書けなければ `End`
/// - 後: 範囲の外なら INVALID_PARAMETER で 0。そうでなければ呼んだスレッドの値を返し、最後のエラーを 0 にする
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn tls_get_value(ctx: &mut Ctx<'_, '_, Kernel32>, (index,): (u32,)) -> Result<Reply, End> {
    if index >= ALL {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let value = needs::read_slot(ctx, ctx.thread(), index)?;
    // 成功でも最後のエラーを 0 にする (0 の値と失敗を見分けるため)。
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(value))
}

/// # 契約
/// - 拒む: 欄へ書けなければ `End`
/// - 後: 範囲の外なら INVALID_PARAMETER で FALSE。そうでなければ呼んだスレッドの値を書いて TRUE。追加の欄を取れなければ NOT_ENOUGH_MEMORY で FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 追加の欄を取った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn tls_set_value(ctx: &mut Ctx<'_, '_, Kernel32>, (index, value): (u32, u32)) -> Result<Reply, End> {
    if index >= ALL {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    match needs::write_slot(ctx, ctx.thread(), index, value)? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(_) => ctx.fail(WinError::NOT_ENOUGH_MEMORY, FALSE),
    }
}
