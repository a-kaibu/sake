//! 走っているプロセスの、始め方と見方。

use super::*;

impl Windows {
    /// 全てのプロセスの、ホストで開いているファイル。
    pub(crate) fn held_files(&self) -> impl Iterator<Item = crate::svc::files::Held> {
        self.cores().flat_map(|core| core.files.all_held())
    }

    /// プロセスを作り、イメージを配置し、最初のスレッドを実行待ちにする。
    ///
    /// # 契約
    /// - 拒む: 入口の無いイメージ、読めない DLL、扱わない import、資源が尽きるか kome の失敗なら `End` @test(sake::guests image::the_default_host_matches_windows) @test(sake::dll dll::the_default_host_matches_windows)
    /// - 後: 32 ビットのプロセスを作り、利用者の使えない範囲を予約で塞ぎ、イメージと DLL を置いて import を結び、プロセスの環境を整えて、最初のスレッドを (TLS と DllMain の知らせを先に) 実行待ちにした Windows @test(the_command_runs_headless_like_windows)
    /// - 失敗: 変えうる env — プロセスを作った後で止まる (後片付けは実行統括がプロセスごと行う) @test(a_host_failure_and_a_hang_return_every_host_file)
    /// - 順序: 範囲を塞いでからイメージを置き、DLL と import を結んでから最初のスレッドを作る @test(sake::guests image::the_default_host_matches_windows) @test(sake::dll dll::the_default_host_matches_windows)
    pub fn start(env: &mut Env<'_>, image: Executable, program: crate::run::Program<'_>, (options, leaves): (crate::run::Options, leaf::Shelf)) -> Result<Windows, End> {
        let libraries = modules::libraries(program.libraries);
        let page = PageSize::new(u64::from(PAGE)).ok_or(state("ページの大きさ"))?;
        let (process, _) = env.kernel.create_process(AddrWidth::Bits32, page)?;
        kernel32::vm::block_unusable(env, process)?;

        let mut win = Windows {
            core: Core::fresh(process, [PROCESS_ID, PARENT_ID], image.stack().ok_or(End::Limit(kome::Resource::BackingBytes))?, (options.code_page, options.speakers, options.opengl), (libraries, leaves), Rights::default()),
            own: dlls::Own::default(),
            win16: win16::Win16::default(),
            win64: win64::Win64::default(),
            procs: procs::Procs::new(process, PROCESS_ID.wrapping_add(PROCESS_ID_STRIDE)),
        };
        kernel32::folders::system_directories(env)?;
        let command: Vec<u16> = program.command_line().encode_utf16().collect();
        let input = win.standard_input(program.stdin);
        win.load(env, image, format!("C:\\{}", program.name.get()), &command, crate::win::launch::Streams::Fresh(input))?;
        Ok(win)
    }

    /// このプロセス。
    ///
    /// # 契約
    /// - 後: このプロセス @test(sake::guests process::the_default_host_matches_windows)
    #[must_use]
    pub const fn process(&self) -> ProcessId {
        self.core.process
    }

    /// 後から書く標準入力へ書く ([`kernel32::pipe::feed_input`])。
    ///
    /// # 契約
    /// - 後: 読む端があれば書いて [`Written::All`] @test(a_session_reads_input_as_it_is_fed)
    pub(crate) fn feed_input(&mut self, env: &mut Env<'_>, bytes: &[u8]) -> Result<Written, End> {
        kernel32::pipe::feed_input(&mut self.own.kernel32, self.core.process, env, bytes)
    }

    /// 後から書く標準入力の書く側を閉じる ([`kernel32::pipe::close_input`])。
    ///
    /// # 契約
    /// - 後: ゲストは残りを読むと終わりになる @test(a_session_reads_input_as_it_is_fed)
    pub(crate) fn close_input(&mut self, env: &mut Env<'_>) -> Result<(), End> {
        kernel32::pipe::close_input(&mut self.own.kernel32, self.core.process, env)
    }

    /// 後から書く標準入力で、ゲストがまだ読んでいないバイトの数。
    ///
    /// # 契約
    /// - 後: 置いてある長さ @test(a_session_reads_input_as_it_is_fed)
    pub(crate) fn input_unread(&self) -> usize {
        self.own.kernel32.pipes.input_unread()
    }

    /// プロセスの終了コード。終了していなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 終了していなければ `None`
    /// - 後: プロセスの終了コード @test(sake::guests process::the_default_host_matches_windows)
    #[must_use]
    pub fn exit_code(&self) -> Option<u32> {
        self.root_core().and_then(|core| core.exit)
    }

    /// プロセスを終わらせた、処理されなかった例外。
    ///
    /// # 契約
    /// - 拒む: 例外で終わっていなければ `None`
    /// - 後: プロセスを終わらせた、処理されなかった例外 @test(sake::guests sehunhandled::the_default_host_matches_windows)
    #[must_use]
    pub fn exception(&self) -> Option<Exception> {
        self.root_core().and_then(|core| core.exception)
    }

    /// 開いているハンドルの数。
    ///
    /// # 契約
    /// - 後: 開いているハンドルの数 @test(a_host_failure_and_a_hang_return_every_host_file)
    #[must_use]
    pub fn open_handles(&self) -> usize {
        self.core.handles.len()
    }

    /// `io` の終端を待っているスレッドがあるか。
    ///
    /// # 契約
    /// - 後: `io` の終端を待っているスレッドがあるか @test(cancelling_anywhere_returns_every_host_file)
    #[must_use]
    pub fn waiting_on(&self, io: IoId) -> bool {
        self.core.transfers.contains_key(&io)
    }

    /// スレッドの CPU の状態。
    ///
    /// # 契約
    /// - 拒む: 無いスレッドなら `None`
    /// - 後: スレッドの CPU の状態 @test(sake::guests frame::the_default_host_matches_windows)
    #[must_use]
    pub fn cpu(&self, thread: ThreadId) -> Option<Cpu> {
        self.core.threads.get(&thread).map(|state| state.cpu)
    }

    /// 実行した後の CPU の状態を保存する。
    ///
    /// # 契約
    /// - 拒む: 無いスレッドなら内部の不変条件の違反 @test(sake::guests frame::the_default_host_matches_windows)
    /// - 後: スレッドの CPU の状態を `cpu` にする @test(sake::guests frame::the_default_host_matches_windows)
    /// - 失敗: 何も変えない @test(sake::guests frame::the_default_host_matches_windows)
    pub fn set_cpu(&mut self, thread: ThreadId, cpu: Cpu) -> Result<(), End> {
        self.core.threads.get_mut(&thread).ok_or(state("実行したスレッドの状態が無い"))?.cpu = cpu;
        Ok(())
    }
}
