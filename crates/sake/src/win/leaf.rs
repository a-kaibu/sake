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
use sake_num::{Absent, OrAbsent as _};
use sake_save::{Input, LoadError, Save, Writer};
use sake_save::shape::{Shape, Shapes};

use super::api::{Widths, Api, At, Call, Dll, Form, ORDINALS};
use super::ctx::{Ctx, DllState};
use super::companions::Deed;
use super::callback::{After, Arg, Callback, Then};
use super::kernel32::Kernel32;
use super::kernel32::apc::Delivered;
use super::kernel32::copyex::Job;
use super::ole32::com::Interface;
use super::ole32::{Ole32, classobj, errinfo, marshal};
use super::exports::{Exported, by_ordinal};
use super::gui::Gui;
use super::win16::Steps16;
use super::{Answered, Env, Pending, Reply, TlsReason, Whole, Windows, state};
use crate::end::End;
use crate::pe::Symbol;
use crate::svc::files::FileKey;
use super::handles::SocketKey;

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

/// CoCreateInstance の作り手の関数: 呼んだ位置と API の名前と IID から、新しい物の `iid` のポインタを作る。物が答えない IID なら `None` (物は残らない)。
type Make = fn(&mut Loans<'_>, (&mut Windows, &mut Env<'_>), At, &'static str, [u8; 16]) -> Result<Option<u32>, End>;

/// CoCreateInstance の作り手。関数を、切れ端への参照と同じ構造体 ([`Class`]) に直に置くと Flux が止まるので、包む。
#[derive(Clone, Copy, Debug)]
pub struct Maker(pub Make);

/// 葉の DLL がサーバのクラス。
#[derive(Debug)]
pub struct Class {
    /// クラスを指す CLSID の全て。
    pub ids: &'static [[u8; 16]],
    /// サーバの DLL を載せる動作。
    pub deed: Deed,
    /// 外側のオブジェクトを渡したときの扱い。
    pub aggregation: Aggregation,
    /// 作り手。
    pub make: Maker,
}

/// クラスの集約の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aggregation {
    /// CLASS_E_NOAGGREGATION で断る。
    Refused,
    /// 外側を見ずに、集約しない物を作る。
    Ignored,
    /// 測っていない。
    Unmeasured,
}

/// 裏のスレッドの一回分。自分のスレッドでなければ `None`。
type Serve = fn(&mut Loans<'_>, (&mut Windows, &mut Env<'_>), ThreadId) -> Result<Option<Reply>, End>;

/// 終わったスレッドの物を返す。
type ThreadEnded = fn(&mut Loans<'_>, (&mut Windows, &mut Env<'_>), ThreadId) -> Result<(), End>;

/// 音の出力装置ごとの、止まった回数。
type Starved = fn(&mut Loans<'_>, ProcessId) -> Vec<(u32, u64)>;

/// 解け方を受けて、止めた関数の処理を続ける。
type Woken = fn(&mut Loans<'_>, (&mut Windows, &mut Env<'_>), At, WaitOutcome) -> Result<Reply, End>;

/// [`super::Pending::Leaf`] で止めたスレッドの続き。
#[derive(Clone, Copy, Debug)]
pub struct Waits {
    /// 待ちが解けた。関数の処理を続ける。
    pub woken: Woken,
    /// 待っていたスレッドが終わった待ちを忘れる。
    pub forget: fn(&mut Loans<'_>, &mut Windows, ThreadId) -> Result<(), End>,
}

/// 終わるプロセスの、葉の DLL の片付けの後の続き: DLL への次の知らせと、終了コード。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Departure {
    /// 次の知らせの番号。
    #[save(1)]
    next: u32,
    /// プロセスの終了コード。
    #[save(2)]
    code: u32,
}

impl Departure {
    /// `next` 番目の知らせから続け、`code` で終わる。
    pub(in crate::win) const fn new(next: u32, code: u32) -> Self {
        Departure { next, code }
    }

    /// 片付けを終えたので、残りの知らせを続けて、プロセスを終える。
    ///
    /// # 契約
    /// - 拒む: 知らせる関数を読めないか、プロセスを終えられなければ `End`
    /// - 後: 次の知らせから続ける @test(sake::guests acmuser::the_default_host_matches_windows)
    pub fn resume<D: DllState>(self, ctx: &mut Ctx<'_, '_, D>) -> Result<Reply, End> {
        let thread = ctx.thread();
        let (win, env) = ctx.whole();
        win.notify_on(env, thread, (TlsReason::ProcessDetach, self.next, After::Exit(self.code)))
    }
}

/// 終わるプロセスの片付けを始める関数。
type Leave = fn(&mut Loans<'_>, (&mut Windows, &mut Env<'_>), At, Departure) -> Result<Reply, End>;

/// 終わるプロセスで、ゲストの手続きを呼んで片付ける葉の DLL の関数。
#[derive(Clone, Copy, Debug)]
pub struct Departing {
    /// 片付けるものが残っているか。
    pub keeps: fn(&mut Loans<'_>, ProcessId) -> Result<bool, End>,
    /// 片付けを始める。終えたら [`Departure::resume`] で続ける (そのとき、片付けるものは残っていない)。
    pub leave: Leave,
}

/// kernel32 の、待ちか読み書きか手続きが終わった後の続き。待ちを起こした関数と同じ crate にある。
#[derive(Clone, Copy, Debug)]
pub struct Kernel32Steps {
    /// kernel32 の関数の待ちが解けた。
    pub waited: fn(&mut Ctx<'_, '_, Kernel32>, Pending, WaitOutcome) -> Result<Reply, End>,
    /// ファイル全体の読み込みが終わった。待っていた関数の答えを決める。
    pub read: fn(&mut Ctx<'_, '_, Kernel32>, Whole, Finished<'_>) -> Result<Answered, End>,
    /// ファイル全体の読み込みの待ちが解けた。まだすることがあれば、その答え。
    pub reread: fn(&mut Ctx<'_, '_, Kernel32>, Whole, IoId) -> Result<Option<Reply>, End>,
    /// 待たせずに出した読み書きが終わった。
    pub overlapped: fn(&mut Ctx<'_, '_, Kernel32>, IoId, IoOutcome, &[u8]) -> Result<(), End>,
    /// 積まれた手続きが戻った。
    pub delivered: fn(&mut Ctx<'_, '_, Kernel32>, Delivered) -> Result<Reply, End>,
    /// CopyFileEx の進み具合の手続きが戻った。
    pub copied: fn(&mut Ctx<'_, '_, Kernel32>, Job, u32) -> Result<Reply, End>,
}

/// 本体の出来事を受ける、葉の DLL の関数。受けないものは `None`。
#[derive(Debug)]
pub struct Hooks {
    /// プロセスの最後の CoUninitialize の後。
    pub apartments_ended: Option<fn(&mut Loans<'_>, (&mut Windows, &mut Env<'_>), At) -> Result<(), End>>,
    /// 音の裏のスレッドが、始まるか待ちが解けた ([`Windows::wave_service_gate`] から始めたスレッド)。
    pub serve: Option<Serve>,
    /// 動いているプロセスのスレッドが終わった。
    pub thread_ended: Option<ThreadEnded>,
    /// プロセスが自分 (表の DLL) を放した。読み込んでいる間だけ続く状態を捨てる。
    pub unloaded: Option<fn(&mut Loans<'_>, ProcessId) -> Result<(), End>>,
    /// 開いている音の出力装置ごとの、止まった回数 (装置のハンドル、回数)。
    pub starved: Option<Starved>,
    /// 実行かプロセスが終わるので、ホストの資源を返す。
    pub release_host: Option<fn(&mut Loans<'_>, ProcessId, &mut Env<'_>)>,
    /// 止めたスレッドの続き。
    pub waits: Option<Waits>,
    /// 終わるプロセスの片付け (ゲストの DLL への知らせの後)。
    pub departing: Option<Departing>,
    /// ole32 の呼んだオブジェクトの関数の戻り。
    pub ole: Option<OleSteps>,
    /// kernel32 の続き。
    pub kernel32: Option<Kernel32Steps>,
}

impl Hooks {
    /// 何も受けない。
    pub const NONE: Hooks = Hooks { apartments_ended: None, serve: None, thread_ended: None, unloaded: None, starved: None, release_host: None, waits: None, departing: None, ole: None, kernel32: None };
}

/// ole32 の呼んだオブジェクトの関数が戻った後の続き。
#[derive(Clone, Copy, Debug)]
pub struct OleSteps {
    /// SetErrorInfo・GetErrorInfo の続き。
    pub error_info: fn(&mut Ctx<'_, '_, Ole32>, errinfo::Step, u32) -> Result<Reply, End>,
    /// クラスのオブジェクトの続き。
    pub class_object: fn(&mut Ctx<'_, '_, Ole32>, classobj::Step, u32, &[Vec<u8>]) -> Result<Reply, End>,
    /// インターフェイスの受け渡しの続き。
    pub marshal: fn(&mut Ctx<'_, '_, Ole32>, marshal::Step, u32, &[Vec<u8>]) -> Result<Reply, End>,
}

/// 本体の処理の関数が葉の DLL に頼む口。頼めるのは、葉の DLL が定め ([`Leaf`]) に載せたことだけで、状態には触れられない。
pub struct Requests<'a, 'l>(&'a mut Loans<'l>);

impl<'a, 'l> Requests<'a, 'l> {
    /// `loans` の葉の DLL に頼む口。
    pub(in crate::win) const fn new(loans: &'a mut Loans<'l>) -> Self {
        Requests(loans)
    }

    /// クラス `class` の新しい物の、`iid` のポインタ。
    ///
    /// # 契約
    /// - 拒む: 物が答えない IID なら `None`。作り手の失敗は `End`
    /// - 後: [`Class::make`] の答え @test(sake::guests comdsound::the_default_host_matches_windows) @test(sake::guests wicfactory::the_default_host_matches_windows)
    pub fn make<D: DllState>(&mut self, ctx: &mut Ctx<'_, '_, D>, class: &Class, (api, iid): (&'static str, [u8; 16])) -> Result<Option<u32>, End> {
        let at = ctx.at();
        (class.make.0)(self.0, ctx.whole(), at, api, iid)
    }

    /// プロセスの最後の CoUninitialize を、受ける葉の DLL の全てに知らせる。
    ///
    /// # 契約
    /// - 後: 受ける DLL の [`Hooks::apartments_ended`] を一度ずつ呼ぶ @test(sake::guests wicthread::the_default_host_matches_windows)
    pub fn apartments_ended<D: DllState>(&mut self, ctx: &mut Ctx<'_, '_, D>) -> Result<(), End> {
        let at = ctx.at();
        for ended in ctx.core().leaves.hooks().filter_map(|hooks| hooks.apartments_ended) {
            ended(self.0, ctx.whole(), at)?;
        }
        Ok(())
    }

    /// 葉の DLL `dll` の export しない入口 `name` を、引数の語 `args` で呼ぶ ([`Leaf::entries`])。Windows で、本体の DLL が呼び出しの間だけ
    /// 読み込んで仕事を任せる関数に使う。
    ///
    /// # 契約
    /// - 拒む: 実行に入れた葉の DLL の入口でなければ `End`。入口の失敗は `End`
    /// - 後: 入口の答え @test(sake::guests pixfmt::the_default_host_matches_windows)
    pub fn entry<D: DllState>(&mut self, ctx: &mut Ctx<'_, '_, D>, (dll, name): (Dll, &str), args: &[u32]) -> Result<Reply, End> {
        let spec = ctx.core().leaves.entry(dll, name).ok_or(state("求めた入口が葉の DLL に無い"))?;
        let At { thread, eip } = ctx.at();
        let (win, env) = ctx.whole();
        (spec.call.0)(self.0, win, env, &Call { thread, eip, args, name: spec.name, form: Form::Stdcall })
    }

    /// プロセスが表の DLL `stem` を放したことを、その葉の DLL に知らせる。
    ///
    /// # 契約
    /// - 後: 受ける葉の DLL なら [`Hooks::unloaded`] を一度呼ぶ。他は何も変えない @test(sake::guests pixopen::the_default_host_matches_windows)
    pub fn unloaded<D: DllState>(&mut self, ctx: &Ctx<'_, '_, D>, stem: &str) -> Result<(), End> {
        match Dll::named(stem).and_then(|dll| ctx.core().leaves.get(dll)).and_then(|leaf| leaf.hooks.unloaded) {
            Some(unloaded) => unloaded(self.0, ctx.process()),
            None => Ok(()),
        }
    }

    /// ExitProcess ([`Windows::exit_process`])。
    pub(in crate::win) fn exit_process(self, (win, env): (&mut Windows, &mut Env<'_>), thread: ThreadId, code: u32) -> Result<Reply, End> {
        win.exit_process(self.0, env, thread, code)
    }

    /// ExitThread ([`Windows::end_thread`])。
    pub(in crate::win) fn end_thread(self, (win, env): (&mut Windows, &mut Env<'_>), thread: ThreadId, code: u32) -> Result<Reply, End> {
        win.end_thread(self.0, env, thread, code)
    }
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

/// 待ちが解けた後の続き。`None` なら [`Reads::settled`] の決めた答えを返す。
type Resumed = fn(&mut Loans<'_>, (&mut Windows, &mut Env<'_>), At, IoId) -> Result<Option<Reply>, End>;

/// [`super::Whole::Leaf`] で出した読み込みの続き。
#[derive(Clone, Copy, Debug)]
pub struct Reads {
    /// 読み終えた後の答えを決める。
    pub settled: Settled,
    /// 待ちが解けた後も処理を続ける DLL の続き。
    pub resumed: Option<Resumed>,
    /// 待っていたスレッドが終わった読み込みを忘れる。
    pub forget: fn(&mut Loans<'_>, &mut Windows, IoId) -> Result<(), End>,
}

/// 実行に入れた葉の DLL の一覧。
#[derive(Clone, Copy, Debug)]
pub struct Shelf(&'static [&'static Leaf], Option<Steps16>);

impl Shelf {
    /// 葉の DLL を一つも入れない一覧 (本体の DLL だけ)。
    pub const BASE: Shelf = Shelf(&[], None);

    /// 葉の DLL `leaves` と、16 ビットのプログラムの関数 `sixteen` の一覧。
    #[must_use]
    pub const fn new(leaves: &'static [&'static Leaf], sixteen: Steps16) -> Shelf {
        Shelf(leaves, Some(sixteen))
    }

    /// 16 ビットのプログラムの関数。
    pub(in crate::win) const fn sixteen(self) -> Option<Steps16> {
        self.1
    }

    /// 葉の DLL `dll`。
    pub(in crate::win) fn get(self, dll: Dll) -> Option<&'static Leaf> {
        self.0.iter().copied().find(|leaf| leaf.dll == dll)
    }

    /// 葉の DLL の、本体の出来事を受ける関数。
    pub(in crate::win) fn hooks(self) -> impl Iterator<Item = &'static Hooks> {
        self.0.iter().map(|leaf| &leaf.hooks)
    }

    /// CLSID `id` の、葉の DLL がサーバのクラス。
    ///
    /// # 契約
    /// - 拒む: どの葉の DLL のクラスでもなければ `None`
    /// - 後: `id` を [`Class::ids`] に持つクラス @test(sake::guests comdsound::the_default_host_matches_windows) @test(sake::guests wicfactory::the_default_host_matches_windows)
    #[must_use]
    pub fn class(self, id: &[u8; 16]) -> Option<&'static Class> {
        self.0.iter().flat_map(|leaf| leaf.classes).find(|class| class.ids.contains(id))
    }

    /// `dll` の関数の表。土台の表と、`dll` の葉の全ての表。実行に入れていない葉の DLL なら葉の表は無い。
    fn tables(self, dll: Dll) -> Vec<&'static [&'static [Api]]> {
        let mut all = Vec::new();
        all.push(dll.within().absent(Absent::Declined, &[]));
        for leaf in self.0 {
            if leaf.dll == dll {
                all.push(leaf.tables);
            }
        }
        all
    }

    /// `dll` の関数の全て。土台の表と、葉の表の両方。実行に入れていない葉の DLL なら空。
    #[must_use]
    pub fn apis(self, dll: Dll) -> Vec<&'static Api> {
        let mut all = Vec::new();
        for tables in self.tables(dll) {
            for table in tables {
                all.extend(table.iter());
            }
        }
        all
    }

    /// `dll` のインターフェイスの全て。実行に入れていない葉の DLL なら空。
    #[must_use]
    pub fn interfaces(self, dll: Dll) -> &'static [&'static Interface] {
        self.get(dll).map(|leaf| leaf.interfaces).absent(Absent::NotFound, &[])
    }

    /// `dll` の、名前 `name` のインターフェイス。
    ///
    /// # 契約
    /// - 拒む: `dll` の一覧に無ければ `None`
    /// - 後: `dll` の一覧にある、その名前のインターフェイス @test(every_interface_is_found_where_the_lists_put_it)
    #[must_use]
    pub fn interface(self, dll: Dll, name: &str) -> Option<&'static Interface> {
        self.interfaces(dll).iter().copied().find(|interface| interface.name == name)
    }

    /// `dll` の表の、名前 `name` の行。どの幅の関数の行も引く (保存した行を読み戻すのに使う)。
    ///
    /// # 契約
    /// - 拒む: `dll` の表に無ければ `None`
    /// - 後: `dll` の表にある、その名前の行 @test(every_api_is_found_where_the_tables_put_it)
    #[must_use]
    pub fn row(self, dll: Dll, name: &str) -> Option<&'static Api> {
        for tables in self.tables(dll) {
            for table in tables {
                if let Some(found) = table.iter().find(|spec| spec.name == name) {
                    return Some(found);
                }
            }
        }
        None
    }

    /// 32 ビットのプログラムが引く、`dll` の名前 `name` の関数。
    ///
    /// # 契約
    /// - 拒む: `dll` の表に無いか、x64 の DLL だけの関数なら `None`
    /// - 後: `dll` の表にある、その名前の関数 @test(every_api_is_found_where_the_tables_put_it)
    #[must_use]
    pub fn find(self, dll: Dll, name: &str) -> Option<&'static Api> {
        self.row(dll, name).filter(|api| api.widths != Widths::Wide)
    }

    /// x64 のプログラムが直に呼べる、`dll` の名前 `name` の関数。
    ///
    /// # 契約
    /// - 拒む: `dll` の表に無いか、幅を広げる表を通して呼ぶ関数なら `None`
    /// - 後: `dll` の表にある、その名前の関数 @test(every_api_is_found_where_the_tables_put_it)
    #[must_use]
    pub fn find_wide(self, dll: Dll, name: &str) -> Option<&'static Api> {
        self.row(dll, name).filter(|api| api.widths != Widths::Narrow)
    }

    /// 葉の DLL `dll` の export しない入口の全て。
    #[must_use]
    pub fn entries(self, dll: Dll) -> &'static [Api] {
        self.get(dll).map(|leaf| leaf.entries).absent(Absent::NotFound, &[])
    }

    /// 葉の DLL `dll` の、名前 `name` の export しない入口。ゲストが名前で引く [`Shelf::find`] からは見えない。
    ///
    /// # 契約
    /// - 拒む: `dll` の入口に無ければ `None`
    /// - 後: `dll` の、その名前の入口 @test(entries_are_not_exports)
    #[must_use]
    pub fn entry(self, dll: Dll, name: &str) -> Option<&'static Api> {
        self.entries(dll).iter().find(|spec| spec.name == name)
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

/// 自分の DLL の表 `tables` の、呼ばれた関数 `name` の行。続きの状態は、断るときに名乗る関数を、この行で覚える (保存は行の名前で書く)。
///
/// # 契約
/// - 拒む: 表に無ければ内部の不変条件の違反
/// - 後: その名前の行
pub fn called(tables: &'static [&'static [Api]], name: &str) -> Result<&'static Api, End> {
    tables.iter().find_map(|apis| apis.iter().find(|spec| spec.name == name)).ok_or(state("呼ばれた関数の行が無い"))
}

/// 状態ではなく実行に入れるものなので、何も書かない。読む側が渡した一覧 ([`sake_save::read_with`]) になる。
impl Save for Shelf {
    fn save(&self, _: &mut Writer) {}

    fn load(input: Input<'_>) -> Result<Shelf, LoadError> {
        <()>::load(input)?;
        input.tables::<Shelf>().copied()
    }

    fn shape(shapes: &Shapes) -> Shape {
        <()>::shape(shapes)
    }
}

/// DLL と名前で書く (export しない入口も)。読む側の一覧に無い関数は、この版が知らない関数。
impl Save for &'static Api {
    fn save(&self, out: &mut Writer) {
        (self.module, String::from(self.name)).save(out);
    }

    fn load(input: Input<'_>) -> Result<&'static Api, LoadError> {
        let (dll, name) = <(Dll, String)>::load(input)?;
        let shelf = input.tables::<Shelf>()?;
        shelf.row(dll, &name).or_else(|| shelf.entry(dll, &name)).ok_or(LoadError::Newer)
    }

    fn shape(shapes: &Shapes) -> Shape {
        <(Dll, String)>::shape(shapes)
    }
}

/// DLL と名前で書く。
impl Save for &'static Interface {
    fn save(&self, out: &mut Writer) {
        (self.module, String::from(self.name)).save(out);
    }

    fn load(input: Input<'_>) -> Result<&'static Interface, LoadError> {
        let (dll, name) = <(Dll, String)>::load(input)?;
        input.tables::<Shelf>()?.interface(dll, &name).ok_or(LoadError::Newer)
    }

    fn shape(shapes: &Shapes) -> Shape {
        <(Dll, String)>::shape(shapes)
    }
}

/// 葉の DLL `D` の処理の文脈を、`loans` の状態を借りて作る。
pub fn enter<'w, 'e, D: DllState>(loans: &'w mut Loans<'_>, (win, env): (&'w mut Windows, &'w mut Env<'e>), at: At) -> Result<Ctx<'w, 'e, D>, End> {
    let lent = D::lend(loans, win.core.process).ok_or(state("状態を渡されていない葉の DLL"))?;
    Ok(Ctx::lent(win, lent, env, at))
}

/// 手続きを呼んで、その答えで次にすることを決める葉の DLL。[`leaf!`] に `continues` で続きの型を書くと、この trait が付き、[`Continues`] を書かないと
/// コンパイルできない。
pub trait Continuing {
    /// 自分の DLL。
    const DLL: Dll;

    /// 手続きが戻った後の続き。呼び出しの記録 ([`Then`]) に、書いた形で入れて待つ。
    type Next: Save;
}

/// DLL `D` の、書いた続きの形。
#[must_use]
pub fn next_shape<D: Continuing>(shapes: &Shapes) -> Option<Shape> {
    Some(D::Next::shape(shapes))
}

/// 続きの進め方。
pub trait Continues: DllState + Continuing {
    /// 手続きが `result` で戻った後の続き `next`。`contents` は渡した中身を読み戻したもの。
    fn returned(ctx: &mut Ctx<'_, '_, Self>, next: Self::Next, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End>;
}

/// 書いた続きと、手続きの結果と読み戻した中身から、続きを進める関数。
type Continue = fn(&mut Loans<'_>, (&mut Windows, &mut Env<'_>), At, &[u8], (u32, &[Vec<u8>])) -> Result<Reply, End>;

/// [`Continue`]。切れ端への参照と同じ構造体 ([`Leaf`]) に直に置くと Flux が止まるので、包む。
#[derive(Clone, Copy, Debug)]
pub struct Proceed(Continue);

impl Proceed {
    /// DLL `D` の続きの進め方。
    #[must_use]
    pub const fn of<D: Continues>() -> Proceed {
        Proceed(proceed::<D>)
    }
}

/// 葉の DLL の続き。どの DLL のものかと、書いた続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Resume {
    #[save(1)]
    dll: Dll,
    #[save(2)]
    next: Vec<u8>,
}

impl Resume {
    /// 手続きが `returned` (結果と、読み戻した中身) で戻った後へ進む。
    pub(in crate::win) fn run(&self, loans: &mut Loans<'_>, (win, env): (&mut Windows, &mut Env<'_>), at: At, returned: (u32, &[Vec<u8>])) -> Result<Reply, End> {
        let proceed = win.core.leaves.get(self.dll).and_then(|leaf| leaf.continues).ok_or(state("続きを持たない DLL"))?;
        (proceed.0)(loans, (win, env), at, &self.next, returned)
    }
}

/// DLL `D` の、書いた続き `next` を進める。
fn proceed<D: Continues>(loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), at: At, next: &[u8], (result, contents): (u32, &[Vec<u8>])) -> Result<Reply, End> {
    let next = sake_save::read(next).map_err(|_| state("読めない続き"))?;
    D::returned(&mut enter::<D>(loans, process, at)?, next, result, contents)
}

/// 手続きが戻ったら、DLL `D` の `next` を続ける ([`Continues::returned`])。
#[must_use]
pub fn then<D: Continues>(next: &D::Next) -> Then {
    Then::Leaf(Resume { dll: D::DLL, next: sake_save::write(next) })
}

/// 手続き `target` を引数 `args` で呼び、戻ったら `next` を続ける ([`Continues::returned`])。
pub fn call<D: Continues>(_: &mut Ctx<'_, '_, D>, target: u32, args: Vec<Arg>, next: &D::Next) -> Reply {
    Reply::Call(Callback { target, args, then: then::<D>(next) })
}

/// ゲストのオブジェクト `object` の `slot` 番目の、float を返す方法を `object` だけを引数にして呼び、戻ったら返した単精度のビットを結果にして `next` を続ける。
///
/// # 契約
/// - 拒む: 方法の番地を読めなければ access violation
/// - 後: ST(0) を取り出して [`Continues::returned`] の結果にする呼び出し @test(sake::guests d2dparams::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
pub fn call_single<D: Continues>(ctx: &mut Ctx<'_, '_, D>, object: ComObject, slot: u32, next: &D::Next) -> Result<Reply, End> {
    let target = match ctx.method_at(object, slot)? {
        Ok(target) => target,
        Err(reply) => return Ok(reply),
    };
    Ok(Reply::Call(Callback { target, args: vec![Arg::Value(object.0)], then: Then::LeafSingle(Resume { dll: D::DLL, next: sake_save::write(next) }) }))
}

/// ゲストのオブジェクト `object` の、仮想関数の表の `slot` 番目の方法を `object` と `rest` を引数にして呼び、戻ったら `next` を続ける。
///
/// # 契約
/// - 拒む: 方法の番地を読めなければ access violation
/// - 後: `object` を最初の引数にした [`call`] @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
pub fn call_method<D: Continues>(ctx: &mut Ctx<'_, '_, D>, object: ComObject, slot: u32, rest: Vec<Arg>, next: &D::Next) -> Result<Reply, End> {
    let target = match ctx.method_at(object, slot)? {
        Ok(target) => target,
        Err(reply) => return Ok(reply),
    };
    let mut args = vec![Arg::Value(object.0)];
    args.extend(rest);
    Ok(call(ctx, target, args, next))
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

        /// 書いた続きの形。
        #[must_use]
        pub fn next_shape(_: &sake_save::shape::Shapes) -> Option<sake_save::shape::Shape> {
            None
        }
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

        /// 書いた続きの形。
        #[must_use]
        pub fn next_shape(shapes: &sake_save::shape::Shapes) -> Option<sake_save::shape::Shape> {
            $crate::win::leaf::leaf!(@next shapes, $state $(, $next)?)
        }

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
    (@next $shapes:ident, $state:ident) => {{
        let _ = $shapes;
        None
    }};
    (@next $shapes:ident, $state:ident, $next:ty) => { $crate::win::leaf::next_shape::<$state>($shapes) };
    (@continues $state:ident) => { None };
    (@continues $state:ident, $next:ty) => { Some($crate::win::leaf::Proceed::of::<$state>()) };
    (@reads) => { None };
    (@reads $reads:expr) => { Some($reads) };
}
pub use leaf;

/// 状態の集まりを、DLL の名前と状態の二つの区切りを並べて書く。保存に無い DLL (後の版で足したもの) は初めの状態にし、
/// 状態を持つのをやめた DLL (`retired`) は読み飛ばす。
#[doc(hidden)]
#[macro_export]
macro_rules! by_name {
    ($states:ident { $($dll:ident = $at:ident;)* } $(retired { $($gone:ident)* })?) => {
        impl sake_save::Save for $states {
            fn save(&self, out: &mut sake_save::Writer) {
                $(
                    out.chunk(|out| sake_save::Save::save(&$crate::win::api::Dll::$dll, out));
                    out.chunk(|out| sake_save::Save::save(&self.$at, out));
                )*
            }

            fn load(mut input: sake_save::Input<'_>) -> Result<$states, sake_save::LoadError> {
                let mut states = $states::default();
                let mut read = sake_ordered::BTreeSet::new();
                while let Some(name) = input.take()? {
                    let dll = <$crate::win::api::Dll as sake_save::Save>::load(name)?;
                    let state = input.take()?.ok_or(sake_save::LoadError::Malformed)?;
                    if !read.insert(dll) {
                        return Err(sake_save::LoadError::Malformed);
                    }
                    match dll {
                        $($crate::win::api::Dll::$dll => states.$at = sake_save::Save::load(state)?,)*
                        $($($crate::win::api::Dll::$gone => {})*)?
                        _ => return Err(sake_save::LoadError::Newer),
                    }
                }
                Ok(states)
            }

            fn shape(shapes: &sake_save::shape::Shapes) -> sake_save::shape::Shape {
                sake_save::shape::Shape::named([$(($crate::win::api::Dll::$dll.name(), shapes.of(|states: &$states| &states.$at)),)*], &[$($($crate::win::api::Dll::$gone.name(),)*)?])
            }
        }
    };
}
pub use by_name;

/// 表の行 `$row` を、モジュールと関数の名前で書く。中身は、読む側の表から `$find` で引き直す。
macro_rules! by_row {
    ($row:ty, $find:path) => {
        impl sake_save::Save for $row {
            fn save(&self, out: &mut sake_save::Writer) {
                sake_save::Save::save(&(String::from(self.module), String::from(self.name)), out);
            }

            fn load(input: sake_save::Input<'_>) -> Result<$row, sake_save::LoadError> {
                let (module, name) = <(String, String) as sake_save::Save>::load(input)?;
                $find(&module, &name).ok_or(sake_save::LoadError::Newer)
            }

            fn shape(shapes: &sake_save::shape::Shapes) -> sake_save::shape::Shape {
                <(String, String) as sake_save::Save>::shape(shapes)
            }
        }
    };
}
pub(in crate::win) use by_row;
