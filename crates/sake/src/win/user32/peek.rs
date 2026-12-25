//! PeekMessageA の「列が空」の印。
//!
//! sake の kernelbase.dll の PeekMessageA (guest/crt/kernelbase.c) は、スレッド環境の [`TEB_PEEK_EMPTY`] の語が 0 で
//! なければ、呼び出しの hwnd が [`TEB_PEEK_WINDOW`] の語と同じとき境界を出ずに 0 を返す。互換層は、番号の範囲の
//! 無い PeekMessageA が空だったときに、その hwnd と共に印を立て ([`arm`])、互換層へ入る全ての口 ([`crate::win::Windows::quiet_ended`]) と、そのスレッドのタイマーの
//! 最も早い期限が来たとき ([`crate::win::Windows::clock_reached`]) に消す。取り出せるメッセージ (送られた段・投函・
//! 入力・描き直し・タイマー) は、互換層へ入る口を通るか、タイマーの期限が来るまで増えず、ウィンドウも互換層へ
//! 入らずには壊れないので、印のある間の同じ hwnd (どの番号の範囲でも) の答え 0 は互換層の答えと同じ。

use sake_save::Save;
use std::collections::BTreeMap;

use kome::{Instant, ThreadId};

use super::{Filter, Hwnd, Target, User};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::env::abi::{self, Guest};
use crate::win::{Env, Windows, state};

/// スレッド環境の user32 の予約の欄 (User32Reserved) の最初の語。0 でなければ、互換層がそのスレッドの列を空と
/// 確かめた後で、まだ互換層へ入っていない (guest/crt/kernelbase.c の TEB_PEEK_EMPTY と同じ位置)。
pub(crate) const TEB_PEEK_EMPTY: u32 = 0xAC;

/// スレッド環境の User32Reserved の二つ目の語: 空と確かめた PeekMessageA の hwnd (guest/crt/kernelbase.c の
/// TEB_PEEK_WINDOW と同じ位置)。
pub(crate) const TEB_PEEK_WINDOW: u32 = 0xB0;

/// 印を立てたスレッドと、そのときのスレッドのタイマーの最も早い期限 (無ければ `None`)。
#[derive(Debug, Default, Save)]
#[save(transparent)]
pub struct Quiet(BTreeMap<ThreadId, Option<Instant>>);

impl Quiet {
    /// 終わったスレッド `thread` の印を忘れる (スレッド環境も列も一緒に無くなる)。
    ///
    /// # 契約
    /// - 後: `thread` の印を覚えていない @test(sake::peekquiet a_peek_loop_sees_every_way_a_message_arrives)
    /// - 変える: self
    ///
    /// 篩型で絞らない: スレッドはどれでも (無ければ何もしない)
    #[flux_rs::spec(fn(&mut Quiet, ThreadId))]
    pub(super) fn forget(&mut self, thread: ThreadId) {
        self.0.remove(&thread);
    }
}

/// `filter` の空が、同じ hwnd のどの番号の範囲の空も示す (番号の範囲が無い) なら、その hwnd の値。
///
/// # 契約
/// - 拒む: 番号の範囲があれば `None`
/// - 後: 全ては 0、スレッドへのものだけは 0xFFFFFFFF、ウィンドウはそのハンドル @test(only_a_peek_without_a_range_arms)
///
/// 篩型で絞らない: hwnd はウィンドウのハンドルのどの値でも (ゲストが渡した値をそのまま比べる)
pub(super) const fn armed_window(filter: Filter) -> Option<u32> {
    if filter.range.is_some() {
        return None;
    }
    Some(match filter.target {
        Target::Any => 0,
        Target::Thread => super::msg::THREAD_ONLY,
        Target::Window(Hwnd(hwnd)) => hwnd,
    })
}

/// 選び方 `filter` (番号の範囲なし、宛先の hwnd は `window`) の PeekMessageA が空だった終わりに、スレッド `thread`
/// の印を立てる。
///
/// # 契約
/// - 前: 送られた段・投函・入力・描き直し・期限の来たタイマーのどれも、`filter` で取り出せない @caller
/// - 拒む: スレッドの状態が無い、またはスレッド環境へ書けなければ `End`
/// - 後: スレッド環境に hwnd と印 1 を書き、`filter` に合うスレッドのタイマーの最も早い期限と共に覚える @test(sake::peekquiet a_peek_loop_sees_every_way_a_message_arrives) @test(sake::peekquiet translated_peek_loops_see_the_timer)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: hwnd はゲストの API の引数のどの値でも (そのまま書くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Filter, u32) -> Result<(), End>)]
pub(super) fn arm(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, filter: Filter, window: u32) -> Result<(), End> {
    let due = ctx.dll().next_due(thread, filter);
    let teb = ctx.core().threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.teb;
    let process = ctx.core().process;
    abi::write_u32(process, ctx.env(), teb.wrapping_add(TEB_PEEK_WINDOW), window).or_fault()?.map_err(|_| state("スレッド環境へ書けない"))?;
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
        if self.shared.user32.quiet.0.is_empty() {
            return Ok(());
        }
        let threads = std::mem::take(&mut self.shared.user32.quiet.0);
        for thread in threads.into_keys() {
            self.skimmed(env, thread)?;
            self.clear_quiet(env, thread)?;
        }
        Ok(())
    }

    /// kome の今の時刻までにタイマーの期限が来たスレッドの印を消す (WM_TIMER を取り出せるようになった)。
    ///
    /// # 契約
    /// - 拒む: 印を消すスレッド環境へ書けなければ `End`
    /// - 後: 覚えた期限が kome の今の時刻以前のスレッドの印を 0 にして忘れる。他は変えない @test(sake::peekquiet a_peek_loop_sees_every_way_a_message_arrives) @test(sake::peekquiet translated_peek_loops_see_the_timer)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 書く途中で止まる
    pub(crate) fn clock_reached(&mut self, env: &mut Env<'_>) -> Result<(), End> {
        let now = env.kernel.now();
        let mut due = Vec::new();
        for (&thread, &when) in &self.shared.user32.quiet.0 {
            if when.is_some_and(|when| when <= now) {
                due.push(thread);
            }
        }
        for thread in due {
            self.shared.user32.quiet.0.remove(&thread);
            self.skimmed(env, thread)?;
            self.clear_quiet(env, thread)?;
        }
        Ok(())
    }

    /// 印の立っていたスレッド `thread` の PeekMessageA が、今まで境界を出ずに列を読んでいたかもしれないと覚える。
    ///
    /// # 契約
    /// - 拒む: `thread` の列が無ければ `End` (印は列と共に消える)
    /// - 後: 列を最後に読んだ時は、今までのどこか ([`super::hung::Read::skimmed_until`]) @test(sake::guests hungwin::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    fn skimmed(&mut self, env: &Env<'_>, thread: ThreadId) -> Result<(), End> {
        super::msg::queue(&mut self.shared.user32, thread)?.read.skimmed_until(env.kernel.now());
        Ok(())
    }

    /// スレッド `thread` のスレッド環境の印を 0 にする (スレッドが無くなっていれば何もしない)。
    ///
    /// # 契約
    /// - 拒む: スレッド環境へ書けなければ `End`
    /// - 後: スレッドがあれば (動いているプロセスのものでも、休んでいるプロセスのものでも) その印を 0 にする
    ///   (別のプロセスが投函したときも消す、guest/childproc.golden の proc.0x00000001) @test(sake::guests childproc::the_default_host_matches_windows)
    /// - 変える: env
    /// - 失敗: 変えうる env — 書く途中で止まる
    fn clear_quiet(&self, env: &mut Env<'_>, thread: ThreadId) -> Result<(), End> {
        let Ok(process) = env.kernel.process_of(thread) else { return Ok(()) };
        let Some(entry) = self.core_of(process).and_then(|core| core.threads.get(&thread)) else { return Ok(()) };
        abi::write_u32(process, env, entry.teb.wrapping_add(TEB_PEEK_EMPTY), 0).or_fault()?.map_err(|_| state("スレッド環境へ書けない"))
    }
}

#[cfg(test)]
mod tests {
    use super::{Filter, Target, armed_window};
    use crate::win::args::Hwnd;

    /// 番号の範囲の無い選び方だけが、ゲストの PeekMessageA の比べる hwnd の値と共に印を立てる (範囲のある空は、
    /// 同じ hwnd の他の番号のメッセージが無いことを示さない)。
    #[test]
    fn only_a_peek_without_a_range_arms() {
        assert_eq!(armed_window(Filter { target: Target::Any, range: None }), Some(0));
        assert_eq!(armed_window(Filter { target: Target::Thread, range: None }), Some(0xFFFF_FFFF));
        assert_eq!(armed_window(Filter { target: Target::Window(Hwnd(0x1_0010)), range: None }), Some(0x1_0010));
        assert_eq!(armed_window(Filter { target: Target::Any, range: Some((1, 2)) }), None);
        assert_eq!(armed_window(Filter { target: Target::Window(Hwnd(0x1_0010)), range: Some((0x200, 0x20F)) }), None);
    }
}
