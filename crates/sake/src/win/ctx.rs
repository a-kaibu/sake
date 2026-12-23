//! 処理の関数の文脈 [`Ctx`] と、型のある引数 ([`FromArg`]・[`Args`])。
//!
//! 処理の関数は `fn(&mut Ctx<'_, '_, D>, (A, B, ..)) -> Result<Reply, End>` の形で書く。`D` は自分の DLL の
//! 状態 (`winmm::Winmm` など) で、文脈が貸すのはその状態 ([`Ctx::parts`])、プロセスの核 ([`Core`])、
//! ゲストのメモリの入口 ([`Env`])、呼び出した位置 ([`At`]) だけ。他の DLL の状態には触れられない。
//! 他の DLL に頼むこと (ウィンドウへの投函、スレッドを作るなど) は、DLL ごとのファイル
//! `win/<DLL>/needs.rs` の関数だけが [`Ctx::whole`] で書く。その一覧がそのまま DLL の間の境界になり、
//! sake-lint の規則 ctx-needs が `whole` をそこの外で呼ばないことを確かめる。
//!
//! 引数はスタックの 4 バイトの語から [`FromArg`] で型に変える。表の行の引数の数は処理の関数の
//! 引数の組の長さ ([`Args::COUNT`]) から決まる。表に置けるのはこの形の関数だけ ([`Handle`])。
//! `Windows` 全体を取る処理の関数は書けない。

use crate::win::args::TypedArg;
use core::marker::PhantomData;

use kome::ThreadId;

use super::api::{At, Call, MAX_ARGS};
use super::error::WinError;
use super::handles::Handle as KernelHandle;
use super::ole32::com::Interface;
use super::user32::Hwnd;
use super::{Core, Env, Reply, Windows};
use crate::end::{Broken, End};
use super::kernel32::affinity::Mask;
use super::kernel32::vm::Origin;
use crate::guest::{PageLen, Va};

/// 処理の関数の答えを受けて、DLL の後始末をする関数。
pub(crate) type Settle<D> = fn(&mut Ctx<'_, '_, D>, Reply) -> Result<Reply, End>;

/// 処理の関数が自分の状態として借りられる DLL の状態。
pub(crate) trait DllState: Sized {
    /// プロセスからこの DLL の状態と核を同時に借りる。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: `win` の中のこの DLL の欄と核の欄
    /// - 変える: win
    /// - 失敗: 何も変えない
    fn split(win: &mut Windows) -> (&mut Self, &mut Core);

    /// プロセスのこの DLL の状態を読む。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: `win` の中のこの DLL の欄
    /// - 変える: なし
    /// - 失敗: 何も変えない
    fn of(win: &Windows) -> &Self;

    /// 処理の関数が戻った後の後始末 (無ければ答えをそのまま返す)。
    const SETTLE: Option<Settle<Self>> = None;
}

/// 処理の関数の文脈: 自分の DLL の状態、プロセスの核、ゲストのメモリ、呼び出した位置。
pub(crate) struct Ctx<'w, 'e, D: DllState> {
    /// プロセス全体。DLL の状態と核は [`Ctx::parts`]、他の DLL は `needs.rs` の [`Ctx::whole`] だけが借りる。
    win: &'w mut Windows,
    /// ゲストのメモリと kome の入口。
    env: &'w mut Env<'e>,
    /// 呼び出したスレッドと位置。
    at: At,
    /// 文脈の DLL。
    dll: PhantomData<fn() -> D>,
}

impl<'w, 'e, D: DllState> Ctx<'w, 'e, D> {
    /// プロセスと呼び出しから文脈を作る。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: `win` と `env` を借りた、位置 `at` の文脈 (文脈を通して変える)
    /// - 変える: win, env
    /// - 失敗: 何も変えない
    pub(crate) fn new(win: &'w mut Windows, env: &'w mut Env<'e>, at: At) -> Self {
        Ctx { win, env, at, dll: PhantomData }
    }

    /// 呼び出したスレッドと位置。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 文脈を作ったときの位置
    /// - 変える: なし
    /// - 失敗: 何も変えない
    pub(crate) const fn at(&self) -> At {
        self.at
    }

    /// 呼び出したスレッド。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 文脈を作ったときのスレッド
    /// - 変える: なし
    /// - 失敗: 何も変えない
    pub(crate) const fn thread(&self) -> ThreadId {
        self.at.thread
    }

    /// 自分の DLL の状態、プロセスの核、ゲストのメモリを同時に借りる。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: この DLL の状態、核、メモリの入口
    /// - 変える: なし
    /// - 失敗: 何も変えない
    pub(crate) fn parts(&mut self) -> (&mut D, &mut Core, &mut Env<'e>) {
        let (dll, core) = D::split(self.win);
        (dll, core, self.env)
    }

    /// 自分の DLL の状態を変えるために借りる。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: この DLL の状態
    /// - 変える: なし
    /// - 失敗: 何も変えない
    pub(crate) fn dll_mut(&mut self) -> &mut D {
        D::split(self.win).0
    }

    /// 自分の DLL の状態を読む。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: この DLL の状態
    /// - 変える: なし
    /// - 失敗: 何も変えない
    pub(crate) fn dll(&self) -> &D {
        D::of(self.win)
    }

    /// プロセスの核を読む。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: プロセスの核
    /// - 変える: なし
    /// - 失敗: 何も変えない
    pub(crate) const fn core(&self) -> &Core {
        &self.win.core
    }

    /// ゲストのメモリと kome の入口。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 文脈が借りている入口
    /// - 変える: なし
    /// - 失敗: 何も変えない
    pub(crate) const fn env(&mut self) -> &mut Env<'e> {
        self.env
    }

    /// プロセス (kome の ProcessId)。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 核のプロセス
    /// - 変える: なし
    /// - 失敗: 何も変えない
    pub(crate) const fn process(&self) -> kome::ProcessId {
        self.win.core.process
    }

    /// 子のプロセス `process` の終了コード (動いていれば `None`)。
    ///
    /// # 契約
    /// - 拒む: [`Windows::process_exit_code`] の拒むもの
    /// - 後: [`Windows::process_exit_code`] の答え
    /// - 変える: なし
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号と終了コードはどの値でも (覚えた値を返すだけ)
    #[flux_rs::spec(fn(&Self, kome::ProcessId) -> Result<Option<u32>, End>)]
    pub(crate) fn process_exit_code(&self, process: kome::ProcessId) -> Result<Option<u32>, End> {
        self.win.process_exit_code(process)
    }

    /// プロセス `process` を走らせてよい CPU。
    ///
    /// # 契約
    /// - 拒む: [`Windows::process_affinity`] の拒むもの
    /// - 後: [`Windows::process_affinity`] の答え
    /// - 変える: なし
    /// - 失敗: 何も変えない
    pub(in crate::win) fn process_affinity(&self, process: kome::ProcessId) -> Result<Mask, End> {
        self.win.process_affinity(process)
    }

    /// プロセス `process` を走らせてよい CPU を `mask` にする。
    ///
    /// # 契約
    /// - 拒む: [`Windows::confine_process`] の拒むもの
    /// - 後: [`Windows::confine_process`] に従う
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(in crate::win) fn confine_process(&mut self, process: kome::ProcessId, mask: Mask) -> Result<(), End> {
        self.win.confine_process(process, mask)
    }

    /// 子のプロセス `process` の最初のスレッドの終了コード (動いていれば `None`)。
    ///
    /// # 契約
    /// - 拒む: [`Windows::main_thread_exit_code`] の拒むもの
    /// - 後: [`Windows::main_thread_exit_code`] の答え
    /// - 変える: なし
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号と終了コードはどの値でも (覚えた値を返すだけ)
    #[flux_rs::spec(fn(&Self, kome::ProcessId) -> Result<Option<u32>, End>)]
    pub(crate) fn main_thread_exit_code(&self, process: kome::ProcessId) -> Result<Option<u32>, End> {
        self.win.main_thread_exit_code(process)
    }

    /// スレッド `thread` (どのプロセスのものでも) のゲストに見せるプロセス ID とスレッド ID。
    ///
    /// # 契約
    /// - 拒む: kome が知らないスレッドか、そのプロセスかスレッドの状態が無ければ `End`
    /// - 後: スレッドのプロセスの ID とスレッドの ID (guest/wndthread.golden、guest/childproc.golden)
    /// - 変える: なし
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号と終了コードはどの値でも (覚えた値を返すだけ)
    #[flux_rs::spec(fn(&Self, ThreadId) -> Result<(u32, u32), End>)]
    pub(crate) fn guest_ids(&self, thread: ThreadId) -> Result<(u32, u32), End> {
        let process = self.env.kernel.process_of(thread).map_err(End::from)?;
        let core = self.win.core_of(process).ok_or(End::Broken(Broken::State("スレッドのプロセスの状態が無い")))?;
        let id = core.threads.get(&thread).map(|entry| entry.id).ok_or(End::Broken(Broken::State("スレッドの状態が無い")))?;
        Ok((core.pid, id))
    }

    /// 番号が `id` のスレッド (動いているプロセスのものも、休んでいるプロセスのものも)。
    ///
    /// # 契約
    /// - 拒む: 番号のスレッドが無いか、終わっていれば `None`
    /// - 後: `guest_ids` がその番号を答えるスレッド @test(sake::guests enumthread::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Option<ThreadId>)]
    pub(crate) fn thread_numbered(&self, id: u32) -> Option<ThreadId> {
        self.win.cores().find_map(|core| core.threads.iter().find(|(_, state)| state.id == id).map(|(&thread, _)| thread))
    }

    /// kome の資源 `object` の印を一つ立てる (イベントを知らせる・スレッドを起こす)。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: `object` の印が一つ立つ
    /// - 変える: self.env
    /// - 失敗: 変えうる self.env — kome の失敗
    pub(crate) fn raise_signal(&mut self, object: kome::ObjectId) -> Result<(), End> {
        self.env.kernel.signal(self.win.core.process, object, kome::SignalOp::Set(1))?;
        Ok(())
    }

    /// ゲストのオブジェクト `object` の、仮想関数の表の `slot` 番目の方法の番地。触れられなければ、呼んだ位置の access violation の答え。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 表に書いてある番地
    /// - 変える: self.env
    /// - 失敗: 変えうる self.env — 読むために借りる。ゲストの状態は変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (読めなければ access violation の答え)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Result<Result<u32, Reply>, End>)]
    pub(crate) fn method_at(&mut self, object: u32, slot: u32) -> Result<Result<u32, Reply>, End> {
        match self.read_or_raise::<u32>(Va::new(object))? {
            Ok(table) => self.read_or_raise::<u32>(Va::new(table.wrapping_add(slot.wrapping_mul(4)))),
            Err(reply) => Ok(Err(reply)),
        }
    }

    /// ゲストの `addr` から `T` を読む。触れられなければ、呼んだ位置の access violation の答え。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 読めれば値、触れられなければ呼んだ位置の access violation の答え
    /// - 変える: self.env
    /// - 失敗: 変えうる self.env — 読むために借りる。ゲストの状態は変えない
    pub(crate) fn read_or_raise<T: super::abi::Layout>(&mut self, addr: Va) -> Result<Result<T, Reply>, End> {
        super::abi::Guest::or_raise(super::abi::read_value::<T>(self.win.core.process, self.env, addr), self.at)
    }

    /// ゲストの `addr` へ `bytes` を書く。触れられなければ、呼んだ位置の access violation の答え。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 書ければ `Ok(())`、触れられなければ呼んだ位置の access violation の答え
    /// - 変える: self.env
    /// - 失敗: 変えうる self.env — 書く途中で止まる
    ///
    /// 篩型で絞らない: 番地とバイト列はどの値でも (ゲストのメモリに書くだけ)
    #[flux_rs::spec(fn(&mut Self, Va, &[u8]) -> Result<Result<(), Reply>, End>)]
    pub(crate) fn write_or_raise(&mut self, addr: Va, bytes: &[u8]) -> Result<Result<(), Reply>, End> {
        super::abi::Guest::or_raise(super::abi::write_bytes(self.win.core.process, self.env, addr, bytes), self.at)
    }

    /// 呼び出し元が引数を捨てる (cdecl の) 関数の、スタックに積まれた `N` 語の引数。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無ければ `End`
    /// - 後: 戻り番地の次からの語。触れられなければ呼んだ位置の access violation の答え @test(sake::guests trialmisc::the_default_host_matches_windows)
    /// - 変える: self.env
    /// - 失敗: 変えうる self.env — 読むために借りる。ゲストの状態は変えない
    ///
    /// 篩型で絞らない: 語の数と積まれた語はどの値でも (読むだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<Result<[u32; N], Reply>, End>)]
    pub(crate) fn stacked<const N: usize>(&mut self) -> Result<Result<[u32; N], Reply>, End> {
        let first = self.stack_args()?;
        self.read_or_raise(first)
    }

    /// 呼び出し元が積んだ一つ目の引数の番地。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無ければ `End`
    /// - 後: 戻り番地の次の番地 @test(sake::guests trialmisc::the_default_host_matches_windows)
    pub(crate) fn stack_args(&self) -> Result<Va, End> {
        let thread = self.win.core.threads.get(&self.at.thread).ok_or(super::state("スレッドの状態が無い"))?;
        Ok(Va::new(thread.cpu.reg(sake_cpu::Reg::Esp)).wrapping_add(4))
    }

    /// ゲストの `addr` の 32 ビットの値を `change` で書き換えて前の値を返す。触れられなければ、呼んだ位置の書く access violation の答え。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: `change(前の値)` を書いて前の値、書けなければ呼んだ位置の書く access violation の答え (読めない所でも書く触れ方) @test(sake::guests intercmp::the_default_host_matches_windows)
    /// - 変える: self.env
    /// - 失敗: 変えうる self.env — 書く途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読んで書くだけ)
    #[flux_rs::spec(fn<F>(&mut Self, Va, F) -> Result<Result<u32, Reply>, End>)]
    pub(crate) fn modify_or_raise<F: Fn(u32) -> u32>(&mut self, addr: Va, change: F) -> Result<Result<u32, Reply>, End> {
        super::abi::Guest::or_raise(super::abi::modify_u32(self.win.core.process, self.env, addr, change), self.at)
    }

    /// 続けた読み書き ([`super::abi::batch`]) の結果 `result` の、触れられなかった番地を、呼び出したスレッドのアクセス違反の例外の答えにする。
    ///
    /// # 契約
    /// - 拒む: 触れられなかったなら、この呼び出しの access violation の答え
    /// - 後: 触れられたなら `result` の値
    /// - 変える: なし
    /// - 失敗: 何も変えない
    pub(crate) fn or_raise<T>(&self, result: Result<T, sake_cpu::exec::MemFault>) -> Result<T, Reply> {
        result.map_err(|fault| Reply::Raise(super::access_violation(self.at.eip, fault)))
    }

    /// kome の今の時刻。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: kome の時計の今の時刻
    /// - 変える: なし
    /// - 失敗: 何も変えない
    pub(crate) const fn now(&self) -> kome::Instant {
        self.env.kernel.now()
    }

    /// `interface` の COM の区画をゲストのメモリに作る (ole32 の区画の表。COM を返す DLL が共に使う)。
    ///
    /// # 契約
    /// - 拒む: 区画を作れなければ `End` (尽きれば `Limit`)
    /// - 後: 新しい区画の番地 @test(sake::ddraw ddraw::the_ddraw_scenario_matches_windows)
    /// - 変える: self.win, self.env
    /// - 失敗: 変えうる self.win, self.env — 区画を作る途中で止まる
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (載せるだけ)
    #[flux_rs::spec(fn(&mut Self, &Interface) -> Result<u32, End>)]
    pub(crate) fn com_object(&mut self, interface: &'static Interface) -> Result<u32, End> {
        self.win.com_new(self.env, interface)?.map_err(End::Limit)
    }

    /// [`Ctx::com_object`] で作った COM の区画 `addr` を空ける。
    ///
    /// # 契約
    /// - 前: `addr` は [`Ctx::com_object`] で作って空けていない区画 @caller
    /// - 拒む: 区画を空けられなければ `End`
    /// - 後: 区画が空きに戻る @test(sake::ddraw ddraw::the_ddraw_scenario_matches_windows)
    /// - 変える: self.win, self.env
    /// - 失敗: 変えうる self.env — 空ける途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), End>)]
    pub(crate) fn free_com_object(&mut self, addr: u32) -> Result<(), End> {
        self.win.com_free(self.env, addr)
    }

    /// Direct3D の資源の中身を置く `len` バイトの領域 (中身は 0) をゲストのメモリに確保する (kernel32 の仮想メモリ)。
    ///
    /// # 契約
    /// - 拒む: 確保できなければ `End` (尽きれば `Limit`)
    /// - 後: 確保した領域の先頭 @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d8init::the_default_host_matches_windows)
    /// - 変える: self.win, self.env
    /// - 失敗: 変えうる self.win, self.env — 確保する途中で止まる
    ///
    /// 篩型で絞らない: 大きさはどの値でも (確保するだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<Va, End>)]
    pub(in crate::win) fn surface_memory(&mut self, len: u32) -> Result<Va, End> {
        let pages = PageLen::covering(len).ok_or(End::Limit(kome::Resource::BackingBytes))?;
        self.win.allocate(self.env, pages, Origin::Surface)?.map_err(End::Limit)
    }

    /// [`Ctx::surface_memory`] で確保した領域を返す。
    ///
    /// # 契約
    /// - 前: `base` は [`Ctx::surface_memory`] の領域の先頭 @caller
    /// - 拒む: 返せなければ `End`
    /// - 後: 領域が無い @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d8init::the_default_host_matches_windows)
    /// - 変える: self.win, self.env
    /// - 失敗: 変えうる self.win, self.env — 返す途中で止まる
    #[flux_rs::spec(fn(&mut Self, Va) -> Result<(), End>)]
    pub(in crate::win) fn free_surface_memory(&mut self, base: Va) -> Result<(), End> {
        self.win.release(self.env, base)
    }

    /// プロセス全体とメモリの入口。DLL の間の口 (`win/<DLL>/needs.rs`) だけが使う (規則 ctx-needs)。
    ///
    /// # 契約
    /// - 前: `win/<DLL>/needs.rs` か、この文脈の入口から呼ぶ @caller
    /// - 拒む: なし
    /// - 後: 文脈が借りているプロセスとメモリの入口
    /// - 変える: なし
    /// - 失敗: 何も変えない
    pub(in crate::win) const fn whole(&mut self) -> (&mut Windows, &mut Env<'e>) {
        (self.win, self.env)
    }

    /// プロセス全体を読む。DLL の間の口 (`win/<DLL>/needs.rs`) だけが使う (規則 ctx-needs)。
    ///
    /// # 契約
    /// - 前: `win/<DLL>/needs.rs` から呼ぶ @caller
    /// - 拒む: なし
    /// - 後: 文脈が借りているプロセス
    /// - 変える: なし
    /// - 失敗: 何も変えない
    pub(in crate::win) const fn view(&self) -> &Windows {
        self.win
    }
}

/// スタックの一つの語から作る引数の型。
pub(crate) trait FromArg: Sized {
    /// 語 `raw` を型にする。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: `raw` のビットをそのまま持つ値
    /// - 変える: なし
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(u32) -> Self)]
    fn from_arg(raw: u32) -> Self;
}

/// 最後のエラー (TEB の LastErrorValue) を書く DLL。レジストリ (advapi32) は Windows 実機で最後のエラーを変えず
/// (guest/registry.golden)、エラーの番号を関数の値で返すので、[`Advapi32`](crate::win::advapi32::Advapi32) には実装しない:
/// レジストリの処理から最後のエラーを書く道は型の上で無い (振る舞いは registry の縦断シナリオが守る)。
///
pub(crate) trait SetsLastError: DllState {}

impl<D: SetsLastError> Ctx<'_, '_, D> {
    /// 呼び出したスレッドの最後のエラーを `error` にする (SetLastError)。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無いか、スレッド環境へ書けなければ `End`
    /// - 後: 呼び出したスレッドの最後のエラーは `error`
    /// - 変える: self.env
    /// - 失敗: 変えうる self.env — 書く途中で止まる
    pub(crate) fn set_last_error(&mut self, error: WinError) -> Result<(), End> {
        self.win.set_last_error(self.env, self.at.thread, error)
    }

    /// 呼び出したスレッドの最後のエラーを `error` にして、`value` を返す答え。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無いか、スレッド環境へ書けなければ `End`
    /// - 後: 呼び出したスレッドの最後のエラーは `error` で、`value` を返す答え
    /// - 変える: self.env
    /// - 失敗: 変えうる self.env — 書く途中で止まる
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(&mut Self, WinError, u32) -> Result<Reply, End>)]
    pub(crate) fn fail(&mut self, error: WinError, value: u32) -> Result<Reply, End> {
        self.set_last_error(error)?;
        Ok(Reply::Return(value))
    }
}

impl FromArg for u32 {
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(u32) -> Self)]
    fn from_arg(raw: u32) -> Self {
        raw
    }
}

impl FromArg for i32 {
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(u32) -> Self)]
    fn from_arg(raw: u32) -> Self {
        raw.cast_signed()
    }
}

impl FromArg for f32 {
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(u32) -> Self)]
    fn from_arg(raw: u32) -> Self {
        f32::from_bits(raw)
    }
}

/// 1 バイトと 2 バイトの整数の引数。語の下の方だけを使い、上のビットは呼び出し側のごみ (stdcall)。
macro_rules! narrow_args {
    ($($number:ident [$($low:ident),+]),+) => {$(
        impl FromArg for $number {
            ///
            /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
            #[flux_rs::spec(fn(u32) -> Self)]
            fn from_arg(raw: u32) -> Self {
                let [$($low,)+ ..] = raw.to_le_bytes();
                $number::from_le_bytes([$($low),+])
            }
        }
    )+};
}

narrow_args!(u8 [low], i8 [low], u16 [low, high], i16 [low, high]);

impl FromArg for Va {
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(u32) -> Self)]
    fn from_arg(raw: u32) -> Self {
        Va::new(raw)
    }
}

/// ゲストが渡した入れ物の大きさ (バイトか要素の数)。数としての意味は処理の関数が決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Capacity(pub(crate) u32);

impl FromArg for Capacity {
    /// 篩型で絞らない: 大きさはゲストの値で、u32 の全ての値をとる
    #[flux_rs::sig(fn(u32) -> Capacity)]
    fn from_arg(raw: u32) -> Self {
        Capacity(raw)
    }
}

impl FromArg for Hwnd {
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(u32) -> Self)]
    fn from_arg(raw: u32) -> Self {
        Hwnd(raw)
    }
}

impl FromArg for KernelHandle {
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(u32) -> Self)]
    fn from_arg(raw: u32) -> Self {
        KernelHandle(raw)
    }
}

/// 処理の関数の引数の組。
pub(crate) trait Args: Sized {
    /// 引数の数 (stdcall で呼び出し先が捨てる 4 バイトの語の数)。
    const COUNT: usize;

    /// スタックから読んだ語の並びを組にする。
    ///
    /// # 契約
    /// - 拒む: 語の数が [`Args::COUNT`] でなければ `None`
    /// - 後: 語を順に [`FromArg`] で変えた組
    /// - 変える: なし
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&[u32]) -> Option<Self>)]
    fn from_words(words: &[u32]) -> Option<Self>;
}

impl Args for () {
    const COUNT: usize = 0;

    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&[u32]) -> Option<Self>)]
    fn from_words(words: &[u32]) -> Option<Self> {
        words.is_empty().then_some(())
    }
}

/// 語をそのまま並べた配列。引数をまとめて別の関数へ渡す処理の関数が使う。
impl<const N: usize> Args for [u32; N] {
    const COUNT: usize = N;

    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&[u32]) -> Option<Self>)]
    fn from_words(words: &[u32]) -> Option<Self> {
        words.try_into().ok()
    }
}

/// 倍精度の数の並び。一つの数に二つの語 (下の語が先)。
impl<const N: usize> Args for [f64; N] {
    const COUNT: usize = N * 2;

    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&[u32]) -> Option<Self>)]
    fn from_words(words: &[u32]) -> Option<Self> {
        let (pairs, []) = words.as_chunks::<2>() else { return None };
        let pairs: [[u32; 2]; N] = pairs.try_into().ok()?;
        Some(pairs.map(|[low, high]| f64::from_bits(u64::from(high) << 32 | u64::from(low))))
    }
}

/// 長さ 1 から [`MAX_ARGS`] の組の [`Args`]。
macro_rules! tuple_args {
    ($count:literal; $($name:ident $word:ident),+) => {
        impl<$($name: FromArg),+> Args for ($($name,)+) {
            const COUNT: usize = $count;

            ///
            /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
            #[flux_rs::spec(fn(&[u32]) -> Option<Self>)]
            fn from_words(words: &[u32]) -> Option<Self> {
                let [$($word),+]: [u32; $count] = words.try_into().ok()?;
                Some(($($name::from_arg($word),)+))
            }
        }
    };
}

tuple_args!(1; A1 w1);
tuple_args!(2; A1 w1, A2 w2);
tuple_args!(3; A1 w1, A2 w2, A3 w3);
tuple_args!(4; A1 w1, A2 w2, A3 w3, A4 w4);
tuple_args!(5; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5);
tuple_args!(6; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6);
tuple_args!(7; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7);
tuple_args!(8; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7, A8 w8);
tuple_args!(9; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7, A8 w8, A9 w9);
tuple_args!(10; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7, A8 w8, A9 w9, A10 w10);
tuple_args!(11; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7, A8 w8, A9 w9, A10 w10, A11 w11);
tuple_args!(12; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7, A8 w8, A9 w9, A10 w10, A11 w11, A12 w12);
tuple_args!(13; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7, A8 w8, A9 w9, A10 w10, A11 w11, A12 w12, A13 w13);
tuple_args!(14; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7, A8 w8, A9 w9, A10 w10, A11 w11, A12 w12, A13 w13, A14 w14);
const _: () = assert!(MAX_ARGS == 14, "tuple_args! の組の長さを MAX_ARGS に合わせる");

/// 引数の数を表の行の 1 バイトにする。[`MAX_ARGS`] を超える数はコンパイルで拒む。
///
/// # 契約
/// - 前: `count` は [`MAX_ARGS`] (14) 以下 (呼ぶ側は型の組から数える) @flux
/// - 拒む: `count` が [`MAX_ARGS`] より多い (定数の評価が止まり、コンパイルの誤りになる)
/// - 後: `count` の下位のバイト
#[flux_rs::spec(fn(usize{v: v <= 14}) -> u8)]
pub(crate) const fn arg_byte(count: usize) -> u8 {
    assert!(count <= MAX_ARGS, "引数の数が MAX_ARGS を超える");
    let [low, ..] = count.to_le_bytes();
    low
}

/// 文脈の形の処理の関数 (`fn(&mut Ctx<D>, A)`) の印。
pub(crate) struct Typed<D, A>(PhantomData<fn() -> (D, A)>);

/// 表の行に置ける処理の関数。印 `M` は形を区別するだけで、関数の型から一つに決まる。
pub(crate) trait Handle<M>: Copy {
    /// 引数の数 (stdcall で捨てる語の数)。
    const ARGS: u8;

    /// 呼び出しを処理する。
    ///
    /// # 契約
    /// - 拒む: 引数の語の数が表と違えば `End`
    /// - 後: 処理の関数の答え
    /// - 変える: win, env
    /// - 失敗: 変えうる win, env — 処理の関数に従う
    fn handle(self, win: &mut Windows, env: &mut Env<'_>, call: &Call<'_>) -> Result<Reply, End>;
}

/// 表と違う数の引数。
const WRONG_COUNT: End = End::Broken(Broken::State("引数の数が表と違う"));

impl<F, D: DllState, A: Args> Handle<Typed<D, A>> for F
where
    F: Copy + for<'w, 'e> Fn(&mut Ctx<'w, 'e, D>, A) -> Result<Reply, End>,
{
    const ARGS: u8 = arg_byte(A::COUNT);

    fn handle(self, win: &mut Windows, env: &mut Env<'_>, call: &Call<'_>) -> Result<Reply, End> {
        let args = A::from_words(call.args).ok_or(WRONG_COUNT)?;
        let mut ctx = Ctx::new(win, env, At { thread: call.thread, eip: call.eip });
        let reply = self(&mut ctx, args)?;
        match D::SETTLE {
            Some(settle) => settle(&mut ctx, reply),
            None => Ok(reply),
        }
    }
}

/// 処理の関数の引数の数 (表の行の `args`)。
///
/// # 契約
/// - 拒む: 引数が [`MAX_ARGS`] より多い処理の関数 (コンパイルの誤り)
/// - 後: 処理の関数の引数の数
///
/// 篩型で絞らない: 個数は型で決まる定数 (H::ARGS を返すだけ)
#[flux_rs::spec(fn<M, H>(&H) -> u8)]
pub(crate) const fn args_of<M, H: Handle<M>>(_: &H) -> u8 {
    H::ARGS
}

/// 表の行の処理を呼ぶ。
///
/// # 契約
/// - 拒む: [`Handle::handle`] に従う
/// - 後: [`Handle::handle`] に従う
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 処理の関数に従う
pub(crate) fn dispatch<M, H: Handle<M>>(handler: H, win: &mut Windows, env: &mut Env<'_>, call: &Call<'_>) -> Result<Reply, End> {
    handler.handle(win, env, call)
}

/// 引数が全て型つきの組。
pub(crate) trait TypedArgs: Args {}

impl<A: TypedArg + FromArg> TypedArgs for (A,) {}
impl<A: TypedArg + FromArg, B: TypedArg + FromArg> TypedArgs for (A, B) {}
impl<A: TypedArg + FromArg, B: TypedArg + FromArg, C: TypedArg + FromArg> TypedArgs for (A, B, C) {}

/// `api!(.., typed f)` の行で、`f` の引数が全て型つきだとコンパイルで確かめる。
///
/// # 契約
/// - 拒む: 生の整数の引数がある処理の関数 (コンパイルの誤り)
/// - 後: 何もしない
///
/// 篩型で絞らない: 値を見ない
#[flux_rs::spec(fn<D, A, F>(&F))]
pub(crate) const fn typed_args<D: DllState, A: TypedArgs, F: Fn(&mut Ctx<'_, '_, D>, A) -> Result<Reply, End>>(_: &F) {}
