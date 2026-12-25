//! 葉の DLL: 本体の DLL (kernel32・user32・gdi32・ole32 など) から参照されず、本体を使うだけの DLL の口。
//!
//! 本体は葉の DLL の型を知らない。知るのは、関数の表と読み込みの続き ([`Leaf`]) と、状態を貸す相手 ([`Leaves`]) だけで、どちらも実行を組み立てる側
//! (`sake_windows::leaves`) が渡す。葉の DLL を直しても本体を作り直さず、本体から葉の DLL を直に呼ぶことは書けない。
//!
//! 葉の DLL の状態は、処理の関数を呼ぶときに組み立てる側から借りて文脈 ([`Ctx`]) に入れる。本体の処理の関数には貸さないので、本体の処理が葉の
//! DLL の状態を動かすこともできない。

use core::any::Any;
use std::rc::{Rc, Weak};

use kome::{IoId, IoOutcome, ProcessId};

use super::api::{Api, At, Dll, ORDINALS};
use super::ctx::{Ctx, DllState};
use super::callback::{Arg, Callback, Then};
use super::exports::{Exported, by_ordinal};
use super::{Answered, Env, Reply, Windows, state};
use crate::end::End;
use crate::pe::Symbol;
use crate::svc::files::FileKey;

/// 葉の DLL の状態を持つもの (実行を組み立てる側)。
pub trait Leaves: Lender + Default {
    /// 実行に入れる葉の DLL。
    const ALL: &'static [&'static Leaf];
    /// このビルドの識別: 実行結果に効きうる全てのソースの SHA-256 (16 進)。記録が名乗る ([`crate::trace::runtime`])。
    const BUILD: &'static str;
}

/// 葉の DLL の状態を貸すもの。
pub trait Lender {
    /// プロセス `process` の葉の DLL `dll` の状態。葉の DLL でなければ `None`。
    fn lend(&mut self, process: ProcessId, dll: Dll) -> Option<&mut dyn Any>;

    /// プロセス `process` の二つの葉の DLL の状態を同時に。どちらかが葉の DLL でないか、同じ DLL なら `None`。
    fn lend_two(&mut self, process: ProcessId, dlls: (Dll, Dll)) -> Option<(&mut dyn Any, &mut dyn Any)>;

    /// 終わったプロセス `process` の、プロセスごとの状態を捨てる。
    fn forget(&mut self, process: ProcessId);
}

/// 処理の関数を呼ぶ間、組み立てる側から借りている葉の DLL の状態。
pub struct Loans<'a>(&'a mut dyn Lender);

impl<'a> Loans<'a> {
    /// `lender` から借りる。
    pub fn new(lender: &'a mut dyn Lender) -> Self {
        Loans(lender)
    }

    /// プロセス `process` の葉の DLL `dll` の状態。
    pub fn state(&mut self, process: ProcessId, dll: Dll) -> Option<&mut dyn Any> {
        self.0.lend(process, dll)
    }

    /// プロセス `process` の二つの葉の DLL の状態。
    pub(in crate::win) fn two(&mut self, process: ProcessId, dlls: (Dll, Dll)) -> Option<(&mut dyn Any, &mut dyn Any)> {
        self.0.lend_two(process, dlls)
    }

    /// 終わったプロセス `process` の、プロセスごとの状態を捨てる。
    pub(in crate::win) fn forget(&mut self, process: ProcessId) {
        self.0.forget(process);
    }
}

/// 葉の DLL 一つ。
#[derive(Debug)]
pub struct Leaf {
    /// どの DLL か。
    pub dll: Dll,
    /// 関数の表の全て。
    pub tables: &'static [&'static [Api]],
    /// ファイル全体の読み込みを出す DLL の、読み終えた後。
    pub reads: Option<Reads>,
}

/// 終端したファイル全体の読み込み。
#[derive(Clone, Copy, Debug)]
pub struct Finished<'a> {
    /// 要求の番号。
    pub io: IoId,
    /// 読んだファイル。
    pub file: FileKey,
    /// 終端の仕方。
    pub outcome: IoOutcome,
    /// 読んだ中身。
    pub data: &'a [u8],
}

/// 読み終えた後の答えを決める関数。
type Settled = fn(&mut Loans<'_>, (&mut Windows, &mut Env<'_>), At, Finished<'_>) -> Result<Answered, End>;

/// [`super::Whole::Leaf`] で出した読み込みの続き。
#[derive(Clone, Copy, Debug)]
pub struct Reads {
    /// 読み終えた後の答えを決める。
    pub settled: Settled,
    /// 待っていたスレッドが終わった読み込みを忘れる。
    pub forget: fn(&mut Loans<'_>, ProcessId, IoId) -> Result<(), End>,
}

/// 実行に入れた葉の DLL の一覧。
#[derive(Clone, Copy, Debug)]
pub struct Shelf(&'static [&'static Leaf]);

impl Shelf {
    /// 葉の DLL を一つも入れない一覧 (本体の DLL だけ)。
    pub const BASE: Shelf = Shelf(&[]);

    /// `L` の葉の DLL の一覧。
    #[must_use]
    pub const fn of<L: Leaves>() -> Shelf {
        Shelf(L::ALL)
    }

    /// 葉の DLL `dll`。
    pub(in crate::win) fn get(self, dll: Dll) -> Option<&'static Leaf> {
        self.0.iter().copied().find(|leaf| leaf.dll == dll)
    }

    /// `dll` の関数の表。実行に入れていない葉の DLL なら空。
    #[must_use]
    pub fn tables(self, dll: Dll) -> &'static [&'static [Api]] {
        self.get(dll).map(|leaf| leaf.tables).or_else(|| dll.within()).unwrap_or(&[])
    }

    /// `dll` の、名前 `name` の関数。
    ///
    /// # 契約
    /// - 拒む: `dll` の表に無ければ `None`
    /// - 後: `dll` の表にある、その名前の関数 @test(every_api_is_found_where_the_tables_put_it)
    #[must_use]
    pub fn find(self, dll: Dll, name: &str) -> Option<&'static Api> {
        self.tables(dll).iter().find_map(|apis| apis.iter().find(|spec| spec.name == name))
    }

    /// `dll` の、import の記号の関数。
    ///
    /// # 契約
    /// - 後: 名前なら表のその名前の関数、序数なら Windows の export のその序数の名前 (名前の無い序数は [`ORDINALS`] の名前) の関数。無ければ `None` @test(every_ordinal_names_an_api) @test(sake::guests olepicture::the_default_host_matches_windows)
    #[must_use]
    pub fn find_symbol(self, dll: Dll, symbol: &Symbol) -> Option<&'static Api> {
        let ordinal = match symbol {
            Symbol::Name(name) => return self.find(dll, name),
            Symbol::Ordinal(ordinal) => *ordinal,
        };
        if let Some(Exported::Named(name)) = by_ordinal(dll.name(), ordinal) {
            return self.find(dll, name);
        }
        let (_, _, name) = ORDINALS.iter().find(|(owner, number, _)| *owner == dll && *number == ordinal)?;
        self.find(dll, name)
    }
}

/// 葉の DLL `D` の処理の文脈を、`loans` の状態を借りて作る。
pub fn enter<'w, 'e, D: DllState>(loans: &'w mut Loans<'_>, (win, env): (&'w mut Windows, &'w mut Env<'e>), at: At) -> Result<Ctx<'w, 'e, D>, End> {
    let lent = D::lend(loans, win.core.process).ok_or(state("状態を渡されていない葉の DLL"))?;
    Ok(Ctx::lent(win, lent, env, at))
}

/// [`Nexts`] に預けた続き一つの印。印を捨てれば (手続きが戻らずに終われば) 続きも要らない。
#[derive(Clone, Debug)]
struct Ticket(Rc<()>);

/// 手続きが戻るまで葉の DLL の状態に預ける続き。
#[derive(Debug)]
pub(in crate::win) struct Nexts<T>(Vec<(Weak<()>, T)>);

impl<T> Default for Nexts<T> {
    fn default() -> Self {
        Nexts(Vec::new())
    }
}

impl<T> Nexts<T> {
    /// 続き `next` を預ける。印を捨てられた続きは消す。
    fn hold(&mut self, next: T) -> Ticket {
        self.0.retain(|(held, _)| held.strong_count() > 0);
        let ticket = Rc::new(());
        self.0.push((Rc::downgrade(&ticket), next));
        Ticket(ticket)
    }

    /// 印 `ticket` の続きを受け取る。
    fn take(&mut self, ticket: &Ticket) -> Option<T> {
        let at = self.0.iter().position(|(held, _)| held.as_ptr() == Rc::as_ptr(&ticket.0))?;
        Some(self.0.swap_remove(at).1)
    }
}

/// 呼んだ手続きの答えで次にすることを決める葉の DLL。
pub(in crate::win) trait Continues: DllState {
    /// 続き。
    type Next;

    /// 預かっている続き。
    fn nexts(&mut self) -> &mut Nexts<Self::Next>;

    /// 手続きが `result` で戻った後の続き `next`。`contents` は渡した中身を読み戻したもの。
    fn returned(ctx: &mut Ctx<'_, '_, Self>, next: Self::Next, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End>;
}

/// 預けた続きを受け取って進める関数。
type Proceed = fn(&mut Loans<'_>, (&mut Windows, &mut Env<'_>), At, &Ticket, (u32, &[Vec<u8>])) -> Result<Reply, End>;

/// 葉の DLL に預けた続き。
#[derive(Debug)]
pub struct Resume {
    /// 続きの印。
    ticket: Ticket,
    /// 続きを進める関数。
    proceed: Proceed,
}

impl Clone for Resume {
    /// 同じ続きを指すもの。(関数のポインタの `clone` を導出すると Flux が止まるので、写して書く。)
    fn clone(&self) -> Self {
        Resume { ticket: self.ticket.clone(), proceed: self.proceed }
    }
}

impl PartialEq for Resume {
    /// 同じ続きを指すか。
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.ticket.0, &other.ticket.0)
    }
}

impl Eq for Resume {}

impl Resume {
    /// 手続きが `returned` (結果と、読み戻した中身) で戻った後へ進む。
    pub(in crate::win) fn run(&self, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), at: At, returned: (u32, &[Vec<u8>])) -> Result<Reply, End> {
        (self.proceed)(loans, process, at, &self.ticket, returned)
    }
}

/// DLL `D` に預けた続き `ticket` を進める。
fn proceed<D: Continues>(loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), at: At, ticket: &Ticket, (result, contents): (u32, &[Vec<u8>])) -> Result<Reply, End> {
    let mut ctx = enter::<D>(loans, process, at)?;
    let next = ctx.dll_mut().nexts().take(ticket).ok_or(state("預けていない続き"))?;
    D::returned(&mut ctx, next, result, contents)
}

/// 手続き `target` を引数 `args` で呼び、戻ったら `next` を続ける ([`Continues::returned`])。
pub(in crate::win) fn call<D: Continues>(ctx: &mut Ctx<'_, '_, D>, target: u32, args: Vec<Arg>, next: D::Next) -> Reply {
    let ticket = ctx.dll_mut().nexts().hold(next);
    Reply::Call(Callback { target, args, then: Then::Leaf(Resume { ticket, proceed: proceed::<D> }) })
}

/// 葉の DLL `$dll` を定める: 処理の関数が状態 `$state` を借りられるようにして、関数の表 `TABLES` を持つ [`Leaf`] を `LEAF` に置く。状態を書かないのは、
/// 他の葉の DLL の状態で動く DLL。`beside` は処理の関数が一緒に借りる隣の葉の DLL ([`Ctx::beside`])、`settles` は処理の関数が戻った後の後始末、`reads` はファイル全体の読み込みの続き。
#[macro_export]
macro_rules! leaf {
    ($dll:ident) => {
        /// 実行に入れる葉の DLL。
        pub static LEAF: $crate::win::leaf::Leaf = $crate::win::leaf::Leaf { dll: $crate::win::api::Dll::$dll, tables: &TABLES, reads: None };
    };
    ($dll:ident, $state:ident $(, beside $side:ident)? $(, settles $settle:expr)? $(, reads $reads:expr)?) => {
        /// 実行に入れる葉の DLL。
        pub static LEAF: $crate::win::leaf::Leaf = $crate::win::leaf::Leaf {
            dll: $crate::win::api::Dll::$dll,
            tables: &TABLES,
            reads: $crate::win::leaf::leaf!(@reads $($reads)?),
        };

        /// 葉の DLL の状態。
        pub type State = $state;

        impl $crate::win::ctx::DllState for $state {
            type Lent = $state;

            type Side = $crate::win::leaf::leaf!(@side $($side)?);

            $(const SETTLE: Option<$crate::win::ctx::Settle<Self>> = Some($settle);)?

            fn lend<'l>(loans: &'l mut $crate::win::leaf::Loans<'_>, process: kome::ProcessId) -> Option<(&'l mut Self::Lent, &'l mut Self::Side)> {
                $crate::win::leaf::leaf!(@lend loans, process, $dll, $state $(, $side)?)
            }

            fn split<'a>(win: &'a mut $crate::win::Windows, lent: &'a mut $state) -> (&'a mut Self, &'a mut $crate::win::Core) {
                (lent, &mut win.core)
            }

            fn of<'a>(_: &'a $crate::win::Windows, lent: &'a $state) -> &'a Self {
                lent
            }
        }
    };
    (@side) => { $crate::win::ctx::Within };
    (@side $side:ident) => { $side };
    (@lend $loans:ident, $process:ident, $dll:ident, $state:ident) => {
        Some(($loans.state($process, $crate::win::api::Dll::$dll)?.downcast_mut::<$state>()?, &mut []))
    };
    (@lend $loans:ident, $process:ident, $dll:ident, $state:ident, $side:ident) => {{
        let (own, side) = $loans.two($process, ($crate::win::api::Dll::$dll, $crate::win::api::Dll::$side))?;
        Some((own.downcast_mut::<$state>()?, side.downcast_mut::<$side>()?))
    }};
    (@reads) => { None };
    (@reads $reads:expr) => { Some($reads) };
}
pub use leaf;
