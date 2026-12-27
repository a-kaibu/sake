//! プロセスの起動: 核を作り、実行ファイルのイメージを置いて、最初のスレッドを実行待ちにする。最初のプロセス
//! ([`Windows::start`]) も、ゲストが作る子のプロセス (`CreateProcessA`) も同じ手順で起動する。

use sake_kernel32_core::memory::regions::At;
use sake_kernel32_core::memory::regions::Wide;
use kome::{AddrWidth, PageSize, ProcessId};
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::{BTreeMap, BTreeSet};

use super::env::{Env, abi};
use super::handles::{Handle, Handles, Object};
use super::{Core, GateTarget, TlsReason, Windows, modules, peb, records, state, ticks, userland};
use crate::end::{End, Unsupported};
use abi::Guest;
use crate::guest::{PAGE, PageLen, Va};
use super::api::{TRUE, unsupported};
use super::cases::Kernel32Case;
use super::error::WinError;
use crate::host::Stream;
use crate::pe::{Image, Import, Tls, Width};
use crate::svc::files::Files;
use kome::Start;

/// プロセスの標準ハンドルの置き方。
#[derive(Clone, Copy, Debug)]
pub(super) enum Streams {
    /// 新しく作る。標準入力はこれを指し、出力とエラーはコンソール。
    Fresh(Object),
    /// 親から継いだ表の数値。
    Handed([Handle; 3]),
}

impl Core {
    /// 実行ファイルを置いた基底の番地。
    #[must_use]
    pub const fn image_base(&self) -> Va {
        Va::new(self.image_base)
    }

    /// 何も置いていないプロセスの核。
    ///
    /// # 契約
    /// - 後: kome のプロセス `process`、ゲストに見せるプロセス ID `pid` と親の `parent_pid` の、スレッドもハンドルも
    ///   モジュールも無い核 (起こされ方の権利は `start`)。スレッドのスタックの大きさはイメージの `stack` で決まる @test(sake::guests childproc::the_default_host_matches_windows)
    pub(super) fn fresh(process: ProcessId, [pid, parent_pid]: [u32; 2], stack: crate::pe::StackSizes, (code_page, speakers, opengl): (crate::run::CodePage, crate::run::Speakers, crate::run::OpenGl), (libraries, leaves): (modules::Libraries, super::leaf::Shelf), start: super::Rights) -> Core {
        Core {
            process,
            pid,
            parent_pid,
            gates: vec![GateTarget::ThreadReturn, GateTarget::CallbackReturn, GateTarget::WaveService, GateTarget::Attach, GateTarget::ExceptionReturn, GateTarget::NestedException, GateTarget::NestedUnwind, GateTarget::BottomHandler],
            handles: Handles::default(),
            files: Files::default(),
            asyncs: BTreeMap::new(),
            watches: crate::svc::watches::Watches::default(),
            cycles: crate::win::kernel32::cycles::Cycles::default(),
            patched_pages: BTreeSet::new(),
            threads: BTreeMap::new(),
            records: records::Records::new(super::main_thread_id(pid)),
            transfers: BTreeMap::new(),
            peb: Va::new(0),
            stack,
            exit: None,
            exception: None,
            image_base: 0,
            image_size: 0,
            subsystem_version: crate::pe::SubsystemVersion { major: 0, minor: 0 },
            image_exports: crate::pe::Exports::default(),
            image_resources: crate::win::resources::ModuleResources::hold_resources(None),
            image_handlers: crate::pe::Handlers::Any,
            code_page,
            speakers,
            opengl,
            tls: None,
            libraries,
            leaves,
            modules: Vec::new(),
            periods: ticks::Periods::default(),
            clock_shown: None,
            start,
            deeds: super::companions::Deeds::default(),
            recording_dcs: BTreeSet::new(),
            language_names_loaded: false,
        }
    }
}

/// 読んだ実行ファイル。
#[derive(Debug)]
pub enum Executable {
    /// 32 ビットの PE。
    Flat(Box<Image>),
    /// 64 ビット (PE32+)。
    Wide(Box<Image<u64>>),
    /// 16 ビットの NE。
    Segmented(Box<sake_win16_core::program::Program>),
}

impl Executable {
    /// 32 ビットのスタックの大きさ (予約の 0 は既定)。
    pub(super) fn stack(&self) -> Option<crate::pe::StackSizes> {
        match self {
            Executable::Flat(image) => Some(image.stack),
            Executable::Wide(image) => image.stack.narrowed(),
            Executable::Segmented(_) => Some(crate::pe::StackSizes { reserve: 0, commit: 0 }),
        }
    }
}

/// IMAGE_SUBSYSTEM_WINDOWS_GUI。
const GUI_SUBSYSTEM: u16 = 2;

impl Windows {
    /// 標準入力 `stdin` の、標準のハンドルが指すもの。
    ///
    /// # 契約
    /// - 後: 無ければ NUL、中身があればそれを書き終えて書く端を閉じたパイプの読む端 @test(sake::guests stdinnul::the_default_host_matches_windows) @test(sake::guests stdinpipe::the_default_host_matches_windows)
    pub(super) fn standard_input(&mut self, stdin: crate::run::Stdin<'_>) -> Object {
        match stdin {
            crate::run::Stdin::Nul => Object::Null,
            crate::run::Stdin::Pipe(bytes) => Object::Pipe(self.own.kernel32.pipes.finished_input(bytes)),
            crate::run::Stdin::Fed => Object::Pipe(self.own.kernel32.pipes.open_input()),
        }
    }

    /// 動いているプロセス (核だけのもの) に、実行ファイル `image` を形に合わせて置く。標準入力は `input` を指す。
    ///
    /// # 契約
    /// - 拒む: [`Windows::load_process`] と [`Windows::load_task`] の拒むものなら `End`
    /// - 後: 最初のスレッドを実行待ちにする @test(sake::guests image::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — 途中まで置いて止まる (後片付けは実行統括がプロセスごと行う)
    #[flux_rs::spec(fn(&mut Self, &mut Env, Executable, String, &[u16], Object) -> Result<(), End>)]
    pub(super) fn load(&mut self, env: &mut Env<'_>, image: Executable, exe_path: String, command: &[u16], input: Object) -> Result<(), End> {
        match image {
            Executable::Flat(image) => self.load_process(env, *image, exe_path, command, Streams::Fresh(input)),
            Executable::Wide(image) => self.load_wide(env, *image, exe_path, command, input),
            Executable::Segmented(program) => self.load_task(env, *program, exe_path, command, input),
        }
    }

    /// 基底 `base` に置いた実行ファイルのプロセスに、求める Windows の版 `version`・PEB・実行ファイルのパス・コマンド行・標準のハンドル (標準入力は `input`) を置く。
    ///
    /// # 契約
    /// - 拒む: 資源が尽きるか kome の失敗なら `End`
    /// - 後: 埋めた PEB の番地。ウィンドウの枠と寸法は `version` で決まる @test(sake::guests image::the_default_host_matches_windows) @test(sake::guests framever400::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — 途中まで置いて止まる
    #[flux_rs::spec(fn(&mut Self, &mut Env, crate::pe::SubsystemVersion, Va, String, &[u16], Streams) -> Result<Va, End>)]
    pub(super) fn place_environment(&mut self, env: &mut Env<'_>, version: crate::pe::SubsystemVersion, base: Va, exe_path: String, command: &[u16], streams: Streams) -> Result<Va, End> {
        self.core.subsystem_version = version;
        let environment = self.system_page(env)?.map_err(End::Limit)?;
        self.core.peb = environment;
        self.place_process_text(env, exe_path, command)?.map_err(End::Limit)?;

        match streams {
            Streams::Fresh(input) => {
                let objects = [input, Object::ConsoleOutput(Stream::Out), Object::ConsoleOutput(Stream::Err)];
                for (slot, object) in self.own.kernel32.std_handles.iter_mut().zip(objects) {
                    *slot = self.core.handles.insert(object).ok_or(state("ハンドルの数値"))?;
                }
                // 渡されたパイプの標準入力は、起こした側から継ぐハンドル。
                if let Object::Pipe(_) = input {
                    let [standard_input, ..] = self.own.kernel32.std_handles;
                    self.core.handles.set_inherited(standard_input, true);
                }
            }
            Streams::Handed(handles) => self.own.kernel32.std_handles = handles,
        }
        peb::fill(self.core.process, env, peb::NARROW, environment, base, self.own.kernel32.std_handles)?;
        Ok(environment)
    }

    /// 実行ファイルの import する DLL `needed` を読んでから、イメージ `image` を `bind` で import を結んで置き、プロセスの核に覚える。置いた
    /// 基底と、置いた後の番地の TLS のディレクトリを返す。
    ///
    /// # 契約
    /// - 拒む: 読めない DLL、`bind` の拒む import、資源が尽きるか kome の失敗なら `End`
    /// - 後: ユーザーモードの kernel32 と `needed` を先に置き、イメージの資源・大きさ・export・サブシステムを覚え、TLS の番号 0 を書く @test(sake::guests image::the_default_host_matches_windows) @test(sake::guests x64call::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — 途中まで置いて止まる (後片付けは実行統括がプロセスごと行う)
    #[flux_rs::spec(fn(&mut Self, &mut Env, Image<A>, &[String], fn(&mut Windows, &Import) -> Result<u32, End>) -> Result<(Va, Option<Tls>), End>)]
    pub(super) fn place_executable<A: Width>(&mut self, env: &mut Env<'_>, mut image: Image<A>, needed: &[String], bind: fn(&mut Windows, &Import) -> Result<u32, End>) -> Result<(Va, Option<Tls>), End> {
        let (preferred, tls) = (image.preferred_base.wide(), image.tls);
        self.core.image_resources = crate::win::resources::ModuleResources::hold_resources(core::mem::take(&mut image.resources));
        self.core.image_size = image.size();
        self.own.kernel32.console.begin(image.subsystem, &mut self.own.kernel32.consoles, self.core.code_page.oem());
        self.core.image_exports = core::mem::take(&mut image.exports);
        // ユーザーモードだけで済む kernel32 の関数を持つ DLL は、どの import を結ぶより先に読む。
        self.core.modules.reserve_exact(needed.len().saturating_add(1));
        self.load_library(env, userland::USERLAND, &mut Vec::new())?;
        for module in needed {
            self.load_library(env, module, &mut Vec::new())?;
        }
        self.number_placed(std::iter::once(userland::USERLAND).chain(needed.iter().map(String::as_str)))?;
        let base = self.place_image(env, image, bind)?.base;
        self.core.image_base = base.get();
        let Some(tls) = tls else { return Ok((base, None)) };
        // ディレクトリの値は望む基底での仮想アドレス (表の中身は再配置が直してある)。
        let moved = |va: A| match va.wide() {
            0 => Ok(0),
            va => u32::try_from(Wide { base: u64::from(base.get()), offset: Wide { base: va, offset: preferred }.back() }.address()).map_err(|_| state("イメージの外の TLS")),
        };
        let tls = Tls { start: moved(tls.start)?, end: moved(tls.end)?, index: moved(tls.index)?, callbacks: moved(tls.callbacks)?, zero_fill: tls.zero_fill };
        // 実行ファイルの TLS の番号は 0。
        abi::write_u32(self.core.process, env, Va::new(tls.index), 0).or_fault()?.map_err(|_| state("TLS の番号の場所へ書けない"))?;
        Ok((base, Some(tls)))
    }

    /// 動いているプロセス (核だけのもの) に実行ファイルのイメージ `image` を置き、プロセスの環境を整えて、最初のスレッドを
    /// (TLS と DllMain の知らせを先に) 実行待ちにする。
    ///
    /// # 契約
    /// - 拒む: 入口の無いイメージ、読めない DLL、扱わない import、資源が尽きるか kome の失敗なら `End`
    /// - 後: イメージと DLL を置いて import を結び、PEB・実行ファイルのパス `exe_path`・コマンド行 `command`・標準のハンドル (標準入力は `input` を指す) を
    ///   置いて、最初のスレッドを実行待ちにする @test(sake::guests image::the_default_host_matches_windows) @test(sake::guests childproc::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — 途中まで置いて止まる (後片付けは実行統括がプロセスごと行う)
    /// - 順序: DLL と import を結んでから最初のスレッドを作る @test(sake::dll dll::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut Env, Image, String, &[u16], Streams) -> Result<(), End>)]
    pub(super) fn load_process(&mut self, env: &mut Env<'_>, mut image: Image, exe_path: String, command: &[u16], streams: Streams) -> Result<(), End> {
        let entry = image.entry.ok_or(End::Unsupported(Unsupported::NoEntry))?;
        let version = image.subsystem_version;
        let needed = self.beside_exe_imports(&image.imports);
        self.core.image_handlers = core::mem::take(&mut image.handlers);
        let (base, tls) = self.place_executable(env, image, &needed, Self::bind)?;
        self.core.tls = tls;

        let environment = self.place_environment(env, version, base, exe_path, command, streams)?;
        let start = Va::new(At { base: base.get(), offset: entry }.address());
        self.first_thread(env, start, environment)?;
        Ok(())
    }

    /// 入口 `start` に `environment` を渡す最初のスレッドを作る。
    ///
    /// # 契約
    /// - 前: `environment` は置いたプロセス環境 @caller
    /// - 拒む: 資源が尽きるか kome の失敗なら `End`
    /// - 後: 実行待ちのスレッドの番号と、既定の大きさのスタックの長さ @test(sake::guests image::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — スタックを取った後で止まる (後片付けは実行統括がプロセスごと行う)
    #[flux_rs::spec(fn(&mut Self, &mut Env, Va, Va) -> Result<(u32, PageLen), End>)]
    pub(super) fn first_thread(&mut self, env: &mut Env<'_>, start: Va, environment: Va) -> Result<(u32, PageLen), End> {
        let stack = super::stack::reservation(self.core.stack, super::stack::Asked::Commit(0)).map_err(|_| End::Limit(kome::Resource::BackingBytes))?;
        let id = self.spawn(env, start, environment.get(), stack, TlsReason::ProcessAttach, Start::Ready)?.map_err(End::Limit)?;
        Ok((id, stack))
    }
}

impl Windows {
    /// 子の初めのハンドルの表と標準ハンドル。継ぐパイプは端のハンドルの数を増やす。
    ///
    /// # 契約
    /// - 前: 動いているプロセスは親 @caller
    /// - 拒む: 継ぐハンドルがパイプとコンソールと NUL の他なら `api` の `Unsupported`、閉じたパイプは `End`
    /// - 後: 継承も標準ハンドルの指定も無ければ空の表と新しい標準ハンドル。継承を求めれば、印のあるハンドルを同じ数値で持つ表と、
    ///   指定の (無ければ親の) 標準ハンドル。コンソールと NUL の標準ハンドルは印が無くても持つ
    ///   @test(sake::guests childpipe::the_default_host_matches_windows)
    fn handed(&mut self, handover: &super::kernel32::child::Handover, api: &'static str) -> Result<(Handles, Streams), End> {
        if !handover.inherit {
            return Ok((Handles::default(), Streams::Fresh(Object::Null)));
        }
        let streams = handover.streams.map(|values| values.map(Handle)).absent(Absent::Omitted, self.own.kernel32.std_handles);
        let [input, output, error] = streams;
        let consoles: Vec<Handle> = [input, output, error]
            .into_iter()
            .filter(|&handle| matches!(self.core.handles.get(handle), Some(Object::Null | Object::ConsoleOutput(_))))
            .collect();
        let table = self.core.handles.handed_down(&consoles);
        for object in table.objects() {
            if let Object::Pipe(end) = object {
                self.own.kernel32.pipes.duplicated(end).ok_or(state("継ぐハンドルの指すパイプが無い"))?;
            } else if !matches!(object, Object::Null | Object::ConsoleOutput(_)) {
                return Err(unsupported(api, Kernel32Case::InheritedHandleKind));
            }
        }
        Ok((table, Streams::Handed(streams)))
    }

    /// 子の実行ファイルの読み込みが終端した。子のプロセスを作ってイメージを置き、最初のスレッドを実行待ちにして、
    /// 親に子のプロセス (CreateProcessA はスレッドも) のハンドルを渡す。
    ///
    /// # 契約
    /// - 前: 動いているプロセスは `CreateProcessA` か `ShellExecuteExA` を呼んだ親 @caller
    /// - 拒む: 覚えていない要求、表に無いファイルは `End`。失敗か取消の終端、読む途中で変わったファイル、読めないイメージ (Windows で
    ///   測っていない) は呼んだ関数の `Unsupported`。[`Windows::load_process`] の拒むもの、資源が尽きるか kome の失敗なら `End`
    /// - 後: 親の現在のディレクトリと環境とコンソールを受け継ぐ子のプロセスを作り、親の新しいプロセスとスレッドのハンドル (終了の知らせをそれぞれ保持する) と
    ///   二つの ID を PROCESS_INFORMATION へ書いて、TRUE と最後のエラー 0 (guest/childproc.golden の create.*)。ShellExecuteExA は
    ///   プロセスのハンドルと hInstApp 0x2A を SHELLEXECUTEINFOA へ書いて TRUE と最後のエラー 0 (guest/runas.golden の plain)。
    ///   管理者に上げる起動 (runas) の子は昇格したプロセス @test(sake::guests childproc::the_default_host_matches_windows) @test(sake::guests runas::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — 子を作った後で止まる (後片付けは実行統括がプロセスごと行う)
    /// - 順序: 子のイメージを置き終えてから親のハンドルを作る
    #[flux_rs::spec(fn(&mut Self, &mut Env, kome::IoId, crate::svc::files::FileKey, kome::IoOutcome, &[u8]) -> Result<super::Answered, End>)]
    pub(super) fn launch_settled(&mut self, env: &mut Env<'_>, io: kome::IoId, file: crate::svc::files::FileKey, outcome: kome::IoOutcome, data: &[u8]) -> Result<super::Answered, End> {
        let launch = super::kernel32::child::take_launch(&mut self.own.kernel32, io)?;
        let api = launch.answer.api();
        let expected = self.core.files.length(file).ok_or(state("読んでいる実行ファイルが表に無い"))?;
        let bytes = super::kernel32::file::whole_bytes(outcome, expected, data)?.ok_or(unsupported(api, Kernel32Case::UnopenableExecutable))?;
        let image = crate::pe::parse(bytes).map_err(|_| unsupported(api, Kernel32Case::ChildProcessImage))?;
        self.core.files.finish_reading(file, expected, env.host);

        // 窓のある子の最初の ShowWindow は起動の表示の指定に置き換わる。置き換えが何も変えない指定 (SW_SHOWNORMAL・SW_SHOW・
        // SW_SHOWDEFAULT) の他は測っていない。
        if let Some(show) = launch.show
            && image.subsystem == GUI_SUBSYSTEM
            && !matches!(show, 1 | 5 | 10)
        {
            return Err(unsupported(api, Kernel32Case::HiddenWindowedChild));
        }

        let parent = self.core.process;
        let page = PageSize::new(u64::from(PAGE)).ok_or(state("ページの大きさ"))?;
        let (process, exit_signal) = env.kernel.create_process(AddrWidth::Bits32, page)?;
        super::kernel32::vm::block_unusable(env, process)?;
        let pid = self.procs.next_pid;
        self.procs.next_pid = pid.checked_add(super::PROCESS_ID_STRIDE).ok_or(End::Limit(kome::Resource::HostMemory))?;
        let (table, streams) = self.handed(&launch.handover, api)?;
        let core = Core::fresh(process, [pid, self.core.pid], image.stack, (self.core.code_page, self.core.speakers, self.core.opengl), (modules::libraries(&[]), self.core.leaves), super::Rights { elevated: launch.elevated });
        let (current_dir, environment, console) = (self.own.kernel32.current_dir.clone(), self.own.kernel32.environment.inherited(), self.own.kernel32.console.inherited());

        let mut parked = super::procs::Parked::fresh(core);
        self.exchange(&mut parked);
        self.own.kernel32.current_dir = match launch.directory {
            Some(directory) => directory,
            None => current_dir,
        };
        self.own.kernel32.environment = environment;
        self.own.kernel32.console = console;
        let flags = if launch.handover.streams.is_some() { super::kernel32::process::USE_STD_HANDLES } else { 0 };
        let shown = match launch.show {
            Some(show) => super::kernel32::process::Started { flags: flags | super::kernel32::child::SHOW_GIVEN, show },
            None => super::kernel32::process::Started { flags, show: 0 },
        };
        self.own.kernel32.started = Some(shown);
        self.core.handles = table;
        let loaded = self.load_process(env, image, launch.exe_path, &launch.command, streams);
        let thread_id = super::main_thread_id(pid);
        let thread_exit = self.core.records.exit(thread_id);
        self.exchange(&mut parked);
        self.procs.parked.insert(process, parked);
        loaded?;
        let thread_exit = thread_exit.ok_or(state("子の最初のスレッドの記録が無い"))?;

        let value = match launch.answer {
            super::kernel32::child::Answer::Exec => super::kernel32::child::EXEC_STARTED,
            super::kernel32::child::Answer::Instance | super::kernel32::child::Answer::InstanceWide => super::kernel32::child::shell::STARTED_INSTANCE,
            super::kernel32::child::Answer::Process(information) | super::kernel32::child::Answer::WideProcess(information) => {
                let process_handle = self.hand_child(env, parent, process, exit_signal)?;
                env.kernel.retain_object(parent, thread_exit)?;
                let thread = super::kernel32::child::ChildThread { process, exit: thread_exit };
                let thread_handle = self.core.handles.insert(Object::ChildThread(thread)).ok_or(End::Limit(kome::Resource::HostMemory))?;
                super::kernel32::child::write_information(parent, env, information, [process_handle, thread_handle.0, pid, thread_id])?;
                TRUE
            }
            super::kernel32::child::Answer::Shell(info) | super::kernel32::child::Answer::ShellWide(info) => {
                let process_handle = self.hand_child(env, parent, process, exit_signal)?;
                super::kernel32::child::shell::write_answer(parent, env, info, super::kernel32::child::shell::Answer::Started(process_handle))?;
                TRUE
            }
        };
        Ok(super::Answered { value, error: WinError::SUCCESS })
    }

    /// 子のプロセスのハンドルを親に作る (終了の知らせを一つ保持する)。
    ///
    /// # 契約
    /// - 拒む: 資源が尽きるか kome の失敗なら `End`
    /// - 後: 親の新しいハンドル
    /// - 失敗: 変えうる self — 知らせを保持した後で止まる (後片付けは実行統括がプロセスごと行う)
    #[flux_rs::spec(fn(&mut Self, &mut Env, kome::ProcessId, kome::ProcessId, kome::ObjectId) -> Result<u32, End>)]
    fn hand_child(&mut self, env: &mut Env<'_>, parent: kome::ProcessId, process: kome::ProcessId, exit: kome::ObjectId) -> Result<u32, End> {
        env.kernel.retain_object(parent, exit)?;
        let child = super::kernel32::child::ChildProcess { process, exit };
        Ok(self.core.handles.insert(Object::ChildProcess(child)).ok_or(End::Limit(kome::Resource::HostMemory))?.0)
    }
}
