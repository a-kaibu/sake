//! x64 のスレッド: スタック・スレッド環境 (TEB64)・TLS を置いて始め、終わったら外す。

use sake_num::{Absent, OrAbsent as _};
use sake_kernel32_core::thread::layout::Stack;
use kome::{Resource, Start, ThreadId};
use sake_cpu::Flags;
use sake_x64::{Cpu, Reg};

use super::WideTask;
use super::gate::{After, Level};
use crate::end::End;
use crate::guest::{PageLen, Va};
use crate::win::env::abi::{self, Guest};
use crate::win::error::WinError;
use crate::win::kernel32::vm::Origin;
use crate::win::word::Word;
use crate::win::{Env, GATE_FIRST, GateTarget, TEB_LAST_ERROR, TlsReason, Windows, state};

/// スレッド環境 (TEB64) の欄。
const TEB64_STACK_BASE: u32 = 0x08;
const TEB64_STACK_LIMIT: u32 = 0x10;
const TEB64_FIBER: u32 = 0x20;
const TEB64_SELF: u32 = 0x30;
const TEB64_PROCESS_ID: u32 = 0x40;
const TEB64_THREAD_ID: u32 = 0x48;
const TEB64_TLS_POINTER: u32 = 0x58;
const TEB64_PEB: u32 = 0x60;
/// 最後のエラー。32 ビットのスレッド環境の値と、関数を呼ぶ前後で写し合う。
pub(super) const TEB64_LAST_ERROR: u32 = 0x68;
/// スレッド環境 (0x1838 バイトの構造を置くページ) の後ろの、TLS の追加の欄の位置。使うまでスレッド環境からは指さない。
pub(in crate::win) const EXPANSION_AT: u32 = 0x2000;
/// TLS の追加の欄 (1024 個) の長さ。
pub(in crate::win) const EXPANSION_LEN: u32 = 0x2000;
/// スレッド環境と追加の欄を置く区画の長さ。
const TEB_BLOCK: PageLen = PageLen::GRANULE;
const _: () = assert!(EXPANSION_AT + EXPANSION_LEN <= TEB_BLOCK.get());
/// 入口に着いたときの、スタックの上からの位置。呼び出し側が空ける 32 バイトと戻り先で、RSP は 16 の倍数より 8 小さい。
const FIRST_FRAME: u32 = 40;
/// 入口に着いたときのフラグ (guest/x64call.golden の entry.flags。kernel32 が入口を呼ぶ前の、結果が 0 の比較が残る)。
const ENTRY_FLAGS: Flags = Flags::from_bits(Flags::IF | Flags::ZF | Flags::PF);
/// x64 の C の呼び出しの初めの x87 の制御語 (精度は 53 ビット、例外は全て止めてある)。
const THREAD_CONTROL: u16 = 0x027F;

/// 一つのスレッドのために取った領域。
pub(super) struct Room {
    /// スタックの先頭 (低い端)。
    stack: Va,
    /// スタックの長さ。
    len: PageLen,
    /// スレッド環境と、TLS の追加の欄。
    teb: Va,
    /// TLS の内容と、その指し先の表。スレッド環境からは指してある。
    tls: Option<Va>,
}

impl Windows {
    /// スレッドの領域を取り、TLS の初めの内容を置く。スタックの長さは `len`。
    ///
    /// # 契約
    /// - 拒む: TLS の初めの内容を読めないか、作りかけを戻せなければ `End`。資源が足りなければ `Ok(Err(資源))` で、作りかけを戻す
    /// - 後: 0 で埋まったスタックとスレッド環境、実行ファイルに TLS があればその内容 @test(sake::guests x64call::the_default_host_matches_windows)
    pub(super) fn wide_room(&mut self, env: &mut Env<'_>, len: PageLen) -> Result<Result<Room, Resource>, End> {
        let stack = match self.allocate(env, len, Origin::Stack)? {
            Ok(stack) => stack,
            Err(resource) => return Ok(Err(resource)),
        };
        let teb = match self.allocate(env, TEB_BLOCK, Origin::ThreadTls)? {
            Ok(teb) => teb,
            Err(resource) => {
                self.release(env, stack)?;
                return Ok(Err(resource));
            }
        };
        let tls = match self.win64.tls {
            None => None,
            Some(dir) => match self.thread_tls(env, dir, (Word::Wide, teb.wrapping_add(TEB64_TLS_POINTER)))? {
                Ok((block, _)) => Some(block),
                Err(resource) => {
                    self.release(env, teb)?;
                    self.release(env, stack)?;
                    return Ok(Err(resource));
                }
            },
        };
        Ok(Ok(Room { stack, len, teb, tls }))
    }

    /// x64 のスレッド `thread` のスタックの確保の先頭と、TEB64 の StackBase。
    ///
    /// # 契約
    /// - 拒む: x64 のスレッドでないか、TEB64 を読めなければ `End`
    /// - 後: x64 のコードが使うスタックの範囲 @test(sake::guests x64stack::the_default_host_matches_windows)
    pub(in crate::win) fn wide_stack_span(&mut self, env: &mut Env<'_>, thread: ThreadId) -> Result<(u32, u32), End> {
        let (stack, teb) = {
            let task = self.task_wide(thread)?;
            (task.stack, task.teb)
        };
        let base = abi::read_value::<u32>(self.core.process, env, teb.wrapping_add(TEB64_STACK_BASE)).or_fault()?.map_err(|_| state("TEB64 を読めない"))?;
        Ok((stack.get(), base))
    }

    /// 取った領域を外す。
    ///
    /// # 契約
    /// - 拒む: 外せなければ `End`
    /// - 後: スタック・スレッド環境・TLS の内容の確保が無い @test(sake::guests x64locks::the_default_host_matches_windows)
    /// - 失敗: 変えうる self, env — 一部を外した後で止まる
    #[flux_rs::spec(fn(&mut Self, &mut Env, Va, Va, Option<Va>) -> Result<(), End>)]
    fn release_room(&mut self, env: &mut Env<'_>, stack: Va, teb: Va, tls: Option<Va>) -> Result<(), End> {
        self.release(env, stack)?;
        self.release(env, teb)?;
        match tls {
            Some(block) => self.release(env, block),
            None => Ok(()),
        }
    }

    /// 32 ビットの形で作ったスレッド `thread` (番号 `id`、32 ビットのスタックは `esp`) に、`room` で `start(parameter)` から始まる
    /// x64 の状態を付ける。
    ///
    /// # 契約
    /// - 前: `room` は [`Windows::wide_room`] が取ったまま @caller
    /// - 拒む: 置いたばかりの所へ書けないか、プロセス環境が無ければ `End`
    /// - 後: スレッドは 32 ビットの初めの仕事の後で x64 の `start` から走る。戻り先はスレッドの終わりの入口、RCX は `parameter`、RDX は `start`、GS は TEB64 @test(sake::guests x64call::the_default_host_matches_windows) @test(sake::guests x64locks::the_default_host_matches_windows)
    /// - 失敗: 変えうる env — 一部を書いた後で止まる
    #[flux_rs::spec(fn(&mut Self, &mut Env, (ThreadId, u32, u32), Room, Option<(Va, Va)>) -> Result<(), End>)]
    pub(super) fn furnish(&mut self, env: &mut Env<'_>, (thread, id, esp): (ThreadId, u32, u32), room: Room, begins: Option<(Va, Va)>) -> Result<(), End> {
        // 通知や時計のスレッドは x64 の初めの関数を持たず、32 ビットの処理から x64 の手続きを呼ぶだけ。
        let (start, parameter) = begins.absent(Absent::Omitted, (Va::new(0), Va::new(0)));
        let process = self.core.process;
        let environment = self.win64.environment.ok_or(state("x64 のプロセス環境が無い"))?;
        let Room { stack, len, teb, tls } = room;
        let layout = Stack { base: stack.get(), len: len.get() };
        let top = Va::new(layout.top());
        let sp = Va::new(layout.below_top(FIRST_FRAME));
        // 番地の上の 32 ビットは、0 で埋まったページのまま。
        let words = [
            (teb.wrapping_add(TEB64_STACK_BASE), top.get()),
            (teb.wrapping_add(TEB64_STACK_LIMIT), stack.get()),
            (teb.wrapping_add(TEB64_FIBER), sake_kernel32_core::thread::fiber::NOT_A_FIBER),
            (teb.wrapping_add(TEB64_SELF), teb.get()),
            (teb.wrapping_add(TEB64_PROCESS_ID), self.core.pid),
            (teb.wrapping_add(TEB64_THREAD_ID), id),
            (teb.wrapping_add(TEB64_PEB), environment.get()),
            (sp, GATE_FIRST),
        ];
        words
            .into_iter()
            .try_for_each(|(at, value)| abi::write_u32(process, env, at, value))
            .or_fault()?
            .map_err(|_| state("新しいスレッドの領域へ書けない"))?;
        let mut cpu = Cpu::new(u64::from(start.get()));
        for (reg, value) in [(Reg::Rsp, sp), (Reg::Rcx, parameter), (Reg::Rdx, start)] {
            cpu.set_reg(reg, u64::from(value.get()));
        }
        cpu.flags = ENTRY_FLAGS;
        cpu.fpu.set_control(THREAD_CONTROL);
        cpu.gs_base = u64::from(teb.get());
        let task = WideTask { cpu, teb, stack, tls, expansion: None, levels: vec![Level::Flat { after: After::Start { entry: begins }, esp }], from_guest: None, to_guest: None };
        self.win64.tasks.as_mut().ok_or(state("x64 のプログラムではない"))?.insert(thread, task);
        Ok(())
    }

    /// x64 のプログラムのスレッドを作り、`start(parameter)` から実行できる状態にする。スレッド ID を返す。
    ///
    /// # 契約
    /// - 拒む: 作りかけを戻せないか、新しい領域へ書けなければ `End`。資源が足りなければ `Ok(Err(資源))` で、作りかけを戻す
    /// - 後: 長さ `stack` の x64 と 32 ビットのスタックを持つスレッド。最後のエラーは ERROR_SEM_NOT_FOUND。`begin` が `Start::Suspended` なら止まって始まる @test(sake::guests x64locks::the_default_host_matches_windows)
    /// - 失敗: 変えうる self, env — スレッドを作った後で止まる
    #[flux_rs::spec(fn(&mut Self, &mut Env, (Va, Va), PageLen, Start) -> Result<Result<u32, Resource>, End>)]
    pub(in crate::win) fn spawn_wide(&mut self, env: &mut Env<'_>, begins: (Va, Va), stack: PageLen, begin: Start) -> Result<Result<u32, Resource>, End> {
        let room = match self.wide_room(env, stack)? {
            Ok(room) => room,
            Err(resource) => return Ok(Err(resource)),
        };
        let entry = self.gate_address(GateTarget::WideReturn).ok_or(state("x64 へ戻る入口"))?;
        let id = match self.spawn(env, Va::new(entry), 0, stack, TlsReason::ThreadAttach, begin)? {
            Ok(id) => id,
            Err(resource) => {
                self.release_room(env, room.stack, room.teb, room.tls)?;
                return Ok(Err(resource));
            }
        };
        let thread = self.core.records.thread(id).ok_or(state("作ったばかりのスレッド"))?;
        let esp = self.flat_stack(thread)?;
        self.furnish(env, (thread, id, esp), room, Some(begins))?;
        // x64 の入口へ移るときに、最後のエラーは 32 ビットのスレッド環境から写る。
        let last_error = self.core.threads.get(&thread).ok_or(state("作ったばかりのスレッド"))?.teb.wrapping_add(TEB_LAST_ERROR);
        abi::write_u32(self.core.process, env, last_error, WinError::SEM_NOT_FOUND.number()).or_fault()?.map_err(|_| state("新しいスレッドの環境へ書けない"))?;
        Ok(Ok(id))
    }

    /// DLL の通知や時計のスレッド `thread` (番号 `id`) に、x64 の手続きを呼ぶための状態を付ける。32 ビットのプログラムなら何もしない。
    ///
    /// # 契約
    /// - 拒む: 新しい領域へ書けなければ `End`。資源が足りなければ `Limit`
    /// - 後: x64 のプログラムのスレッドは、長さ `stack` の x64 のスタックと TEB64 を持つ @test(sake::guests x64audio::the_default_host_matches_windows)
    /// - 失敗: 変えうる self, env — 一部を作った後で止まる
    #[flux_rs::spec(fn(&mut Self, &mut Env, (ThreadId, u32), PageLen) -> Result<(), End>)]
    pub(in crate::win) fn furnish_service(&mut self, env: &mut Env<'_>, (thread, id): (ThreadId, u32), stack: PageLen) -> Result<(), End> {
        if !self.is_wide() {
            return Ok(());
        }
        let room = self.wide_room(env, stack)?.map_err(End::Limit)?;
        let esp = self.flat_stack(thread)?;
        self.furnish(env, (thread, id, esp), room, None)
    }

    /// 終わったスレッドの x64 の状態を消し、プロセスが生きていれば (`alive`) 領域を外す。
    ///
    /// # 契約
    /// - 拒む: 領域を外せなければ `End`
    /// - 後: x64 の形のスレッドでなければ何もしない @test(sake::guests x64locks::the_default_host_matches_windows)
    /// - 失敗: 変えうる self, env — 状態を消した後で止まる
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, bool) -> Result<(), End>)]
    pub(in crate::win) fn wide_exited(&mut self, env: &mut Env<'_>, thread: ThreadId, alive: bool) -> Result<(), End> {
        let Some(task) = self.win64.tasks.as_mut().and_then(|tasks| tasks.remove(&thread)) else { return Ok(()) };
        if alive { self.release_room(env, task.stack, task.teb, task.tls) } else { Ok(()) }
    }
}
