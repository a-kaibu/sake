//! プロセスの起動: 核を作り、実行ファイルのイメージを置いて、最初のスレッドを実行待ちにする。最初のプロセス
//! ([`Windows::start`]) も、ゲストが作る子のプロセス (`CreateProcessA`) も同じ手順で起動する。

mod child;

use sake_kernel32_core::memory::regions::At;
use sake_kernel32_core::memory::regions::Wide;
use sake_kernel32_core::thread::stack::{Asked, reservation};
use kome::ProcessId;
use sake_ordered::{BTreeMap, BTreeSet};

use super::env::{Env, abi};
use super::handles::{Handle, Handles, Object};
use super::{Core, GateTarget, TlsReason, Windows, modules, peb, records, state, ticks, userland};
use crate::end::{End, Unsupported};
use abi::Guest;
use crate::guest::{PageLen, Va};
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
            datafiles: BTreeMap::default(),
            image_handlers: crate::pe::Handlers::Any,
            code_page,
            speakers,
            opengl,
            tls: None,
            libraries,
            leaves,
            modules: sake_winload::modules::Modules::default(),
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
    /// PE のサブシステム (16 ビットのプログラムは GUI)。
    pub(super) fn subsystem(&self) -> u16 {
        match self {
            Executable::Flat(image) => image.subsystem,
            Executable::Wide(image) => image.subsystem,
            Executable::Segmented(_) => GUI_SUBSYSTEM,
        }
    }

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

    /// 動いているプロセス (核だけのもの) に、実行ファイル `image` を形に合わせて置く。標準ハンドルは `streams` のもの。
    ///
    /// # 契約
    /// - 拒む: [`Windows::load_process`] と [`Windows::load_task`] の拒むものなら `End`
    /// - 後: 最初のスレッドを実行待ちにする @test(sake::guests image::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — 途中まで置いて止まる (後片付けは実行統括がプロセスごと行う)
    #[flux_rs::spec(fn(&mut Self, &mut Env, Executable, String, &[u16], Streams) -> Result<(), End>)]
    pub(super) fn load(&mut self, env: &mut Env<'_>, image: Executable, exe_path: String, command: &[u16], streams: Streams) -> Result<(), End> {
        match image {
            Executable::Flat(image) => self.load_process(env, *image, exe_path, command, streams),
            Executable::Wide(image) => self.load_wide(env, *image, exe_path, command, streams),
            Executable::Segmented(program) => match streams {
                Streams::Fresh(input) => self.load_task(env, *program, exe_path, command, input),
                Streams::Handed(_) => Err(state("16 ビットの子のプロセス")),
            },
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
        self.own.kernel32.console.name_fresh(&mut self.own.kernel32.consoles, &exe_path);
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
        self.load_library(env, userland::USERLAND, &mut Vec::new())?;
        for module in needed {
            self.load_library(env, module, &mut Vec::new())?;
        }
        self.core.modules.number_from(core::iter::once(userland::USERLAND.to_owned()).chain(needed.iter().cloned()).collect()).map_err(|halt| crate::win::step::ended("LoadLibraryA", halt))?;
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
        let stack = reservation(self.core.stack, Asked::Commit(0)).map_err(|_| End::Limit(kome::Resource::BackingBytes))?;
        let id = self.spawn(env, start, environment.get(), stack, TlsReason::ProcessAttach, Start::Ready)?.map_err(End::Limit)?;
        Ok((id, stack))
    }
}
