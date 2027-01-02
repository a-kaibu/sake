//! 葉の DLL: 本体の DLL (kernel32・user32・gdi32・ole32 など) から参照されず、本体を使うだけの DLL の口。
//!
//! 本体は葉の DLL の型を知らない。知るのは、関数の表と読み込みの続き ([`Leaf`]) と、状態を貸す相手 ([`Leaves`]) だけで、どちらも実行を組み立てる側
//! (`sake_windows::leaves`) が渡す。葉の DLL を直しても本体を作り直さず、本体から葉の DLL を直に呼ぶことは書けない。
//!
//! 葉の DLL の状態は、処理の関数を呼ぶときに組み立てる側から借りて文脈 ([`Ctx`]) に入れる。本体の処理の関数には貸さないので、本体の処理が葉の
//! DLL の状態を動かすこともできない。

use crate::win::args::ComObject;
use core::any::Any;

use kome::{IoId, IoOutcome, ObjectId, ProcessId, ThreadId, WaitOutcome};
use sake_save::Save;

use super::api::{Api, At, Call, Dll, Form};
use super::ctx::{Ctx, DllState};
use super::companions::Deed;
use super::callback::{After, Arg, Callback, Then};
use super::kernel32::Kernel32;
use super::kernel32::apc::Delivered;
use super::ole32::com::Interface;
mod shelf;
pub use shelf::Shelf;
use super::gui::Gui;
use super::{Answered, Env, Pending, Reply, TlsReason, Windows, state};
use crate::end::End;
use crate::svc::files::FileKey;
use super::handles::SocketKey;
mod requests;
pub use requests::{Requests, Finished, Reads, called, enter};
mod proceed;
pub use proceed::{Continuing, Continues, Proceed, Resume, then, call, call_single, call_method};
mod hooks;
pub use hooks::{Maker, Class, Aggregation, Waits, Departure, Departing, Kernel32Steps, Hooks};

/// 葉の DLL と画面の DLL の状態を持つもの (実行を組み立てる側)。
pub trait Leaves {
    /// 葉の DLL の状態と、画面の DLL の状態を同時に借りる。
    fn split(&mut self) -> (&mut dyn Lender, &mut dyn Gui);

    /// 画面の DLL の状態を読む。
    fn gui(&self) -> &dyn Gui;

    /// 実行に入れる葉の DLL。
    fn shelf(&self) -> Shelf;

    /// このビルドの識別: 実行結果に効きうる全てのソースの SHA-256 (16 進)。記録が名乗る (`sake_trace::runtime`)。
    fn build(&self) -> &'static str;
}

/// 止まっているスレッドを起こす待機の物。
#[derive(Clone, Copy, Debug)]
pub struct Bell {
    /// 物を持つプロセス。
    pub process: ProcessId,
    /// 鳴らす物。
    pub object: ObjectId,
}

/// 葉の DLL の状態を貸すもの。
pub trait Lender {
    /// プロセス `process` の葉の DLL `dll` の状態。葉の DLL でなければ `None`。
    fn lend(&mut self, process: ProcessId, dll: Dll) -> Option<&mut dyn Any>;

    /// [`Lender::lend`] と同じだが、プロセスの状態がまだ無ければ作らずに `None`。終わりの片付けが使う (使わなかった DLL の状態は、
    /// 返すものが無いのに大きな確保になる)。
    fn lend_kept(&mut self, process: ProcessId, dll: Dll) -> Option<&mut dyn Any>;

    /// プロセス `process` の二つの葉の DLL の状態を同時に。どちらかが葉の DLL でないか、同じ DLL なら `None`。
    fn lend_two(&mut self, process: ProcessId, dlls: (Dll, Dll)) -> Option<(&mut dyn Any, &mut dyn Any)>;

    /// 終わったプロセス `process` の、プロセスごとの状態を捨てる。そのソケットが閉じて鳴らす鈴を返す。
    fn forget(&mut self, process: ProcessId) -> Vec<Bell>;

    /// プロセス `process` が、ソケット `socket` の最後のハンドルを閉じた。鳴らす鈴を返す。
    fn socket_dropped(&mut self, process: ProcessId, socket: SocketKey) -> Vec<Bell>;
}

/// 借りたものも、同じものを貸す。実行を作る crate は、葉の DLL の型を知らずに `&mut dyn Leaves` で実行を作れる。
impl Leaves for &mut (dyn Leaves + '_) {
    fn split(&mut self) -> (&mut dyn Lender, &mut dyn Gui) {
        (**self).split()
    }

    fn gui(&self) -> &dyn Gui {
        (**self).gui()
    }

    fn shelf(&self) -> Shelf {
        (**self).shelf()
    }

    fn build(&self) -> &'static str {
        (**self).build()
    }
}

/// 処理の関数を呼ぶ間、組み立てる側から借りている、葉の DLL の状態と画面の DLL の状態。
pub struct Loans<'a> {
    /// 葉の DLL の状態。
    leaves: &'a mut dyn Lender,
    /// 画面の DLL の状態。
    gui: &'a mut dyn Gui,
}

impl<'a> Loans<'a> {
    /// `leaves` から借りる。
    pub fn new(leaves: &'a mut dyn Leaves) -> Self {
        let (leaves, gui) = leaves.split();
        Loans { leaves, gui }
    }

    /// 葉の DLL の状態を貸すものと、画面の DLL の状態。
    pub fn both(&mut self) -> (&mut dyn Lender, &mut dyn Gui) {
        (self.leaves, self.gui)
    }

    /// プロセス `process` の葉の DLL `dll` の状態が作られていれば借りる ([`Lender::lend_kept`])。
    pub fn kept<S: 'static>(&mut self, process: ProcessId, dll: Dll) -> Option<&mut S> {
        self.leaves.lend_kept(process, dll)?.downcast_mut::<S>()
    }

    /// 画面の DLL の状態。
    pub fn gui(&mut self) -> &mut dyn Gui {
        self.gui
    }

    /// 終わったプロセス `process` の、プロセスごとの状態を捨てる。
    pub(in crate::win) fn forget(&mut self, process: ProcessId) -> Vec<Bell> {
        let bells = self.leaves.forget(process);
        self.gui.forget(process);
        bells
    }

    /// プロセス `process` が、ソケット `socket` の最後のハンドルを閉じた。
    pub(in crate::win) fn socket_dropped(&mut self, process: ProcessId, socket: SocketKey) -> Vec<Bell> {
        self.leaves.socket_dropped(process, socket)
    }
}

/// 葉の DLL 一つ。
#[derive(Debug)]
pub struct Leaf {
    /// どの DLL か。
    pub dll: Dll,
    /// 関数の表の全て。
    pub tables: &'static [&'static [Api]],
    /// export しない入口。DLL が自分でゲストに渡す手続き ([`Ctx::entry_address`])。
    pub entries: &'static [Api],
    /// ファイル全体の読み込みを出す DLL の、読み終えた後。
    pub reads: Option<Reads>,
    /// COM のインターフェイスの全て。
    pub interfaces: &'static [&'static Interface],
    /// CoCreateInstance で作れるクラス。
    pub classes: &'static [Class],
    /// 本体の出来事を受ける関数。
    pub hooks: Hooks,
    /// 呼んだ手続きが戻った後の続きの進め方。
    pub continues: Option<Proceed>,
}

/// 葉の DLL `$dll` を定める: 処理の関数が状態 `$state` を借りられるようにして、関数の表 `TABLES` を持つ [`Leaf`] を `LEAF` に置く。
///
/// 状態を書かないのは、他の葉の DLL の状態で動く DLL。`continues` は呼んだ手続きの続きの型 ([`Continues`])、`over` は処理の関数が一緒に借りる下の画面の DLL の状態 ([`Ctx::on`])、`beside` は一緒に借りる隣の葉の DLL ([`Ctx::beside`])、`settles` は処理の関数が
/// 戻った後の後始末、`entries` は export しない入口、`reads` はファイル全体の読み込みの続き、`interfaces` は COM のインターフェイスの全て、`classes` は CoCreateInstance で作れるクラス ([`Class`])、`hooks` は本体の出来事を受ける
/// 関数 ([`Hooks`])。
///
/// `TABLES` は長さの無い切れ端で書く。長さを書いた配列は通らないので、別々の変更で一行ずつ足しても、長さの行はぶつからない。
///
/// ```
/// static TABLES: &[&[sake::win::api::Api]] = &[];
/// sake::win::leaf::leaf!(Shlwapi);
/// ```
///
/// ```compile_fail,E0308
/// static TABLES: [&[sake::win::api::Api]; 0] = [];
/// sake::win::leaf::leaf!(Shlwapi);
/// ```
#[macro_export]
macro_rules! leaf {
    ($dll:ident $(, interfaces $interfaces:expr)? $(, classes $classes:expr)? $(, hooks $hooks:expr)?) => {
        /// 実行に入れる葉の DLL。
        pub static LEAF: $crate::win::leaf::Leaf = $crate::win::leaf::Leaf { dll: $crate::win::api::Dll::$dll, tables: TABLES, entries: &[], reads: None, interfaces: $crate::win::leaf::leaf!(@interfaces $($interfaces)?), classes: $crate::win::leaf::leaf!(@classes $($classes)?), hooks: $crate::win::leaf::leaf!(@hooks $($hooks)?), continues: None };
    };
    ($dll:ident, $state:ident $(, continues $next:ty)? $(, over $under:ident)? $(, beside $side:ident)? $(, settles $settle:expr)? $(, entries $entries:expr)? $(, reads $reads:expr)? $(, interfaces $interfaces:expr)? $(, classes $classes:expr)? $(, hooks $hooks:expr)?) => {
        /// 実行に入れる葉の DLL。
        pub static LEAF: $crate::win::leaf::Leaf = $crate::win::leaf::Leaf {
            dll: $crate::win::api::Dll::$dll,
            tables: TABLES,
            entries: $crate::win::leaf::leaf!(@entries $($entries)?),
            reads: $crate::win::leaf::leaf!(@reads $($reads)?),
            interfaces: $crate::win::leaf::leaf!(@interfaces $($interfaces)?),
            classes: $crate::win::leaf::leaf!(@classes $($classes)?),
            hooks: $crate::win::leaf::leaf!(@hooks $($hooks)?),
            continues: $crate::win::leaf::leaf!(@continues $state $(, $next)?),
        };

        $(impl $crate::win::leaf::Continuing for $state {
            const DLL: $crate::win::api::Dll = $crate::win::api::Dll::$dll;

            type Next = $next;
        })?

        /// 葉の DLL の状態。
        pub type State = $state;

        impl $crate::win::ctx::DllState for $state {
            type Lent = $state;

            type Side = $crate::win::leaf::leaf!(@side $($side)?);

            type Under = $crate::win::leaf::leaf!(@side $($under)?);

            $(const SETTLE: Option<$crate::win::ctx::Settle<Self>> = Some($settle);)?

            fn lend<'l>(loans: &'l mut $crate::win::leaf::Loans<'_>, process: kome::ProcessId) -> Option<$crate::win::ctx::Borrowed<'l, Self>> {
                let (leaves, gui) = loans.both();
                let (own, side) = $crate::win::leaf::leaf!(@lend leaves, process, $dll, $state $(, $side)?);
                Some((own, side, <Self::Under as $crate::win::gui::Beneath>::lend(gui, process)?))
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
        ($loans.lend($process, $crate::win::api::Dll::$dll)?.downcast_mut::<$state>()?, &mut [])
    };
    (@lend $loans:ident, $process:ident, $dll:ident, $state:ident, $side:ident) => {{
        let (own, side) = $loans.lend_two($process, ($crate::win::api::Dll::$dll, $crate::win::api::Dll::$side))?;
        (own.downcast_mut::<$state>()?, side.downcast_mut::<$side>()?)
    }};
    (@entries) => { &[] };
    (@entries $entries:expr) => { $entries };
    (@interfaces) => { &[] };
    (@interfaces $interfaces:expr) => { $interfaces };
    (@classes) => { &[] };
    (@classes $classes:expr) => { $classes };
    (@hooks) => { $crate::win::leaf::Hooks::NONE };
    (@hooks $hooks:expr) => { $hooks };
    (@continues $state:ident) => { None };
    (@continues $state:ident, $next:ty) => { Some($crate::win::leaf::Proceed::of::<$state>()) };
    (@reads) => { None };
    (@reads $reads:expr) => { Some($reads) };
}
pub use leaf;
