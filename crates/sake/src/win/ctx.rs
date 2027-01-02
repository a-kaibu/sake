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
pub use super::args::arg_byte;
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

mod access;
mod args;
pub use args::{Args, Then, args_of};
mod handle;
pub use handle::{Typed, Handle, Requesting, dispatch};
pub(super) use handle::{alone, requesting};
mod memory;
mod process;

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
        self.again().into_layers()
    }

    /// 同じ文脈を短い間だけ貸す。
    pub fn again(&mut self) -> Ctx<'_, 'e, D> {
        Ctx { win: self.win, lent: self.lent, side: self.side, under: self.under, env: self.env, at: self.at, dll: PhantomData }
    }

    /// [`Ctx::layers`] と同じものを、文脈を手放して借りる。[`Ctx::on`] で作った文脈から借りたものを、その文脈より長く使える。
    #[must_use]
    pub fn into_layers(self) -> (&'w mut D, &'w mut D::Under, &'w mut Core, &'w mut Env<'e>) {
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

    /// DLL `module` の関数 `name` の、ウィンドウの手続きとして呼ぶ入口。x64 のプログラムには x64 の呼び出しを受ける入口。
    ///
    /// # Errors
    ///
    /// `module` にその名前の関数が無いか、入口が尽きた。
    pub fn procedure_address(&mut self, module: Dll, name: &str) -> Result<u32, End> {
        let target = GateTarget::procedure(self.win.core.leaves.find(module, name).ok_or(state("入口を求めた関数が表に無い"))?, self.win.is_wide());
        self.win.gate_address(target).ok_or(End::Unsupported(Unsupported::TooManyImports))
    }

    /// 葉の DLL `module` の、export しない入口 `name` ([`crate::win::leaf::Leaf::entries`]) の番地 (同じ入口なら同じ番地)。
    ///
    /// # Errors
    ///
    /// `module` にその名前の入口が無いか、入口が尽きた。
    pub fn entry_address(&mut self, module: Dll, name: &'static str) -> Result<u32, End> {
        let target = GateTarget::procedure(self.win.core.leaves.entry(module, name).ok_or(state("求めた入口が葉の DLL に無い"))?, self.win.is_wide());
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
    /// ExpandEnvironmentStringsA の扱わない文字。
    pub fn expand_environment(&self, units: &[u16]) -> Result<Vec<u16>, super::step::Halt> {
        super::kernel32::environ::expand::expanded_units(&self.win.own.kernel32.environment, units, self.win.core.code_page)
    }

    /// 名前の文字と ANSI のコードページ。
    #[must_use]
    pub const fn name_page(&self) -> sake_kernel32_core::files::names::NamePage {
        sake_kernel32_core::files::names::NamePage { region: self.win.core.code_page, kind: self.win.own.kernel32.name_kind }
    }

    /// ASCII の名前 `name` の環境変数の ANSI の値。無ければ `None`。
    ///
    /// # Errors
    ///
    /// 扱わない形の変数。
    pub fn environment_value(&self, name: &[u8]) -> Result<Option<Vec<u8>>, super::step::Halt> {
        let value = self.win.own.kernel32.environment.value(name, self.win.core.code_page);
        value.map_err(|reason| super::step::Halt::Broken(sake_core::end::Broken::State(reason)))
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

    /// kome の今の時刻。
    #[must_use]
    pub const fn now(&self) -> kome::Instant {
        self.env.kernel.now()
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

const _: () = assert!(MAX_ARGS == 18, "tuple_args! の組の長さを MAX_ARGS に合わせる");

