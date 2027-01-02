//! 読み終えた実行ファイルから子のプロセスを起こし、親に答える。

use kome::{AddrWidth, PageSize};
use sake_num::{Absent, OrAbsent as _};

use super::{Executable, Streams};
use crate::win::launch::GUI_SUBSYSTEM;
use crate::end::End;
use crate::guest::PAGE;
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::env::Env;
use crate::win::error::WinError;
use crate::win::handles::{Handle, Handles, Object};
use crate::win::kernel32::child::shell::Outcome;
use crate::win::step::{Guest, ended};
use crate::win::{Core, Windows, modules, state};

impl Windows {
    /// 子の初めのハンドルの表と標準ハンドル。継ぐパイプは端のハンドルの数を増やす。
    ///
    /// # 契約
    /// - 前: 動いているプロセスは親 @caller
    /// - 拒む: 継ぐハンドルがパイプとコンソールと NUL の他なら `api` の `Unsupported`、閉じたパイプは `End`
    /// - 後: 継承も標準ハンドルの指定も無ければ空の表と新しい標準ハンドル。継承を求めれば、印のあるハンドルを同じ数値で持つ表と、
    ///   指定の (無ければ親の) 標準ハンドル。コンソールと NUL の標準ハンドルは印が無くても持つ
    ///   @test(sake::guests childpipe::the_default_host_matches_windows)
    fn handed(&mut self, handover: &crate::win::kernel32::child::Handover, api: &'static str) -> Result<(Handles, Streams), End> {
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
    #[flux_rs::spec(fn(&mut Self, &mut Env, kome::IoId, crate::svc::files::FileKey, kome::IoOutcome, &[u8]) -> Result<crate::win::Answered, End>)]
    pub(in crate::win) fn launch_settled(&mut self, env: &mut Env<'_>, io: kome::IoId, file: crate::svc::files::FileKey, outcome: kome::IoOutcome, data: &[u8]) -> Result<crate::win::Answered, End> {
        let launch = crate::win::kernel32::child::take_launch(&mut self.own.kernel32, io)?;
        let api = launch.answer.api();
        let expected = self.core.files.length(file).ok_or(state("読んでいる実行ファイルが表に無い"))?;
        let bytes = crate::win::kernel32::file::whole_bytes(outcome, expected, data)?.ok_or(unsupported(api, Kernel32Case::UnopenableExecutable))?;
        // 32 ビットの PE か、64 ビット (PE32+) の PE。
        let image = match crate::pe::parse(bytes) {
            Ok(image) => Executable::Flat(Box::new(image)),
            Err(_) => Executable::Wide(Box::new(crate::pe::parse::<u64>(bytes).map_err(|_| unsupported(api, Kernel32Case::ChildProcessImage))?)),
        };
        self.core.files.finish_reading(file, expected, env.host);

        // 窓のある子の最初の ShowWindow は起動の表示の指定に置き換わる。置き換えが何も変えない指定 (SW_SHOWNORMAL・SW_SHOW・
        // SW_SHOWDEFAULT) の他は測っていない。
        if let Some(show) = launch.show
            && image.subsystem() == GUI_SUBSYSTEM
            && !matches!(show, 1 | 5 | 10)
        {
            return Err(unsupported(api, Kernel32Case::HiddenWindowedChild));
        }

        let parent = self.core.process;
        let page = PageSize::new(u64::from(PAGE)).ok_or(state("ページの大きさ"))?;
        let (process, exit_signal) = env.kernel.create_process(AddrWidth::Bits32, page)?;
        crate::win::kernel32::vm::block_unusable(env, process)?;
        let pid = self.procs.next_pid;
        self.procs.next_pid = pid.checked_add(crate::win::PROCESS_ID_STRIDE).ok_or(End::Limit(kome::Resource::HostMemory))?;
        let (table, streams) = self.handed(&launch.handover, api)?;
        let stack = image.stack().ok_or(End::Limit(kome::Resource::BackingBytes))?;
        let core = Core::fresh(process, [pid, self.core.pid], stack, (self.core.code_page, self.core.speakers, self.core.opengl), (modules::libraries(&[]), self.core.leaves), crate::win::Rights { elevated: launch.elevated });
        let (current_dir, environment, console) = (self.own.kernel32.current_dir.clone(), self.own.kernel32.environment.inherited(), self.own.kernel32.console.inherited());

        let mut parked = crate::win::procs::Parked::fresh(core);
        self.exchange(&mut parked);
        self.own.kernel32.current_dir = launch.directory.absent(Absent::Omitted, current_dir);
        self.own.kernel32.environment = environment;
        self.own.kernel32.console = console;
        let flags = if launch.handover.streams.is_some() { crate::win::kernel32::process::USE_STD_HANDLES } else { 0 };
        let shown = match launch.show {
            Some(show) => crate::win::kernel32::process::Started { flags: flags | crate::win::kernel32::child::SHOW_GIVEN, show },
            None => crate::win::kernel32::process::Started { flags, show: 0 },
        };
        self.own.kernel32.started = Some(shown);
        self.core.handles = table;
        let loaded = self.load(env, image, launch.exe_path, &launch.command, streams);
        let thread_id = crate::win::main_thread_id(pid);
        let thread_exit = self.core.records.exit(thread_id);
        self.exchange(&mut parked);
        self.procs.parked.insert(process, parked);
        loaded?;
        let thread_exit = thread_exit.ok_or(state("子の最初のスレッドの記録が無い"))?;

        let mut error = WinError::SUCCESS;
        let value = match launch.answer {
            crate::win::kernel32::child::Answer::Exec => crate::win::kernel32::child::EXEC_STARTED,
            crate::win::kernel32::child::Answer::Instance | crate::win::kernel32::child::Answer::InstanceWide => Outcome::Started(0).instance(),
            crate::win::kernel32::child::Answer::Process(information) | crate::win::kernel32::child::Answer::WideProcess(information) => {
                let process_handle = self.hand_child(env, parent, process, exit_signal)?;
                env.kernel.retain_object(parent, thread_exit)?;
                let thread = crate::win::kernel32::child::ChildThread { process, exit: thread_exit };
                let thread_handle = self.core.handles.insert(Object::ChildThread(thread)).ok_or(End::Limit(kome::Resource::HostMemory))?;
                crate::win::kernel32::child::write_information(parent, env, information, [process_handle, thread_handle.0, pid, thread_id])?;
                TRUE
            }
            crate::win::kernel32::child::Answer::Shell(info, given) | crate::win::kernel32::child::Answer::ShellWide(info, given) => {
                let process_handle = if given.process { self.hand_child(env, parent, process, exit_signal)? } else { 0 };
                if given.pending {
                    error = WinError::PENDING;
                }
                Outcome::Started(process_handle).write(&mut Guest::new(env, parent), info).map_err(|halt| ended(launch.answer.api(), halt))?;
                TRUE
            }
        };
        Ok(crate::win::Answered { value, error })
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
        let child = crate::win::kernel32::child::ChildProcess { process, exit };
        Ok(self.core.handles.insert(Object::ChildProcess(child)).ok_or(End::Limit(kome::Resource::HostMemory))?.0)
    }
}
