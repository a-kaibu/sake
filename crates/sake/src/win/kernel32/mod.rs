//! kernel32 の関数と、その状態。

pub mod cases;
mod needs;
pub(in crate::win) mod apc;
mod signalwait;
pub(super) mod affinity;
pub mod atoms;
mod badptr;
pub(super) mod calendar;
pub mod child;
mod cancelio;
mod enumres;
pub(super) mod class;
pub mod clock;
pub(super) mod close;
pub mod compare;
pub mod sortkey;
pub(super) mod conio;
pub(super) mod console;
pub mod ctype;
pub(super) mod debug;
pub(super) mod dostime;
pub(super) mod dynamic;
pub(super) mod environ;
pub(super) mod event;
pub(super) mod exception;
pub mod file;
pub(super) mod find;
pub(super) mod findres;
pub mod folders;
pub mod look;
pub mod secured;
pub mod fullpath;
mod duplicate;
pub mod global;
mod hfile;
pub mod heap;
mod identity;
pub(super) mod interlocked;
pub(super) mod library;
mod localeid;
pub mod localename;
mod ordinal;
mod othermem;
pub mod output;
mod dosname;
mod lock;
pub(in crate::win) mod notice;
pub(super) mod lstr;
mod machine;
mod memcounters;
pub mod manifest;
pub mod mapping;
mod relocate;
mod link;
pub mod shellfile;
pub(in crate::win) mod copyex;
pub(in crate::win) mod marks;
mod volume;
pub(super) mod memory;
pub mod memstatus;
pub(super) mod message;
pub mod muldiv;
pub mod names;
pub mod inifile;
pub(super) mod mutex;
pub mod language;
pub(super) mod nls;
pub(super) mod nls_table;
pub(super) mod objects;
pub(super) mod open;
mod openfile;
pub(super) mod dateform;
mod longname;
mod finalpath;
mod named;
pub mod rights;
pub(in crate::win) mod overlapped;
pub(in crate::win) mod ports;
pub mod lookup;
pub mod path;
pub mod resname;
pub(super) mod resupdate;
pub(super) mod pointer;
pub mod priority;
mod threadname;
mod suspend;
mod whom;
mod terminate;
pub(super) mod processor;
pub(super) mod process;
pub(super) mod profile;
pub(super) mod seek;
pub(in crate::win) mod settings;
mod stat;
pub(super) mod tempname;
pub(super) mod semaphore;
pub(in crate::win) mod slots;
pub(in crate::win) mod fiber;
pub(in crate::win) mod fls;
pub mod sync;
pub(super) mod thread;
pub(in crate::win) mod toolhelp;
pub(super) mod threading;
mod times;
pub(in crate::win) mod lockex;
pub(in crate::win) mod park;
pub mod pipe;
pub(super) mod verify;
pub(in crate::win) mod version;
pub mod vm;
pub mod wait;
pub(in crate::win) mod cycles;
pub(in crate::win) mod waitable;
pub(in crate::win) mod notify;
pub(in crate::win) mod waitmany;
mod zone;
pub mod codepage;
pub(super) mod seh;

use sake_save::Save;
use sake_ordered::BTreeMap;

use crate::win::handles::Handle;

/// kernel32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Save)]
pub struct Kernel32 {
    /// 利用者の範囲の確保 (VirtualAlloc の領域、イメージ、スタック、ヒープなど): 先頭から確保へ。
    #[save(1)]
    pub(in crate::win) allocations: BTreeMap<u32, vm::Allocation>,
    /// 確定したページの、kome の権限で表せない印 (実行だけの権限・留めたページ)。
    #[save(2)]
    pub(in crate::win) page_marks: sake_kernel32_core::memory::marks::Marks,
    #[save(3)]
    pub(in crate::win) std_handles: [Handle; 3],
    /// 実行ファイルの manifest の求めるコモンコントロール (初めて問われるまで `None`)。
    #[save(4)]
    pub(in crate::win) common_controls: Option<manifest::CommonControls>,
    /// 並べ方の準備 (CompareStringA の最初の呼び出し)。
    #[save(5)]
    pub(in crate::win) sorting: compare::Sorting,
    /// 現在のディレクトリ (記憶域の根からの道筋。始めは根 `C:\`)。
    #[save(6)]
    pub(in crate::win) current_dir: crate::host::HostPath,
    /// プロセスの、覚えて答えるだけの設定 (エラーモード・優先度の種類)。
    #[save(7)]
    pub(in crate::win) settings: settings::Settings,
    /// ファイルの検索のハンドル。
    #[save(8)]
    pub(in crate::win) finds: find::Finds,
    /// クリティカルセクション: ゲストの構造のアドレスから、所有の状態へ。
    #[save(9)]
    pub(in crate::win) sections: BTreeMap<u32, sync::Section>,
    /// 待たせたセクションの記録の置き場の使い方。
    #[save(10)]
    pub(in crate::win) section_records: sync::Records,
    /// 錠・条件変数・一度だけの初期化で待つスレッドの列。
    #[save(11)]
    pub(in crate::win) parking: park::Parking,
    /// パイプ (システム全体)。
    #[save(12)]
    pub(in crate::win) pipes: pipe::Pipes,
    /// NUL の装置を指す標準入力の位置 (SetFilePointer が動かすだけで、読み書きは見ない)。
    #[save(13)]
    pub(in crate::win) null_position: u64,
    /// ファイルの範囲の錠が外れるのを待つスレッドの列。
    #[save(14)]
    pub(in crate::win) lock_waits: lockex::LockWaits,
    /// イベントと mutex の名前空間とハンドルの数。
    #[save(15)]
    pub(in crate::win) objects: objects::Objects,
    /// mutex。
    #[save(16)]
    pub(in crate::win) mutexes: mutex::Mutexes,
    /// 待機可能タイマ。
    #[save(17)]
    pub(in crate::win) waitables: waitable::Waitables,
    /// WaitForMultipleObjects で待っているスレッドの続き。
    #[save(18)]
    pub(in crate::win) many_waits: BTreeMap<kome::ThreadId, waitmany::ManyWait>,
    /// 完了ポート。
    #[save(19)]
    pub(in crate::win) ports: ports::Ports,
    /// 進んでいる位置を渡す読み書き (kome の要求から)。
    #[save(20)]
    pub(in crate::win) overlaps: BTreeMap<kome::IoId, overlapped::Overlap>,
    /// 写像 (CreateFileMappingA)。
    #[save(21)]
    pub(in crate::win) mappings: mapping::Mappings,
    /// プロセスの一覧の写し (CreateToolhelp32Snapshot)。
    #[save(22)]
    pub(in crate::win) snapshots: toolhelp::Snapshots,
    /// 互換層が関数の表で作る DLL の、読み込みの状態。
    #[save(23)]
    pub(in crate::win) table_modules: dynamic::TableModules,
    /// 途中の、実行中のゲストの DLL の読み込みと解放。
    #[save(24)]
    pub(in crate::win) loader: dynamic::Loader,
    /// `TlsAlloc` の番号。
    #[save(25)]
    pub(in crate::win) slots: sake_kernel32_core::thread::tls::Slots,
    /// `FlsAlloc` の番号とスレッドごとの値。
    #[save(26)]
    pub(in crate::win) fls: fls::Fls,
    /// ファイバー。
    #[save(27)]
    pub(in crate::win) fibers: fiber::Fibers,
    /// FormatMessage が一度引いた、Windows に資源の無い言語。
    #[save(28)]
    pub(in crate::win) missing_languages: message::MissingLanguages,
    /// LocaleNameToLCID が正しいと答えた、番号の無い地域の名前。
    #[save(29)]
    pub(in crate::win) accepted_names: localeid::Accepted,
    /// EnumCalendarInfoA が和暦の元号を読んだ (初めて読む問い合わせは最後のエラーを 0 にする)。
    #[save(30)]
    pub(in crate::win) eras_read: bool,
    /// 時差の決まりを渡した変換が成功した (初めての成功は最後のエラーを 0 にする)。
    #[save(31)]
    pub(in crate::win) zones_used: bool,
    /// GetTimeZoneInformationForYear が最後に読んだ地域の鍵の名前 (同じ地域は読み直さない)。
    #[save(32)]
    pub(in crate::win) last_zone: Option<String>,
    /// 実行ファイルのパスとコマンド行。
    #[save(33)]
    pub(in crate::win) process_text: process::Process,
    /// 受け取るファイルの名前のコードページの種類。
    #[save(34)]
    pub(in crate::win) name_kind: names::NameKind,
    /// 環境変数。
    #[save(35)]
    pub(in crate::win) environment: environ::Environment,
    /// コンソールの制御の知らせと、付いているコンソール。
    #[save(36)]
    pub(in crate::win) console: console::Console,
    /// 全てのプロセスの使うコンソール。
    #[save(37)]
    pub(in crate::win) consoles: console::Consoles,
    /// `SetUnhandledExceptionFilter` で置いた関数 (0 は無し)。
    #[save(38)]
    pub(in crate::win) top_filter: u32,
    /// ベクタ化された例外のハンドラと続ける時のハンドラ。
    #[save(39)]
    pub(in crate::win) vectored: seh::vectored::Vectored,
    /// プロセスのヒープと `HeapCreate` で作ったヒープ。
    #[save(40)]
    pub(in crate::win) heaps: heap::Heaps,
    /// Global と Local のメモリの動かせるブロック。
    #[save(41)]
    pub(in crate::win) globals: global::Globals,
    /// グローバルのアトムの表。
    #[save(42)]
    pub(in crate::win) atoms: atoms::Atoms,
    /// プロセスのアトムの表。
    #[save(43)]
    pub(in crate::win) local_atoms: atoms::Atoms,
    /// 読み込み中の初期化ファイルの問い合わせ (kome の要求から)。
    #[save(44)]
    pub(in crate::win) profile_reads: BTreeMap<kome::IoId, inifile::Query>,
    /// 初期化ファイルを書く続き (kome の要求から)。
    #[save(48, absent = BTreeMap::new())]
    pub(in crate::win) profile_writes: BTreeMap<kome::IoId, inifile::write::Stage>,
    /// 中身を読んでいるファイルの写像 (kome の要求から)。
    #[save(45)]
    pub(in crate::win) section_reads: mapping::SectionReads,
    /// 読み込み中の子の実行ファイル (要求の番号ごと、[`crate::win::Whole::Image`])。
    #[save(46)]
    pub(in crate::win) launches: BTreeMap<kome::IoId, child::Launch>,
    /// スレッドに積まれた手続き (APC)。
    #[save(47, absent = apc::Apcs::default())]
    pub(in crate::win) apcs: apc::Apcs,
    /// SetDefaultDllDirectories が、名前だけの読み込みで実行ファイルと同じ所を探さないと決めたか。
    #[save(49, absent = false)]
    pub(in crate::win) exe_dir_unsearched: bool,
    /// 子として起こされたときの STARTUPINFO の旗と wShowWindow (最初のプロセスは `None`)。
    #[save(50, absent = None)]
    pub(in crate::win) started: Option<process::Started>,
    /// 開いている資源の書き換え (UpdateResource)。
    #[save(51, absent = resupdate::Updates::default())]
    pub(in crate::win) updates: resupdate::Updates,
    /// 外したページから数える、使ったメモリの最大と返した量 ([`memcounters`])。
    #[save(52, absent = sake_kernel32_core::memory::counters::Usage::default())]
    pub(in crate::win) usage: sake_kernel32_core::memory::counters::Usage,
}

impl Default for Kernel32 {
    /// 始めの状態。
    fn default() -> Self {
        Self {
            allocations: BTreeMap::new(),
            page_marks: sake_kernel32_core::memory::marks::Marks::default(),
            common_controls: None,
            std_handles: [Handle(0); 3],
            sorting: compare::Sorting::Unready,
            current_dir: crate::host::HostPath::new(Vec::new()),
            settings: settings::Settings::START,
            finds: find::Finds::default(),
            sections: BTreeMap::new(),
            section_records: sync::Records::default(),
            parking: park::Parking::default(),
            pipes: pipe::Pipes::default(),
            null_position: 0,
            lock_waits: lockex::LockWaits::default(),
            objects: objects::Objects::default(),
            mutexes: mutex::Mutexes::default(),
            waitables: waitable::Waitables::default(),
            many_waits: BTreeMap::new(),
            apcs: apc::Apcs::default(),
            exe_dir_unsearched: false,
            started: None,
            usage: sake_kernel32_core::memory::counters::Usage::default(),
            ports: ports::Ports::default(),
            overlaps: BTreeMap::new(),
            mappings: mapping::Mappings::default(),
            snapshots: toolhelp::Snapshots::default(),
            table_modules: dynamic::resident_modules(),
            loader: dynamic::Loader::default(),
            slots: sake_kernel32_core::thread::tls::Slots::default(),
            fls: fls::Fls::default(),
            fibers: fiber::Fibers::default(),
            missing_languages: message::MissingLanguages::default(),
            accepted_names: localeid::Accepted::default(),
            eras_read: false,
            zones_used: false,
            last_zone: None,
            process_text: process::Process::default(),
            name_kind: names::NameKind::Ansi,
            environment: environ::Environment::default(),
            console: console::Console::default(),
            consoles: console::Consoles::default(),
            top_filter: 0,
            vectored: seh::vectored::Vectored::new(),
            heaps: heap::Heaps::default(),
            globals: global::Globals::default(),
            atoms: atoms::Atoms::default(),
            local_atoms: atoms::Atoms::default(),
            profile_reads: BTreeMap::new(),
            profile_writes: BTreeMap::new(),
            updates: resupdate::Updates::default(),
            section_reads: mapping::SectionReads::new(),
            launches: BTreeMap::new(),
        }
    }
}

/// この DLL の関数の表。win/kernel32/ の下の `static APIS` を全て並べる。
pub(in crate::win) static TABLES: &[&[crate::win::api::Api]] = &[
    &apc::APIS,
    &signalwait::APIS,
    &dateform::APIS,
    &longname::APIS,
    &finalpath::APIS,
    &lookup::APIS,
    &tempname::APIS,
    &affinity::APIS,
    &child::APIS,
    &atoms::APIS,
    &badptr::APIS,
    &calendar::APIS,
    &class::APIS,
    &clock::APIS,
    &close::APIS,
    &codepage::APIS,
    &codepage::valid::APIS,
    &compare::APIS,
    &conio::APIS,
    &terminate::APIS,
    &names::APIS,
    &console::APIS,
    &ctype::APIS,
    &debug::APIS,
    &dostime::APIS,
    &duplicate::APIS,
    &dynamic::APIS,
    &environ::APIS,
    &environ::expand::APIS,
    &environ::wide::APIS,
    &interlocked::slist::APIS,
    &machine::APIS,
    &memcounters::APIS,
    &folders::wide::APIS,
    &event::APIS,
    &exception::APIS,
    &file::APIS,
    &find::APIS,
    &findres::APIS,
    &enumres::APIS,
    &resupdate::APIS,
    &folders::APIS,
    &folders::system::APIS,
    &hfile::APIS,
    &look::APIS,
    &fullpath::APIS,
    &global::APIS,
    &heap::APIS,
    &heap::information::APIS,
    &identity::APIS,
    &interlocked::APIS,
    &library::APIS,
    &localeid::APIS,
    &cancelio::APIS,
    &localename::APIS,
    &ordinal::APIS,
    &othermem::APIS,
    &dosname::APIS,
    &lock::APIS,
    &lockex::APIS,
    &pipe::APIS,
    &pipe::control::APIS,
    &pipe::named::APIS,
    &pipe::waits::APIS,
    &lstr::APIS,
    &mapping::APIS,
    &memory::APIS,
    &memstatus::APIS,
    &message::APIS,
    &muldiv::APIS,
    &inifile::APIS,
    &mutex::APIS,
    &language::APIS,
    &nls::APIS,
    &notify::APIS,
    &open::APIS,
    &openfile::APIS,
    &overlapped::APIS,
    &ports::APIS,
    &pointer::APIS,
    &priority::APIS,
    &threadname::APIS,
    &suspend::APIS,
    &processor::APIS,
    &processor::numa::APIS,
    &processor::topology::APIS,
    &relocate::APIS,
    &link::APIS,
    &copyex::APIS,
    &marks::APIS,
    &volume::APIS,
    &volume::drivetype::APIS,
    &volume::information::APIS,
    &process::APIS,
    &seek::APIS,
    &settings::APIS,
    &seh::unwind::APIS,
    &semaphore::APIS,
    &slots::APIS,
    &stat::APIS,
    &fiber::APIS,
    &fls::APIS,
    &sync::APIS,
    &thread::APIS,
    &toolhelp::APIS,
    &toolhelp::modules::APIS,
    &threading::APIS,
    &times::APIS,
    &verify::APIS,
    &version::APIS,
    &wait::APIS,
    &waitable::APIS,
    &waitmany::APIS,
    &zone::APIS,
];

impl crate::win::ctx::SetsLastError for Kernel32 {}
