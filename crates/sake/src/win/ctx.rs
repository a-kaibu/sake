//! 処理の関数の文脈 [`Ctx`] と、型のある引数 ([`FromArg`]・[`Args`])。
//!
//! 処理の関数は `fn(&mut Ctx<'_, '_, D>, (A, B, ..)) -> Result<Reply, End>` の形で書く。`D` は自分の DLL の
//! 状態 (`winmm::Winmm` など) で、文脈が貸すのはその状態 ([`Ctx::parts`])、プロセスの核 ([`Core`])、
//! ゲストのメモリの入口 ([`Env`])、呼び出した位置 ([`At`]) だけ。他の DLL の状態には触れられない。
//! 他の DLL に頼むこと (ウィンドウへの投函、スレッドを作るなど) は、DLL ごとのファイル
//! `win/<DLL>/needs.rs` の関数だけが [`Ctx::base`] と [`Ctx::whole`] で書く。どの DLL も使うプロセスのヒープ
//! ([`Ctx::heap_alloc`] など) とページ ([`Ctx::pages`]) は、文脈が直に貸す。その一覧がそのまま DLL の間の境界になる。
//!
//! 引数はスタックの 4 バイトの語から [`FromArg`] で型に変える。表の行の引数の数は処理の関数の
//! 引数の組の長さ ([`Args::COUNT`]) から決まる。表に置けるのはこの形の関数だけ ([`Handle`])。
//! `Windows` 全体を取る処理の関数は書けない。

use sake_kernel32_core::counts::Halves32;
use sake_kernel32_core::memory::regions::Indexed;
use sake_kernel32_core::word::Word;
use sake_ordered::BTreeSet;
use crate::win::args::{ComObject, Scalar};
pub use crate::win::args::{Capacity, FromArg};
use core::marker::PhantomData;

use kome::ThreadId;

use super::api::{At, Call, Dll, MAX_ARGS};
use super::companions::Deed;
use super::error::WinError;
use super::gui::Beneath;
use super::leaf::{Loans, Requests};
use super::ole32::com::Interface;
use super::gates::GateTarget;
use super::{Core, Env, Reply, Windows, state};
use crate::end::{Broken, End, Unsupported};
use super::kernel32::affinity::Mask;
use super::kernel32::vm::Origin;
use crate::guest::{PageLen, Va};

/// 処理の関数の答えを受けて、DLL の後始末をする関数。
pub type Settle<D> = fn(&mut Ctx<'_, '_, D>, Reply) -> Result<Reply, End>;

/// 処理の関数が自分の状態として借りられる DLL の状態。
pub trait DllState: Sized {
    /// 処理の関数を呼ぶときに、実行を組み立てる側 ([`Loans`]) から借りるもの。本体の DLL の状態は `Windows` の中にあるので [`Within`]、葉の DLL
    /// ([`super::leaf`]) では状態そのもの。
    type Lent: 'static;

    /// 処理の関数が、自分の状態のほかに借りる葉の DLL の状態 ([`Ctx::beside`])。借りない DLL では [`Within`]。
    type Side: 'static;

    /// 処理の関数が、自分の状態のほかに借りる、下の画面の DLL の状態 ([`Ctx::on`]・[`Ctx::under`])。借りない DLL では [`Within`]。
    type Under: Beneath;

    /// `loans` から、プロセス `process` の分を借りる。渡されていない葉の DLL なら `None`。
    fn lend<'l>(loans: &'l mut Loans<'_>, process: kome::ProcessId) -> Option<Borrowed<'l, Self>>;

    /// この DLL の状態と核を同時に借りる。
    fn split<'a>(win: &'a mut Windows, lent: &'a mut Self::Lent) -> (&'a mut Self, &'a mut Core);

    /// この DLL の状態を読む。
    fn of<'a>(win: &'a Windows, lent: &'a Self::Lent) -> &'a Self;

    /// 処理の関数が戻った後の後始末 (無ければ答えをそのまま返す)。
    const SETTLE: Option<Settle<Self>> = None;
}

/// 処理の関数が借りる三つ: 自分の状態、隣の葉の DLL の状態、下の画面の DLL の状態。
pub type Borrowed<'l, D> = (&'l mut <D as DllState>::Lent, &'l mut <D as DllState>::Side, &'l mut <D as DllState>::Under);

/// 画面の DLL `D` の処理を頼める状態。上の DLL は、下にあるものがこれを満たすときだけ、その DLL の文脈を作れる ([`Ctx::on`])。
pub trait Holds<D: DllState>: Beneath {
    /// `D` の処理の関数が借りる、自分の状態と、その下のもの。
    fn part(&mut self) -> (&mut D::Lent, &mut D::Under);
}

/// 状態が `Windows` の中にある DLL が借りるもの (何も無い)。
pub type Within = [(); 0];

/// 処理の関数の文脈: 自分の DLL の状態、プロセスの核、ゲストのメモリ、呼び出した位置。
pub struct Ctx<'w, 'e, D: DllState> {
    /// プロセス全体。DLL の状態と核は [`Ctx::parts`]、他の DLL は `needs.rs` の [`Ctx::whole`] だけが借りる。
    win: &'w mut Windows,
    /// 葉の DLL の状態。
    lent: &'w mut D::Lent,
    /// 隣の葉の DLL の状態。
    side: &'w mut D::Side,
    /// 下の画面の DLL の状態。
    under: &'w mut D::Under,
    /// ゲストのメモリと kome の入口。
    env: &'w mut Env<'e>,
    /// 呼び出したスレッドと位置。
    at: At,
    /// 文脈の DLL。
    dll: PhantomData<fn() -> D>,
}

impl<'w, 'e, D: DllState<Lent = Within, Side = Within, Under = Within>> Ctx<'w, 'e, D> {
    /// プロセスと呼び出しから、本体の DLL の文脈を作る。
    pub fn new(win: &'w mut Windows, env: &'w mut Env<'e>, at: At) -> Self {
        Ctx { win, lent: &mut [], side: &mut [], under: &mut [], env, at, dll: PhantomData }
    }
}

impl<'w, 'e, D: DllState> Ctx<'w, 'e, D> {
    /// プロセスと、借りた状態と、呼び出しから文脈を作る。
    pub(in crate::win) fn lent(win: &'w mut Windows, (lent, side, under): Borrowed<'w, D>, env: &'w mut Env<'e>, at: At) -> Self {
        Ctx { win, lent, side, under, env, at, dll: PhantomData }
    }

    /// 隣の葉の DLL の文脈。隣は、DLL の定め ([`super::leaf::leaf`]) の `beside` に書いた一つだけ。
    pub fn beside(&mut self) -> Ctx<'_, 'e, D::Side>
    where
        D::Side: DllState<Lent = D::Side, Side = Within, Under = D::Under>,
    {
        Ctx { win: self.win, lent: self.side, side: &mut [], under: self.under, env: self.env, at: self.at, dll: PhantomData }
    }

    /// 下の画面の DLL `T` の文脈。
    pub fn on<T: DllState<Side = Within>>(&mut self) -> Ctx<'_, 'e, T>
    where
        D::Under: Holds<T>,
    {
        let (lent, under) = self.under.part();
        Ctx { win: self.win, lent, side: &mut [], under, env: self.env, at: self.at, dll: PhantomData }
    }

    /// 本体の DLL `T` (kernel32・ole32 など) の文脈。同じスレッドの同じ呼び出しとして頼む。
    pub fn base<T: DllState<Lent = Within, Side = Within, Under = Within>>(&mut self) -> Ctx<'_, 'e, T> {
        Ctx::new(self.win, self.env, self.at)
    }

    /// 下の画面の DLL の状態を読む。
    #[must_use]
    pub const fn under(&self) -> &D::Under {
        self.under
    }

    /// 下の画面の DLL の状態を変えるために借りる。
    pub const fn under_mut(&mut self) -> &mut D::Under {
        self.under
    }

    /// 自分の DLL の状態、下の画面の DLL の状態、プロセスの核、ゲストのメモリを同時に借りる。
    pub fn layers(&mut self) -> (&mut D, &mut D::Under, &mut Core, &mut Env<'e>) {
        let (dll, core) = D::split(self.win, self.lent);
        (dll, self.under, core, self.env)
    }

    /// 呼び出したスレッドと位置。
    #[must_use]
    pub const fn at(&self) -> At {
        self.at
    }

    /// 呼び出したスレッド。
    #[must_use]
    pub const fn thread(&self) -> ThreadId {
        self.at.thread
    }

    /// 本体と葉の DLL の関数 `name` の、ゲストから呼べる入口の番地 (同じ関数なら同じ番地)。
    ///
    /// # Errors
    ///
    /// `module` にその名前の関数が無いか、入口が尽きた。
    pub fn function_address(&mut self, module: Dll, name: &'static str) -> Result<u32, End> {
        let target = GateTarget::Api(self.win.core.leaves.find(module, name).ok_or(state("入口を求めた関数が表に無い"))?);
        self.win.gate_address(target).ok_or(End::Unsupported(Unsupported::TooManyImports))
    }

    /// 葉の DLL `module` の、export しない入口 `name` ([`crate::win::leaf::Leaf::entries`]) の番地 (同じ入口なら同じ番地)。
    ///
    /// # Errors
    ///
    /// `module` にその名前の入口が無いか、入口が尽きた。
    pub fn entry_address(&mut self, module: Dll, name: &'static str) -> Result<u32, End> {
        let target = GateTarget::Api(self.win.core.leaves.entry(module, name).ok_or(state("求めた入口が葉の DLL に無い"))?);
        self.win.gate_address(target).ok_or(End::Unsupported(Unsupported::TooManyImports))
    }

    /// 自分の DLL の状態、プロセスの核、ゲストのメモリを同時に借りる。
    pub fn parts(&mut self) -> (&mut D, &mut Core, &mut Env<'e>) {
        let (dll, core) = D::split(self.win, self.lent);
        (dll, core, self.env)
    }

    /// 警告可能な待ちに入る前に、呼んだスレッドに積まれた非同期の手続き (QueueUserAPC) があれば、呼んで WAIT_IO_COMPLETION で終わる答え。
    ///
    /// # 契約
    /// - 拒む: 積まれた手続きが無ければ `None`
    /// - 後: 最も古い手続きを呼び、残りも呼んでから WAIT_IO_COMPLETION @test(sake::guests msgwaitex::the_default_host_matches_windows)
    pub fn deliver_apcs(&mut self) -> Option<super::Reply> {
        let thread = self.at.thread;
        super::kernel32::apc::waiting_thread((&mut self.win.own.kernel32, &mut self.win.core, self.env), thread)
    }

    /// 自分の DLL の状態を変えるために借りる。
    pub fn dll_mut(&mut self) -> &mut D {
        D::split(self.win, self.lent).0
    }

    /// プロセスの環境変数で UTF-16 の `units` の `%名前%` を展開する。
    ///
    /// # Errors
    ///
    /// ExpandEnvironmentStringsA の扱わない文字なら、その使い方を `api` の名前で返す。
    pub fn expand_environment(&self, api: &'static str, units: &[u16]) -> Result<Vec<u16>, End> {
        super::kernel32::environ::expand::expanded_units(&self.win.own.kernel32.environment, units, self.win.core.code_page).map_err(crate::win::state)?.map_err(|case| super::api::unsupported(api, case))
    }

    /// 呼ぶと Windows が DLL を読み込む動作 `deed` をしたことにする。
    ///
    /// # 契約
    /// - 後: `deed` をしたことになり、他は変わらない @test(sake::guests filetitle::the_default_host_matches_windows)
    pub const fn mark(&mut self, deed: Deed) {
        self.win.core.deeds.mark(deed);
    }

    /// 自分の DLL の状態を読む。
    #[must_use]
    pub fn dll(&self) -> &D {
        D::of(self.win, self.lent)
    }

    /// プロセスの核を読む。
    #[must_use]
    pub const fn core(&self) -> &Core {
        &self.win.core
    }

    /// ゲストのメモリと kome の入口。
    pub const fn env(&mut self) -> &mut Env<'e> {
        self.env
    }

    /// プロセス (kome の ProcessId)。
    #[must_use]
    pub const fn process(&self) -> kome::ProcessId {
        self.win.core.process
    }

    /// 子のプロセス `process` の終了コード (動いていれば `None`)。
    pub fn process_exit_code(&self, process: kome::ProcessId) -> Result<Option<u32>, End> {
        self.win.process_exit_code(process)
    }

    /// プロセス `process` を走らせてよい CPU。
    pub fn process_affinity(&self, process: kome::ProcessId) -> Result<Mask, End> {
        self.win.process_affinity(process)
    }

    /// プロセス `process` を走らせてよい CPU を `mask` にする。
    pub fn confine_process(&mut self, process: kome::ProcessId, mask: Mask) -> Result<(), End> {
        self.win.confine_process(process, mask)
    }

    /// 子のプロセス `process` の最初のスレッドの終了コード (動いていれば `None`)。
    pub fn main_thread_exit_code(&self, process: kome::ProcessId) -> Result<Option<u32>, End> {
        self.win.main_thread_exit_code(process)
    }

    /// スレッド `thread` (どのプロセスのものでも) のゲストに見せるプロセス ID とスレッド ID。
    pub fn guest_ids(&self, thread: ThreadId) -> Result<(u32, u32), End> {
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
    #[must_use]
    pub fn thread_numbered(&self, id: u32) -> Option<ThreadId> {
        self.win.cores().find_map(|core| core.threads.iter().find(|(_, state)| state.id == id).map(|(&thread, _)| thread))
    }

    /// kome の資源 `object` の印を一つ立てる (イベントを知らせる・スレッドを起こす)。
    pub fn raise_signal(&mut self, object: kome::ObjectId) -> Result<(), End> {
        self.env.kernel.signal(self.win.core.process, object, kome::SignalOp::Set(1))?;
        Ok(())
    }

    /// オブジェクト `object` の仮想関数の表の `slot` 番目の関数の番地。表と番地はプログラムの番地の幅で読む。
    ///
    /// # 契約
    /// - 拒む: 読めなければ access violation の答え、4 GB 以上の番地と kome の失敗なら `End`
    /// - 後: 表の語 @test(sake::guests errinfo::the_default_host_matches_windows) @test(sake::guests x64dragdrop::the_default_host_matches_windows)
    pub fn method_at(&mut self, ComObject(object): ComObject, slot: u32) -> Result<Result<u32, Reply>, End> {
        let word = if self.view().is_wide() { Word::Wide } else { Word::Narrow };
        let table = match self.pointer_at(Va::new(object), word)? {
            Ok(table) => table,
            Err(reply) => return Ok(Err(reply)),
        };
        self.pointer_at(Va::new(Indexed { base: table, index: slot }.address_in(word)), word)
    }

    /// `at` に置かれた `word` 幅の番地。
    ///
    /// # 契約
    /// - 拒む: 読めなければ access violation の答え、4 GB 以上の番地と kome の失敗なら `End`
    /// - 後: その番地 @test(sake::guests errinfo::the_default_host_matches_windows) @test(sake::guests x64dragdrop::the_default_host_matches_windows)
    fn pointer_at(&mut self, at: Va, word: Word) -> Result<Result<u32, Reply>, End> {
        match word {
            Word::Narrow => self.read_or_raise::<u32>(at),
            Word::Wide => match self.read_or_raise::<u64>(at)? {
                Ok(wide) => u32::try_from(wide).map(Ok).map_err(|_| state("4 GB 以上の番地のオブジェクト")),
                Err(reply) => Ok(Err(reply)),
            },
        }
    }

    /// ゲストの `addr` から `T` を読む。触れられなければ、呼んだ位置の access violation の答え。
    pub fn read_or_raise<T: super::abi::Layout>(&mut self, addr: Va) -> Result<Result<T, Reply>, End> {
        super::abi::Guest::or_raise(super::abi::read_value::<T>(self.win.core.process, self.env, addr), self.at)
    }

    /// ゲストの `addr` から `len` バイトを読む。触れられなければ、呼んだ位置の access violation の答え。
    #[flux_rs::spec(fn(&mut Self, Va, usize) -> Result<Result<Vec<u8>, Reply>, End>)]
    pub fn read_vec_or_raise(&mut self, addr: Va, len: usize) -> Result<Result<Vec<u8>, Reply>, End> {
        super::abi::Guest::or_raise(super::abi::read_vec(self.win.core.process, self.env, addr, len), self.at)
    }

    /// ゲストの `addr` へ `bytes` を書く。触れられなければ、呼んだ位置の access violation の答え。
    #[flux_rs::spec(fn(&mut Self, Va, &[u8]) -> Result<Result<(), Reply>, End>)]
    pub fn write_or_raise(&mut self, addr: Va, bytes: &[u8]) -> Result<Result<(), Reply>, End> {
        super::abi::Guest::or_raise(super::abi::write_bytes(self.win.core.process, self.env, addr, bytes), self.at)
    }

    /// 呼び出し元が引数を捨てる (cdecl の) 関数の、スタックに積まれた `N` 語の引数。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無ければ `End`
    /// - 後: 戻り番地の次からの語。触れられなければ呼んだ位置の access violation の答え @test(sake::guests trialmisc::the_default_host_matches_windows)
    /// - 失敗: 変えうる self.env — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&mut Self) -> Result<Result<[u32; N], Reply>, End>)]
    pub fn stacked<const N: usize>(&mut self) -> Result<Result<[u32; N], Reply>, End> {
        let first = self.stack_args()?;
        self.read_or_raise(first)
    }

    /// 呼び出し元が積んだ一つ目の引数の番地。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無ければ `End`
    /// - 後: 戻り番地の次の番地 @test(sake::guests trialmisc::the_default_host_matches_windows)
    pub fn stack_args(&self) -> Result<Va, End> {
        let thread = self.win.core.threads.get(&self.at.thread).ok_or(super::state("スレッドの状態が無い"))?;
        Ok(Va::new(thread.cpu.reg(sake_cpu::Reg::Esp)).wrapping_add(4))
    }

    /// ゲストの `addr` の 32 ビットの値を `change` で書き換えて前の値を返す。触れられなければ、呼んだ位置の書く access violation の答え。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: `change(前の値)` を書いて前の値、書けなければ呼んだ位置の書く access violation の答え (読めない所でも書く触れ方) @test(sake::guests intercmp::the_default_host_matches_windows)
    #[flux_rs::spec(fn<F>(&mut Self, Va, F) -> Result<Result<u32, Reply>, End>)]
    pub fn modify_or_raise<F: Fn(u32) -> u32>(&mut self, addr: Va, change: F) -> Result<Result<u32, Reply>, End> {
        super::abi::Guest::or_raise(super::abi::modify_u32(self.win.core.process, self.env, addr, change), self.at)
    }

    /// 続けた読み書き ([`super::abi::batch`]) の結果 `result` の、触れられなかった番地を、呼び出したスレッドのアクセス違反の例外の答えにする。
    pub fn or_raise<T>(&self, result: Result<T, sake_cpu::exec::MemFault>) -> Result<T, Reply> {
        result.map_err(|fault| Reply::Raise(super::access_violation(self.at.eip, fault)))
    }

    /// kome の今の時刻。
    #[must_use]
    pub const fn now(&self) -> kome::Instant {
        self.env.kernel.now()
    }

    /// `interface` の COM の区画をゲストのメモリに作る (ole32 の区画の表。COM を返す DLL が共に使う)。
    ///
    /// # 契約
    /// - 拒む: 区画を作れなければ `End` (尽きれば `Limit`)
    /// - 後: 新しい区画の番地 @test(sake-ddraw::ddraw ddraw::the_ddraw_scenario_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Interface) -> Result<u32, End>)]
    pub fn com_object(&mut self, interface: &'static Interface) -> Result<u32, End> {
        self.win.com_new(self.env, interface)?.map_err(End::Limit)
    }

    /// [`Ctx::com_object`] で作った COM の区画 `addr` を空ける。
    ///
    /// # 契約
    /// - 前: `addr` は [`Ctx::com_object`] で作って空けていない区画 @caller
    /// - 拒む: 区画を空けられなければ `End`
    /// - 後: 区画が空きに戻る @test(sake-ddraw::ddraw ddraw::the_ddraw_scenario_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), End>)]
    pub fn free_com_object(&mut self, addr: u32) -> Result<(), End> {
        self.win.com_free(self.env, addr)
    }

    /// Direct3D の資源の中身を置く `len` バイトの領域 (中身は 0) をゲストのメモリに確保する (kernel32 の仮想メモリ)。
    ///
    /// # 契約
    /// - 拒む: 確保できなければ `End` (尽きれば `Limit`)
    /// - 後: 確保した領域の先頭 @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d8init::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<Va, End>)]
    pub fn surface_memory(&mut self, len: u32) -> Result<Va, End> {
        let pages = PageLen::covering(len).ok_or(End::Limit(kome::Resource::BackingBytes))?;
        self.pages(pages, Origin::Surface)
    }

    /// 使い道 `origin` の `len` バイトの領域 (中身は 0) をゲストのメモリに確保する (kernel32 の仮想メモリ)。
    ///
    /// # 契約
    /// - 拒む: 確保できなければ `End` (尽きれば `Limit`)
    /// - 後: 確保した領域の先頭 @test(sake::guests palrgb::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, PageLen, Origin) -> Result<Va, End>)]
    pub fn pages(&mut self, len: PageLen, origin: Origin) -> Result<Va, End> {
        self.win.allocate(self.env, len, origin)?.map_err(End::Limit)
    }

    /// [`Ctx::pages`] か [`Ctx::surface_memory`] で確保した領域を返す。
    ///
    /// # 契約
    /// - 前: `base` は確保した領域の先頭 @caller
    /// - 拒む: 返せなければ `End`
    /// - 後: 領域が無い @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d8init::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Va) -> Result<(), End>)]
    pub fn free_pages(&mut self, base: Va) -> Result<(), End> {
        self.win.release(self.env, base)
    }

    /// プロセス全体とメモリの入口。DLL の間の口 (`win/<DLL>/needs.rs`) だけが使う。
    pub const fn whole(&mut self) -> (&mut Windows, &mut Env<'e>) {
        (self.win, self.env)
    }

    /// プロセス全体を読む。DLL の間の口 (`win/<DLL>/needs.rs`) だけが使う。
    #[must_use]
    pub const fn view(&self) -> &Windows {
        self.win
    }
}

/// 最後のエラー (TEB の LastErrorValue) を書く DLL。レジストリ (advapi32) は Windows 実機で最後のエラーを変えず
/// (guest/registry.golden)、エラーの番号を関数の値で返すので、[`Advapi32`](crate::win::advapi32::Advapi32) には実装しない:
/// レジストリの処理から最後のエラーを書く道は型の上で無い (振る舞いは registry の縦断シナリオが守る)。
///
pub trait SetsLastError: DllState {}

impl<D: SetsLastError> Ctx<'_, '_, D> {
    /// 呼び出したスレッドの最後のエラーを `error` にする (SetLastError)。
    pub fn set_last_error(&mut self, error: WinError) -> Result<(), End> {
        self.win.set_last_error(self.env, self.at.thread, error)
    }

    /// 呼び出し元のスレッドの最後のエラーコード。
    pub fn last_error(&mut self) -> Result<u32, End> {
        self.win.last_error(self.env, self.at.thread)
    }

    /// 呼び出したスレッドの最後のエラーを `error` にして、`value` を返す答え。
    #[flux_rs::spec(fn(&mut Self, WinError, u32) -> Result<Reply, End>)]
    pub fn fail(&mut self, error: WinError, value: u32) -> Result<Reply, End> {
        self.set_last_error(error)?;
        Ok(Reply::Return(value))
    }
}

/// 処理の関数の引数の組。
pub trait Args: Sized {
    /// 引数の数 (stdcall で呼び出し先が捨てる 4 バイトの語の数)。
    const COUNT: usize;

    /// スタックから読んだ語の並びを組にする。
    fn from_words(words: &[u32]) -> Option<Self>;

    /// 組の中の描く先の DC ([`FromArg::drawing_dc`]) に、`recording` に入るものがあるか。
    fn any_drawing_dc(&self, _recording: &BTreeSet<u32>) -> bool {
        false
    }
}

impl Args for () {
    const COUNT: usize = 0;

    fn from_words(words: &[u32]) -> Option<Self> {
        words.is_empty().then_some(())
    }
}

/// 同じ種類の引数を並べた配列。
impl<T: Scalar, const N: usize> Args for [T; N] {
    const COUNT: usize = N;

    fn from_words(words: &[u32]) -> Option<Self> {
        let words: [u32; N] = words.try_into().ok()?;
        Some(words.map(T::from_scalar))
    }
}

/// 倍精度の数の並び。一つの数に二つの語 (下の語が先)。
impl<const N: usize> Args for [f64; N] {
    const COUNT: usize = N * 2;

    fn from_words(words: &[u32]) -> Option<Self> {
        let (pairs, []) = words.as_chunks::<2>() else { return None };
        let pairs: [[u32; 2]; N] = pairs.try_into().ok()?;
        Some(pairs.map(|[low, high]| f64::from_bits(Halves32 { low, high }.quad())))
    }
}

/// 組 `A` の後に組 `B` の続く引数。語の幅の違う引数の混ざる関数が使う (glTexGend の語二つと倍精度の数)。
#[derive(Clone, Copy, Debug)]
pub struct Then<A, B>(pub A, pub B);

impl<A: Args, B: Args> Args for Then<A, B> {
    const COUNT: usize = A::COUNT + B::COUNT;

    fn from_words(words: &[u32]) -> Option<Self> {
        let (first, second) = words.split_at_checked(A::COUNT)?;
        Some(Then(A::from_words(first)?, B::from_words(second)?))
    }

    fn any_drawing_dc(&self, recording: &BTreeSet<u32>) -> bool {
        self.0.any_drawing_dc(recording) || self.1.any_drawing_dc(recording)
    }
}

/// 長さ 1 から [`MAX_ARGS`] の組の [`Args`]。
macro_rules! tuple_args {
    ($count:literal; $($name:ident $word:ident),+) => {
        impl<$($name: FromArg),+> Args for ($($name,)+) {
            const COUNT: usize = $count;

            fn from_words(words: &[u32]) -> Option<Self> {
                let [$($word),+]: [u32; $count] = words.try_into().ok()?;
                Some(($($name::from_arg($word),)+))
            }

            fn any_drawing_dc(&self, recording: &BTreeSet<u32>) -> bool {
                let ($($word,)+) = self;
                $(
                    if let Some(dc) = $word.drawing_dc()
                        && recording.contains(&dc)
                    {
                        return true;
                    }
                )+
                false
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
tuple_args!(15; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7, A8 w8, A9 w9, A10 w10, A11 w11, A12 w12, A13 w13, A14 w14, A15 w15);
tuple_args!(16; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7, A8 w8, A9 w9, A10 w10, A11 w11, A12 w12, A13 w13, A14 w14, A15 w15, A16 w16);
tuple_args!(17; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7, A8 w8, A9 w9, A10 w10, A11 w11, A12 w12, A13 w13, A14 w14, A15 w15, A16 w16, A17 w17);
tuple_args!(18; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7, A8 w8, A9 w9, A10 w10, A11 w11, A12 w12, A13 w13, A14 w14, A15 w15, A16 w16, A17 w17, A18 w18);
const _: () = assert!(MAX_ARGS == 18, "tuple_args! の組の長さを MAX_ARGS に合わせる");

/// 引数の数を表の行の 1 バイトにする。[`MAX_ARGS`] を超える数はコンパイルで拒む。
///
/// # Panics
///
/// `count` が [`MAX_ARGS`] を超える (定数で呼ぶので、コンパイルが止まる)。
#[flux_rs::spec(fn(usize{v: v <= 15}) -> u8)]
#[must_use]
pub const fn arg_byte(count: usize) -> u8 {
    assert!(count <= MAX_ARGS, "引数の数が MAX_ARGS を超える");
    let [low, ..] = count.to_le_bytes();
    low
}

/// 文脈の形の処理の関数 (`fn(&mut Ctx<D>, A)`) の印。
pub struct Typed<D, A>(PhantomData<fn() -> (D, A)>);

/// 表の行に置ける処理の関数。印 `M` は形を区別するだけで、関数の型から一つに決まる。
pub trait Handle<M>: Copy {
    /// 引数の数 (stdcall で捨てる語の数)。
    const ARGS: u8;

    /// 呼び出しを処理する。
    fn handle(self, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), call: &Call<'_>) -> Result<Reply, End>;
}

/// 描く先の DC を受け取る関数 `name` に、メタファイルの DC を渡した。
///
/// # 契約
/// - 拒む: 引数にメタファイルの DC があれば `Unsupported`
pub(super) fn refuse_recording(recording: bool, name: &'static str) -> Result<(), End> {
    if recording {
        return Err(super::api::unsupported(name, super::cases::CoreCase::MetafileDc));
    }
    Ok(())
}

/// 表と違う数の引数。
const WRONG_COUNT: End = End::Broken(Broken::State("引数の数が表と違う"));

impl<F, D: DllState, A: Args> Handle<Typed<D, A>> for F
where
    F: Copy + for<'w, 'e> Fn(&mut Ctx<'w, 'e, D>, A) -> Result<Reply, End>,
{
    const ARGS: u8 = arg_byte(A::COUNT);

    fn handle(self, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), call: &Call<'_>) -> Result<Reply, End> {
        alone(self, (loans, process), call, A::from_words(call.args).ok_or(WRONG_COUNT), A::any_drawing_dc)
    }
}

/// 葉の DLL にも頼む処理の関数 (`fn(&mut Ctx<D>, Requests, A)`、`D` は本体の DLL) の印。
pub struct Requesting<D, A>(PhantomData<fn() -> (D, A)>);

impl<F, D: DllState<Lent = Within, Side = Within, Under = Within>, A: Args> Handle<Requesting<D, A>> for F
where
    F: Copy + for<'w, 'e, 'a, 'l> Fn(&mut Ctx<'w, 'e, D>, Requests<'a, 'l>, A) -> Result<Reply, End>,
{
    const ARGS: u8 = arg_byte(A::COUNT);

    fn handle(self, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), call: &Call<'_>) -> Result<Reply, End> {
        requesting(self, (loans, process), call, A::from_words(call.args).ok_or(WRONG_COUNT), A::any_drawing_dc)
    }
}

/// 自分の DLL だけで済む処理の関数を、読んだ引数 `args` と DLL の文脈で呼び、DLL の後始末 ([`DllState::SETTLE`]) をする。`drawing` は引数に
/// 記録中の DC があるかを見る。
///
/// # Errors
///
/// 引数を読めないか、DLL の状態を借りられないか、記録中の DC を渡されたか、処理の関数の失敗。
pub(super) fn alone<D: DllState, A>(
    handler: impl FnOnce(&mut Ctx<'_, '_, D>, A) -> Result<Reply, End>,
    (loans, process): (&mut Loans<'_>, (&mut Windows, &mut Env<'_>)),
    call: &Call<'_>,
    args: Result<A, End>,
    drawing: fn(&A, &BTreeSet<u32>) -> bool,
) -> Result<Reply, End> {
    let args = args?;
    let mut ctx = super::leaf::enter(loans, process, At { thread: call.thread, eip: call.eip })?;
    refuse_recording(drawing(&args, &ctx.core().recording_dcs), call.name)?;
    let reply = handler(&mut ctx, args)?;
    match D::SETTLE {
        Some(settle) => settle(&mut ctx, reply),
        None => Ok(reply),
    }
}

/// 葉の DLL にも頼む処理の関数を、読んだ引数 `args` と本体の DLL の文脈で呼ぶ。`drawing` は引数に記録中の DC があるかを見る。
///
/// # Errors
///
/// 引数を読めないか、記録中の DC を渡されたか、処理の関数の失敗。
pub(super) fn requesting<D: DllState<Lent = Within, Side = Within, Under = Within>, A>(
    handler: impl FnOnce(&mut Ctx<'_, '_, D>, Requests<'_, '_>, A) -> Result<Reply, End>,
    (loans, (win, env)): (&mut Loans<'_>, (&mut Windows, &mut Env<'_>)),
    call: &Call<'_>,
    args: Result<A, End>,
    drawing: fn(&A, &BTreeSet<u32>) -> bool,
) -> Result<Reply, End> {
    let args = args?;
    refuse_recording(drawing(&args, &win.core.recording_dcs), call.name)?;
    handler(&mut Ctx::new(win, env, At { thread: call.thread, eip: call.eip }), Requests::new(loans), args)
}

/// 処理の関数の引数の数 (表の行の `args`)。
#[must_use]
pub const fn args_of<M, H: Handle<M>>(_: &H) -> u8 {
    H::ARGS
}

/// 表の行の処理を呼ぶ。
pub fn dispatch<M, H: Handle<M>>(handler: H, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), call: &Call<'_>) -> Result<Reply, End> {
    handler.handle(loans, process, call)
}
