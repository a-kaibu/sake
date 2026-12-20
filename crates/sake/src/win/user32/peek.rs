//! PeekMessageA の「列が空」の印。
//!
//! sake の kernelbase.dll の PeekMessageA (guest/crt/kernelbase.c) は、スレッド環境の [`TEB_PEEK_EMPTY`] の語が 0 で
//! なければ、境界を出ずに 0 を返す。互換層は、取り出せるメッセージが一つも無いと確かめた PeekMessageA の終わりに
//! だけ印を立て ([`arm`])、互換層へ入る全ての口 ([`crate::win::Windows::quiet_ended`]) と、そのスレッドのタイマーの
//! 最も早い期限が来たとき ([`crate::win::Windows::clock_reached`]) に消す。取り出せるメッセージ (送られた段・投函・
//! 入力・描き直し・タイマー) は、互換層へ入る口を通るか、タイマーの期限が来るまで増えないので、印のある間の
//! 答え 0 は互換層の答えと同じ。

use std::collections::BTreeMap;

use kome::{Instant, ThreadId};

use super::User;
use super::{Filter, Target};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::env::abi::{self, Guest};
use crate::win::{Env, Windows, state};

/// スレッド環境の user32 の予約の欄 (User32Reserved) の最初の語。0 でなければ、互換層がそのスレッドの列を空と
/// 確かめた後で、まだ互換層へ入っていない (guest/crt/kernelbase.c の TEB_PEEK_EMPTY と同じ位置、lint teb-offsets)。
pub(crate) const TEB_PEEK_EMPTY: u32 = 0xAC;

/// 印を立てたスレッドと、そのときのスレッドのタイマーの最も早い期限 (無ければ `None`)。
#[derive(Debug, Default)]
pub struct Quiet(BTreeMap<ThreadId, Option<Instant>>);

/// `filter` がどのメッセージも選ぶ (hwnd が NULL で番号の範囲が無い) か。
///
/// # 契約
/// - 後: 宛先が全てで番号の範囲が無ければ真 @test(only_an_unfiltered_peek_arms)
#[flux_rs::sig(fn(Filter) -> bool)]
pub(super) const fn everything(filter: Filter) -> bool {
    matches!(filter.target, Target::Any) && filter.range.is_none()
}

/// 取り出せるメッセージが一つも無いと確かめた PeekMessageA の終わりに、スレッド `thread` の印を立てる。
///
/// # 契約
/// - 前: 送られた段・投函・入力・描き直し・期限の来たタイマーのどれも、どの選び方でも取り出せない @caller
/// - 拒む: スレッドの状態が無い、またはスレッド環境へ書けなければ `End`
/// - 後: スレッド環境の印を 1 にし、スレッドのタイマーの最も早い期限と共に覚える @test(sake::peekquiet a_peek_loop_sees_every_way_a_message_arrives)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
pub(super) fn arm(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Result<(), End> {
    let due = ctx.dll().next_due(thread, Filter { target: Target::Any, range: None });
    let teb = ctx.core().threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.teb;
    let process = ctx.core().process;
    abi::write_u32(process, ctx.env(), teb.wrapping_add(TEB_PEEK_EMPTY), 1).or_fault()?.map_err(|_| state("スレッド環境へ書けない"))?;
    ctx.dll_mut().quiet.0.insert(thread, due);
    Ok(())
}

impl Windows {
    /// 互換層へ入る口の初めに、立っている全ての印を消す (互換層の処理がメッセージを増やしうる)。
    ///
    /// # 契約
    /// - 拒む: 印を消すスレッド環境へ書けなければ `End`
    /// - 後: 印を立てた全てのスレッドの印を 0 にし、覚えたスレッドを空にする (立っていなければ何もしない) @test(sake::peekquiet a_peek_loop_sees_every_way_a_message_arrives)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 書く途中で止まる
    pub(crate) fn quiet_ended(&mut self, env: &mut Env<'_>) -> Result<(), End> {
        if self.user32.quiet.0.is_empty() {
            return Ok(());
        }
        let threads = std::mem::take(&mut self.user32.quiet.0);
        for thread in threads.into_keys() {
            self.clear_quiet(env, thread)?;
        }
        Ok(())
    }

    /// kome の今の時刻までにタイマーの期限が来たスレッドの印を消す (WM_TIMER を取り出せるようになった)。
    ///
    /// # 契約
    /// - 拒む: 印を消すスレッド環境へ書けなければ `End`
    /// - 後: 覚えた期限が kome の今の時刻以前のスレッドの印を 0 にして忘れる。他は変えない @test(sake::peekquiet a_peek_loop_sees_every_way_a_message_arrives)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 書く途中で止まる
    pub(crate) fn clock_reached(&mut self, env: &mut Env<'_>) -> Result<(), End> {
        let now = env.kernel.now();
        let mut due = Vec::new();
        for (&thread, &when) in &self.user32.quiet.0 {
            if when.is_some_and(|when| when <= now) {
                due.push(thread);
            }
        }
        for thread in due {
            self.user32.quiet.0.remove(&thread);
            self.clear_quiet(env, thread)?;
        }
        Ok(())
    }

    /// スレッド `thread` のスレッド環境の印を 0 にする (スレッドが無くなっていれば何もしない)。
    ///
    /// # 契約
    /// - 拒む: スレッド環境へ書けなければ `End`
    /// - 後: スレッドがあればその印を 0 にする
    /// - 変える: env
    /// - 失敗: 変えうる env — 書く途中で止まる
    fn clear_quiet(&self, env: &mut Env<'_>, thread: ThreadId) -> Result<(), End> {
        let Some(entry) = self.core.threads.get(&thread) else { return Ok(()) };
        abi::write_u32(self.core.process, env, entry.teb.wrapping_add(TEB_PEEK_EMPTY), 0).or_fault()?.map_err(|_| state("スレッド環境へ書けない"))
    }
}

#[cfg(test)]
mod tests {
    use super::{Filter, Target, everything};
    use crate::win::user32::Hwnd;

    /// 宛先が全てで番号の範囲が無い選び方だけが印を立てる (他の選び方の空は、他のメッセージが無いことを示さない)。
    #[test]
    fn only_an_unfiltered_peek_arms() {
        assert!(everything(Filter { target: Target::Any, range: None }));
        assert!(!everything(Filter { target: Target::Any, range: Some((1, 2)) }));
        assert!(!everything(Filter { target: Target::Thread, range: None }));
        assert!(!everything(Filter { target: Target::Window(Hwnd(0x1_0010)), range: None }));
    }
}
