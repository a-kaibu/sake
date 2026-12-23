//! kernel32 の関数と、その状態。

pub mod cases;
mod needs;
pub(super) mod affinity;
pub mod atoms;
mod badptr;
pub(super) mod calendar;
pub(in crate::win) mod child;
mod cancelio;
pub(super) mod text_calls;
pub(super) mod class;
pub(super) mod clock;
pub(super) mod close;
pub(super) mod compare;
pub(in crate::win) mod sortkey;
pub(super) mod conio;
pub(super) mod console;
pub(crate) mod ctype;
pub(super) mod debug;
pub(super) mod dostime;
pub(super) mod dynamic;
pub(super) mod environ;
pub(super) mod event;
pub(super) mod exception;
pub(super) mod file;
pub(super) mod find;
pub(super) mod findres;
pub(super) mod folders;
pub(super) mod look;
pub mod fullpath;
mod duplicate;
pub(super) mod global;
mod hfile;
pub(super) mod heap;
mod identity;
pub(super) mod interlocked;
pub(super) mod library;
mod localeid;
pub(super) mod localename;
mod ordinal;
mod othermem;
mod dosname;
mod lock;
pub(in crate::win) mod notice;
pub(super) mod lstr;
mod machine;
pub(in crate::win) mod mapping;
mod relocate;
mod marks;
mod volume;
pub(super) mod memory;
pub(in crate::win) mod memstatus;
pub(super) mod message;
pub mod muldiv;
pub mod names;
pub mod inifile;
pub(super) mod mutex;
pub(super) mod nls;
pub(super) mod nls_table;
pub(super) mod objects;
pub(super) mod open;
pub(super) mod dateform;
mod longname;
pub(in crate::win) mod overlapped;
pub(in crate::win) mod ports;
pub(in crate::win) mod lookup;
pub mod path;
pub(super) mod pointer;
pub(super) mod priority;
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
pub(super) mod version;
pub mod vm;
pub(in crate::win) mod wait;
pub(in crate::win) mod cycles;
pub(in crate::win) mod waitable;
pub(in crate::win) mod notify;
pub(in crate::win) mod waitmany;
mod zone;
pub mod codepage;
pub(super) mod seh;

use std::collections::BTreeMap;

use crate::win::handles::Handle;

/// kernel32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug)]
pub struct Kernel32 {
    /// 利用者の範囲の確保 (VirtualAlloc の領域、イメージ、スタック、ヒープなど): 先頭から確保へ。
    pub(in crate::win) allocations: BTreeMap<u32, vm::Allocation>,
    /// 確定したページの、kome の権限で表せない印 (実行だけの権限・留めたページ)。
    pub(in crate::win) page_marks: vm::pagemarks::Marks,
    pub(in crate::win) std_handles: [Handle; 3],
    /// 並べ方の準備 (CompareStringA の最初の呼び出し)。
    pub(in crate::win) sorting: compare::Sorting,
    /// 現在のディレクトリ (記憶域の根からの道筋。始めは根 `C:\`)。
    pub(in crate::win) current_dir: crate::host::HostPath,
    /// プロセスの、覚えて答えるだけの設定 (エラーモード・優先度の種類)。
    pub(in crate::win) settings: settings::Settings,
    /// ファイルの検索のハンドル。
    pub(in crate::win) finds: find::Finds,
    /// クリティカルセクション: ゲストの構造のアドレスから、所有の状態へ。
    pub(in crate::win) sections: BTreeMap<u32, sync::Section>,
    /// 待たせたセクションの記録の置き場の使い方。
    pub(in crate::win) section_records: sync::Records,
    /// 錠・条件変数・一度だけの初期化で待つスレッドの列。
    pub(in crate::win) parking: park::Parking,
    /// パイプ (システム全体)。
    pub(in crate::win) pipes: pipe::Pipes,
    /// NUL の装置を指す標準入力の位置 (SetFilePointer が動かすだけで、読み書きは見ない)。
    pub(in crate::win) null_position: u64,
    /// ファイルの範囲の錠が外れるのを待つスレッドの列。
    pub(in crate::win) lock_waits: lockex::LockWaits,
    /// イベントと mutex の名前空間とハンドルの数。
    pub(in crate::win) objects: objects::Objects,
    /// mutex。
    pub(in crate::win) mutexes: mutex::Mutexes,
    /// WaitForMultipleObjects で待っているスレッドの続き。
    pub(in crate::win) many_waits: BTreeMap<kome::ThreadId, waitmany::ManyWait>,
    /// 完了ポート。
    pub(in crate::win) ports: ports::Ports,
    /// 進んでいる位置を渡す読み書き (kome の要求から)。
    pub(in crate::win) overlaps: BTreeMap<kome::IoId, overlapped::Overlap>,
    /// 写像 (CreateFileMappingA)。
    pub(in crate::win) mappings: mapping::Mappings,
    /// プロセスの一覧の写し (CreateToolhelp32Snapshot)。
    pub(in crate::win) snapshots: toolhelp::Snapshots,
    /// 互換層が関数の表で作る DLL の、読み込みの状態。
    pub(in crate::win) table_modules: dynamic::TableModules,
    /// 途中の、実行中のゲストの DLL の読み込みと解放。
    pub(in crate::win) loader: dynamic::Loader,
    /// `TlsAlloc` の番号。
    pub(in crate::win) slots: slots::Slots,
    /// `FlsAlloc` の番号とスレッドごとの値。
    pub(in crate::win) fls: fls::Fls,
    /// ファイバー。
    pub(in crate::win) fibers: fiber::Fibers,
    /// FormatMessage が一度引いた、Windows に資源の無い言語。
    pub(in crate::win) missing_languages: message::MissingLanguages,
    /// LocaleNameToLCID が正しいと答えた、番号の無い地域の名前。
    pub(in crate::win) accepted_names: localeid::Accepted,
    /// EnumCalendarInfoA が和暦の元号を読んだ (初めて読む問い合わせは最後のエラーを 0 にする)。
    pub(in crate::win) eras_read: bool,
    /// 時差の決まりを渡した変換が成功した (初めての成功は最後のエラーを 0 にする)。
    pub(in crate::win) zones_used: bool,
    /// GetTimeZoneInformationForYear が最後に読んだ地域の鍵の名前 (同じ地域は読み直さない)。
    pub(in crate::win) last_zone: Option<&'static str>,
    /// 実行ファイルのパスとコマンド行。
    pub(in crate::win) process_text: process::Process,
    /// 受け取るファイルの名前のコードページの種類。
    pub(in crate::win) name_kind: names::NameKind,
    /// 環境変数。
    pub(in crate::win) environment: environ::Environment,
    /// コンソールの制御の知らせと、付いているコンソール。
    pub(in crate::win) console: console::Console,
    /// 全てのプロセスの使うコンソール。
    pub(in crate::win) consoles: console::Consoles,
    /// `SetUnhandledExceptionFilter` で置いた関数 (0 は無し)。
    pub(in crate::win) top_filter: u32,
    /// ベクタ化された例外のハンドラと続ける時のハンドラ。
    pub(in crate::win) vectored: seh::vectored::Vectored,
    /// プロセスのヒープと `HeapCreate` で作ったヒープ。
    pub(in crate::win) heaps: heap::Heaps,
    /// Global と Local のメモリの動かせるブロック。
    pub(in crate::win) globals: global::Globals,
    /// グローバルのアトムの表。
    pub(in crate::win) atoms: atoms::Atoms,
    /// プロセスのアトムの表。
    pub(in crate::win) local_atoms: atoms::Atoms,
    /// 読み込み中の初期化ファイルの問い合わせ (kome の要求から)。
    pub(in crate::win) profile_reads: BTreeMap<kome::IoId, inifile::Query>,
    /// 中身を読んでいるファイルの写像 (kome の要求から)。
    pub(in crate::win) section_reads: mapping::SectionReads,
    /// 読み込み中の子の実行ファイル (要求の番号ごと、[`crate::win::Whole::Image`])。
    pub(in crate::win) launches: BTreeMap<kome::IoId, child::Launch>,
}

impl Kernel32 {
    /// 始めの状態。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 表の DLL は初めから読み込まれている ntdll・kernel32・kernelbase だけで、他の表は空で、標準のハンドルは 0、並べ方は未準備
    /// - 変える: なし
    /// - 失敗: 何も変えない
    pub(in crate::win) fn new() -> Self {
        Self {
            allocations: BTreeMap::new(),
            page_marks: vm::pagemarks::Marks::default(),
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
            many_waits: BTreeMap::new(),
            ports: ports::Ports::default(),
            overlaps: BTreeMap::new(),
            mappings: mapping::Mappings::default(),
            snapshots: toolhelp::Snapshots::default(),
            table_modules: dynamic::resident_modules(),
            loader: dynamic::Loader::default(),
            slots: slots::Slots::default(),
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
            section_reads: mapping::SectionReads::new(),
            launches: BTreeMap::new(),
        }
    }
}

impl crate::win::ctx::DllState for Kernel32 {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.kernel32, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.kernel32
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Kernel32`] の [`crate::win::api::Dll::tables`])。win/kernel32/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 100] = [
    &dateform::APIS,
    &longname::APIS,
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
    &folders::wide::APIS,
    &event::APIS,
    &exception::APIS,
    &file::APIS,
    &find::APIS,
    &findres::APIS,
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
    &lstr::APIS,
    &mapping::APIS,
    &memory::APIS,
    &memstatus::APIS,
    &message::APIS,
    &muldiv::APIS,
    &inifile::APIS,
    &mutex::APIS,
    &nls::APIS,
    &notify::APIS,
    &open::APIS,
    &overlapped::APIS,
    &ports::APIS,
    &pointer::APIS,
    &priority::APIS,
    &suspend::APIS,
    &processor::APIS,
    &processor::topology::APIS,
    &relocate::APIS,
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
