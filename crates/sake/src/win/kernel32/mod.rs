//! kernel32 の関数と、その状態。

mod memcounters;
pub(super) mod profile;
pub use sake_kernel32_core::cases;
pub mod needs;
pub mod apc;
pub use sake_kernel32_core::thread::affinity;
pub mod child;
pub use sake_kernel32_core::thread::class;
pub mod clock;
pub mod close;
pub mod dynamic;
pub mod environ;
pub mod exception;
pub mod file;
pub mod find;
pub mod folders;
pub mod look;
pub mod heap;
pub mod library;
pub mod notice;
pub mod lstr;
pub mod manifest;
pub mod mapping;
pub mod relocate;
pub mod copyex;
pub mod marks;
pub use sake_kernel32_core::files::names;
pub mod inifile;
pub mod mutex;
pub mod objects;
pub mod named;
pub use sake_kernel32_core::handles::rights;
pub mod overlapped;
pub mod ports;
pub use sake_winfiles::path;
pub mod resupdate;
pub mod process;
pub use sake_kernel32_core::thread::settings;
pub mod stat;
pub(in crate::win) mod slots;
pub mod fiber;
pub mod fls;
pub mod sync;
pub mod lockex;
pub mod park;
pub mod pipe;
pub(in crate::win) mod version;
pub mod vm;
pub mod wait;
pub mod cycles;
pub mod waitable;
pub mod notify;
pub mod waitmany;
pub use sake_kernel32_core::codepage;
pub mod seh;

use sake_save::Save;
use sake_ordered::BTreeMap;

use crate::win::handles::Handle;
use sake_kernel32_core::critical::records::{Records, Section};

/// kernel32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Save)]
pub struct Kernel32 {
    /// 利用者の範囲の確保 (VirtualAlloc の領域、イメージ、スタック、ヒープなど): 先頭から確保へ。
    #[save(1)]
    pub(in crate::win) allocations: BTreeMap<u32, vm::Allocation>,
    /// 確定したページの、kome の権限で表せない印 (実行だけの権限・留めたページ)。
    #[save(2)]
    pub(in crate::win) page_marks: sake_kernel32_core::memory::marks::Marks,
    /// 標準入力・標準出力・標準エラーのハンドル。
    #[save(3)]
    pub std_handles: [Handle; 3],
    /// 実行ファイルの manifest の求めるコモンコントロール (初めて問われるまで `None`)。
    #[save(4)]
    pub common_controls: Option<manifest::CommonControls>,
    /// 並べ方の準備 (CompareStringA の最初の呼び出し)。
    #[save(5)]
    pub sorting: sake_kernel32_core::sortkey::ready::Sorting,
    /// 現在のディレクトリ (記憶域の根からの道筋。始めは根 `C:\`)。
    #[save(6)]
    pub current_dir: crate::host::HostPath,
    /// プロセスの、覚えて答えるだけの設定 (エラーモード・優先度の種類)。
    #[save(7)]
    pub settings: settings::Settings,
    /// ファイルの検索のハンドル。
    #[save(8)]
    pub finds: find::Finds,
    /// クリティカルセクション: ゲストの構造のアドレスから、所有の状態へ。
    #[save(9)]
    pub sections: BTreeMap<u32, Section>,
    /// 待たせたセクションの記録の置き場の使い方。
    #[save(10)]
    pub section_records: Records,
    /// 錠・条件変数・一度だけの初期化で待つスレッドの列。
    #[save(11)]
    pub parking: park::Parking,
    /// パイプ (システム全体)。
    #[save(12)]
    pub pipes: pipe::Pipes,
    /// NUL の装置を指す標準入力の位置 (SetFilePointer が動かすだけで、読み書きは見ない)。
    #[save(13)]
    pub null_position: u64,
    /// ファイルの範囲の錠が外れるのを待つスレッドの列。
    #[save(14)]
    pub lock_waits: lockex::LockWaits,
    /// イベントと mutex の名前空間とハンドルの数。
    #[save(15)]
    pub objects: objects::Objects,
    /// mutex。
    #[save(16)]
    pub mutexes: mutex::Mutexes,
    /// 待機可能タイマ。
    #[save(17)]
    pub waitables: waitable::Waitables,
    /// WaitForMultipleObjects で待っているスレッドの続き。
    #[save(18)]
    pub many_waits: BTreeMap<kome::ThreadId, waitmany::ManyWait>,
    /// 完了ポート。
    #[save(19)]
    pub ports: ports::Ports,
    /// 進んでいる位置を渡す読み書き (kome の要求から)。
    #[save(20)]
    pub overlaps: BTreeMap<kome::IoId, overlapped::Overlap>,
    /// 写像 (CreateFileMappingA)。
    #[save(21)]
    pub mappings: mapping::Mappings,
    /// プロセスの一覧の写し (CreateToolhelp32Snapshot)。
    #[save(22)]
    pub snapshots: sake_kernel32_core::process::toolhelp::Snapshots,
    /// 互換層が関数の表で作る DLL の、読み込みの状態。
    #[save(23)]
    pub table_modules: dynamic::TableModules,
    /// 途中の、実行中のゲストの DLL の読み込みと解放。
    #[save(24)]
    pub loader: dynamic::Loader,
    /// `TlsAlloc` の番号。
    #[save(25)]
    pub slots: sake_kernel32_core::thread::tls::Slots,
    /// `FlsAlloc` の番号とスレッドごとの値。
    #[save(26)]
    pub fls: fls::Fls,
    /// ファイバー。
    #[save(27)]
    pub fibers: fiber::Fibers,
    /// FormatMessage が一度引いた、Windows に資源の無い言語。
    #[save(28)]
    pub missing_languages: sake_ordered::BTreeSet<u32>,
    /// LocaleNameToLCID が正しいと答えた、番号の無い地域の名前。
    #[save(29)]
    pub accepted_names: sake_kernel32_core::locale::Accepted,
    /// EnumCalendarInfoA が和暦の元号を読んだ (初めて読む問い合わせは最後のエラーを 0 にする)。
    #[save(30)]
    pub eras_read: bool,
    /// 時差の決まりを渡した変換が成功した (初めての成功は最後のエラーを 0 にする)。
    #[save(31)]
    pub zones_used: bool,
    /// GetTimeZoneInformationForYear が最後に読んだ地域の鍵の名前 (同じ地域は読み直さない)。
    #[save(32)]
    pub last_zone: Option<String>,
    /// 実行ファイルのパスとコマンド行。
    #[save(33)]
    pub process_text: process::Process,
    /// 受け取るファイルの名前のコードページの種類。
    #[save(34)]
    pub name_kind: names::NameKind,
    /// 環境変数。
    #[save(35)]
    pub environment: environ::Environment,
    /// コンソールの制御の知らせと、付いているコンソール。
    #[save(36)]
    pub console: sake_kernel32_core::console::Console,
    /// 全てのプロセスの使うコンソール。
    #[save(37)]
    pub consoles: sake_kernel32_core::console::Consoles,
    /// `SetUnhandledExceptionFilter` で置いた関数 (0 は無し)。
    #[save(38)]
    pub top_filter: u32,
    /// ベクタ化された例外のハンドラと続ける時のハンドラ。
    #[save(39)]
    pub vectored: seh::vectored::Vectored,
    /// プロセスのヒープと `HeapCreate` で作ったヒープ。
    #[save(40)]
    pub heaps: heap::Heaps,
    /// Global と Local のメモリの動かせるブロック。
    #[save(41)]
    pub globals: sake_kernel32_core::memory::globals::Globals,
    /// グローバルのアトムの表。
    #[save(42)]
    pub atoms: sake_kernel32_core::atoms::Atoms,
    /// プロセスのアトムの表。
    #[save(43)]
    pub local_atoms: sake_kernel32_core::atoms::Atoms,
    /// 読み込み中の初期化ファイルの問い合わせ (kome の要求から)。
    #[save(44)]
    pub profile_reads: BTreeMap<kome::IoId, inifile::Query>,
    /// 初期化ファイルを書く続き (kome の要求から)。
    #[save(48, absent = BTreeMap::new())]
    pub profile_writes: BTreeMap<kome::IoId, inifile::write::Stage>,
    /// 中身を読んでいるファイルの写像 (kome の要求から)。
    #[save(45)]
    pub section_reads: mapping::SectionReads,
    /// 読み込み中の子の実行ファイル (要求の番号ごと、[`crate::win::Whole::Image`])。
    #[save(46)]
    pub launches: BTreeMap<kome::IoId, child::Launch>,
    /// スレッドに積まれた手続き (APC)。
    #[save(47, absent = apc::Apcs::default())]
    pub apcs: apc::Apcs,
    /// SetDefaultDllDirectories が、名前だけの読み込みで実行ファイルと同じ所を探さないと決めたか。
    #[save(49, absent = false)]
    pub exe_dir_unsearched: bool,
    /// 子として起こされたときの STARTUPINFO の旗と wShowWindow (最初のプロセスは `None`)。
    #[save(50, absent = None)]
    pub started: Option<process::Started>,
    /// 開いている資源の書き換え (UpdateResource)。
    #[save(51, absent = resupdate::Updates::default())]
    pub updates: resupdate::Updates,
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
            sorting: sake_kernel32_core::sortkey::ready::Sorting::Unready,
            current_dir: crate::host::HostPath::new(Vec::new()),
            settings: settings::Settings::START,
            finds: find::Finds::default(),
            sections: BTreeMap::new(),
            section_records: Records::default(),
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
            snapshots: sake_kernel32_core::process::toolhelp::Snapshots::default(),
            table_modules: dynamic::resident_modules(),
            loader: dynamic::Loader::default(),
            slots: sake_kernel32_core::thread::tls::Slots::default(),
            fls: fls::Fls::default(),
            fibers: fiber::Fibers::default(),
            missing_languages: sake_ordered::BTreeSet::default(),
            accepted_names: sake_kernel32_core::locale::Accepted::default(),
            eras_read: false,
            zones_used: false,
            last_zone: None,
            process_text: process::Process::default(),
            name_kind: names::NameKind::Ansi,
            environment: environ::Environment::default(),
            console: sake_kernel32_core::console::Console::default(),
            consoles: sake_kernel32_core::console::Consoles::default(),
            top_filter: 0,
            vectored: seh::vectored::Vectored::new(),
            heaps: heap::Heaps::default(),
            globals: sake_kernel32_core::memory::globals::Globals::default(),
            atoms: sake_kernel32_core::atoms::Atoms::default(),
            local_atoms: sake_kernel32_core::atoms::Atoms::default(),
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
    &seh::unwind::APIS,
];

impl crate::win::ctx::SetsLastError for Kernel32 {}

impl crate::win::Windows {
    /// 大域のアトムの表。user32 の登録したメッセージとウィンドウの属性の名前も、ここに置く。
    #[must_use]
    pub const fn atoms(&self) -> &sake_kernel32_core::atoms::Atoms {
        &self.own.kernel32.atoms
    }

    /// 書き換える大域のアトムの表。
    pub const fn atoms_mut(&mut self) -> &mut sake_kernel32_core::atoms::Atoms {
        &mut self.own.kernel32.atoms
    }
}

impl crate::win::Windows {
    /// 今のディレクトリ (相対の名前の始まる所)。
    #[must_use]
    pub const fn current_dir(&self) -> &crate::host::HostPath {
        &self.own.kernel32.current_dir
    }
}
