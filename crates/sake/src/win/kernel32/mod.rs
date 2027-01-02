//! kernel32 の関数と、その状態。

pub mod atoms;
pub mod relocating;
pub mod releasing;
pub mod search_paths;
pub mod searching;
mod securing;
pub mod tempnaming;
pub mod looking;
pub mod opening;
pub mod collation;
pub mod directories;
pub mod volumes;
pub mod watching;
pub mod zones;
pub mod typing;
pub mod uptime;
pub mod console_control;
pub mod memory_status;
pub mod conversions;
pub mod date_texts;
pub mod final_paths;
pub mod formatting;
pub mod images;
pub mod inspected;
pub mod owners;
pub mod roster;
pub mod slot_owner;
pub mod standard_handles;
pub mod othermemory;
pub mod spaces;
pub mod spent;
pub mod namespace;
pub mod memcounters;
pub(super) mod profile;
pub use sake_kernel32_core::cases;
pub mod needs;
pub mod apc;
pub mod changing;
pub use sake_kernel32_core::thread::affinity;
pub mod affinity_of;
pub mod cancelling;
pub mod child;
pub use sake_kernel32_core::thread::class;
pub mod clock;
pub mod close;
pub mod duplicating;
pub mod dynamic;
pub mod creating;
pub mod endings;
pub mod env_copies;
pub mod environ;
pub mod file;
pub mod find;
pub mod handle_facts;
pub mod folders;
pub mod long_names;
pub mod look;
pub mod heap;
pub mod library;
pub mod notice;
pub mod manifest;
pub mod mapping;
pub mod relocate;
pub mod copyex;
pub mod marks;
pub use sake_kernel32_core::files::names;
pub mod mutex;
pub mod objects;
pub mod named;
pub use sake_kernel32_core::handles::rights;
pub mod overlapped;
pub mod ports;
pub use sake_winfiles::path;
pub mod resupdate;
pub mod process;
pub mod process_info;
pub use sake_kernel32_core::thread::settings;
pub mod stat;
pub(in crate::win) mod slots;
pub mod fiber;
pub mod fiber_slots;
pub mod handlers;
pub mod language_names;
pub mod fls;
pub mod sync;
pub mod lockex;
pub mod seeking;
pub mod informing;
pub mod park;
pub mod pipe;
pub(in crate::win) mod version;
pub mod vm;
pub mod walking;
pub mod wait;
pub mod cycles;
pub mod waitable;
pub mod notify;
pub use sake_kernel32_core::codepage;
pub mod seh;

use sake_kernel32_core::exception::vectored::Vectored;
use sake_save::Save;
use sake_ordered::BTreeMap;

use crate::win::handles::Handle;
use sake_kernel32_core::critical::records::Critical;

/// kernel32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Save)]
pub struct Kernel32 {
    /// 仮想メモリの確保とページの印。
    pub(in crate::win) space: sake_kernel32_core::memory::space::Space,
    /// 標準入力・標準出力・標準エラーのハンドル。
    pub std_handles: [Handle; 3],
    /// 実行ファイルの manifest の求めるコモンコントロール (初めて問われるまで `None`)。
    pub common_controls: Option<manifest::CommonControls>,
    /// 並べ方の準備 (CompareStringA の最初の呼び出し)。
    pub sorting: sake_kernel32_core::sortkey::ready::Sorting,
    /// 現在のディレクトリ (記憶域の根からの道筋。始めは根 `C:\`)。
    pub current_dir: crate::host::HostPath,
    /// プロセスの、覚えて答えるだけの設定 (エラーモード・優先度の種類)。
    pub settings: settings::Settings,
    /// ファイルの検索のハンドル。
    pub finds: find::Finds,
    /// スレッドごとに置いた表示言語。
    pub preferred: sake_kernel32_core::locale::preferred::Preferred,
    /// ワーキングセットの大きさ (SetProcessWorkingSetSize)。
    pub working_set: sake_kernel32_core::process::working::Limits,
    /// 国の名前の文字列を読み込んだか (GetGeoInfo)。
    pub geo_named: bool,
    /// クリティカルセクションの状態。
    pub critical: Critical,
    /// 錠・条件変数・一度だけの初期化で待つスレッドの列。
    pub parking: park::Parking,
    /// パイプ (システム全体)。
    pub pipes: pipe::Pipes,
    /// NUL の装置を指す標準入力の位置 (SetFilePointer が動かすだけで、読み書きは見ない)。
    pub null_position: u64,
    /// ファイルの範囲の錠が外れるのを待つスレッドの列。
    pub lock_waits: lockex::LockWaits,
    /// イベントと mutex の名前空間とハンドルの数。
    pub objects: objects::Objects,
    /// mutex。
    pub mutexes: mutex::Mutexes,
    /// 待機可能タイマ。
    pub waitables: waitable::Waitables,
    /// 完了ポート。
    pub ports: ports::Ports,
    /// 進んでいる位置を渡す読み書き (kome の要求から)。
    pub overlaps: BTreeMap<kome::IoId, overlapped::Overlap>,
    /// 写像 (CreateFileMappingA)。
    pub mappings: mapping::Mappings,
    /// プロセスの一覧の写し (CreateToolhelp32Snapshot)。
    pub snapshots: sake_kernel32_core::process::toolhelp::Snapshots,
    /// 互換層が関数の表で作る DLL の、読み込みの状態。
    pub ledger: sake_kernel32_core::ledger::Ledger,
    /// 途中の、実行中のゲストの DLL の読み込みと解放。
    pub loader: dynamic::lock::Lock,
    /// `TlsAlloc` の番号。
    pub slots: sake_kernel32_core::thread::tls::Slots,
    /// `FlsAlloc` の番号とスレッドごとの値。
    pub fls: fls::Fls,
    /// ファイバー。
    pub fibers: fiber::Fibers,
    /// FormatMessage が一度引いた、Windows に資源の無い言語。
    pub missing_languages: sake_ordered::BTreeSet<u32>,
    /// LocaleNameToLCID が正しいと答えた、番号の無い地域の名前。
    pub accepted_names: sake_kernel32_core::locale::Accepted,
    /// EnumCalendarInfoA が和暦の元号を読んだ (初めて読む問い合わせは最後のエラーを 0 にする)。
    pub eras_read: bool,
    /// 時差の決まりを渡した変換が成功した (初めての成功は最後のエラーを 0 にする)。
    pub zones_used: bool,
    /// GetTimeZoneInformationForYear が最後に読んだ地域の鍵の名前 (同じ地域は読み直さない)。
    pub last_zone: Option<String>,
    /// 実行ファイルのパスとコマンド行。
    pub process_text: process::Process,
    /// 受け取るファイルの名前のコードページの種類。
    pub name_kind: names::NameKind,
    /// 環境変数。
    pub environment: environ::Environment,
    /// コンソールの制御の知らせと、付いているコンソール。
    pub console: sake_kernel32_core::console::Console,
    /// 全てのプロセスの使うコンソール。
    pub consoles: sake_kernel32_core::console::Consoles,
    /// `SetUnhandledExceptionFilter` で置いた関数 (0 は無し)。
    pub top_filter: u32,
    /// ベクタ化された例外のハンドラと続ける時のハンドラ。
    pub vectored: Vectored,
    /// プロセスのヒープと `HeapCreate` で作ったヒープ。
    pub heaps: sake_kernel32_core::memory::heaps::Heaps,
    /// ヒープごとの錠 (HeapLock)。
    pub heap_locks: sake_ordered::BTreeMap<u32, dynamic::lock::Lock>,
    /// Global と Local のメモリの動かせるブロック。
    pub globals: sake_kernel32_core::memory::globals::Globals,
    /// グローバルのアトムの表。
    pub atoms: sake_kernel32_core::atoms::Atoms,
    /// プロセスのアトムの表。
    pub local_atoms: sake_kernel32_core::atoms::Atoms,
    /// 中身を読んでいるファイルの写像 (kome の要求から)。
    pub section_reads: mapping::SectionReads,
    /// 読み込み中の子の実行ファイル (要求の番号ごと、[`crate::win::Whole::Image`])。
    pub launches: BTreeMap<kome::IoId, child::Launch>,
    /// スレッドに積まれた手続き (APC)。
    pub apcs: apc::Apcs,
    /// SetDefaultDllDirectories が、名前だけの読み込みで実行ファイルと同じ所を探さないと決めたか。
    pub exe_dir_unsearched: bool,
    /// 子として起こされたときの STARTUPINFO の旗と wShowWindow (最初のプロセスは `None`)。
    pub started: Option<process::Started>,
    /// 開いている資源の書き換え (UpdateResource)。
    pub updates: resupdate::Updates,
    /// 外したページから数える、使ったメモリの最大と返した量 ([`memcounters`])。
    pub(in crate::win) usage: sake_kernel32_core::memory::counters::Usage,
}

impl Default for Kernel32 {
    /// 始めの状態。
    fn default() -> Self {
        Self {
            space: sake_kernel32_core::memory::space::Space::default(),
            common_controls: None,
            std_handles: [Handle(0); 3],
            sorting: sake_kernel32_core::sortkey::ready::Sorting::Unready,
            current_dir: crate::host::HostPath::new(Vec::new()),
            settings: settings::Settings::START,
            finds: find::Finds::default(),
            preferred: sake_kernel32_core::locale::preferred::Preferred::default(),
            working_set: sake_kernel32_core::process::working::Limits::default(),
            geo_named: false,
            critical: Critical::default(),
            parking: park::Parking::default(),
            pipes: pipe::Pipes::default(),
            null_position: 0,
            lock_waits: lockex::LockWaits::default(),
            objects: objects::Objects::default(),
            mutexes: mutex::Mutexes::default(),
            waitables: waitable::Waitables::default(),
            apcs: apc::Apcs::default(),
            exe_dir_unsearched: false,
            started: None,
            usage: sake_kernel32_core::memory::counters::Usage::default(),
            ports: ports::Ports::default(),
            overlaps: BTreeMap::new(),
            mappings: mapping::Mappings::default(),
            snapshots: sake_kernel32_core::process::toolhelp::Snapshots::default(),
            ledger: sake_kernel32_core::ledger::Ledger::default(),
            loader: dynamic::lock::Lock::default(),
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
            vectored: Vectored::new(),
            heaps: sake_kernel32_core::memory::heaps::Heaps::default(),
            heap_locks: sake_ordered::BTreeMap::new(),
            globals: sake_kernel32_core::memory::globals::Globals::default(),
            atoms: sake_kernel32_core::atoms::Atoms::default(),
            local_atoms: sake_kernel32_core::atoms::Atoms::default(),
            updates: resupdate::Updates::default(),
            section_reads: mapping::SectionReads::new(),
            launches: BTreeMap::new(),
        }
    }
}

/// この DLL の関数の表。全て `sake-kernel32` にある。
pub(in crate::win) static TABLES: &[&[crate::win::api::Api]] = &[];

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
