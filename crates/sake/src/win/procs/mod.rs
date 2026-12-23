//! 複数のプロセス: 動いているプロセスの状態と、休んでいるプロセスの状態の入れ替え。
//!
//! [`Windows`] の欄のうち、プロセスごとのもの (核・kernel32・winmm・DirectDraw・DirectSound・COM・GDI+・D3DX・DirectInput・Winsock・
//! comctl32・windowscodecs) は、いま扱っているプロセスの分だけが欄にあり、他のプロセスの分は [`Parked`] にしまう。スレッドの
//! 出来事を扱う前に、そのスレッドのプロセスへ入れ替える ([`Windows::enter_thread`])。
//!
//! システム全体のもの (ウィンドウとメッセージ、GDI、入力文脈、レジストリ、名前つきのカーネルオブジェクトの
//! 名前空間と mutex) は入れ替えない。kernel32 の欄のうち名前空間 (`objects`)・mutex (`mutexes`)・写像 (`mappings`、名前は
//! 名前空間にある)・コンソール (`consoles`)・読み込みの途中の写像 (`section_reads`、同じファイルを他のプロセスが書くか移せば効く) はシステム全体なので、入れ替えた後で戻す ([`Windows::exchange`])。休んでいるプロセスの `Kernel32` の
//! その五つの欄は使わない (空のまま)。

use std::collections::BTreeMap;

use kome::{Kernel, ProcessId, ThreadId};

use super::{
    Core,
    Windows,
    appcore,
    avrt,
    combase,
    crt,
    hid,
    mpr,
    msimg32,
    psapi,
    shcore,
    shlwapi,
    winhttp,
    comctl32,
    user32,
    crypt32,
    dnsapi,
    imagehlp,
    msdmo,
    ddraw,
    dsound,
    dwrite,
    dxgi,
    kernel32,
    ole32,
    oleaut32,
    opengl32,
    shell32,
    state,
    uxtheme,
    win16,
    win64,
    windowscodecs,
    winmm,
    x3daudio1_7,
    ws2_32,
    d3d12,
    d3d9,
    d3dcompiler,
    d3dx9,
    dinput8,
    gdiplus,
    msacm32,
    msvfw32,
    quartz,
    rpcrt4,
    usp10,
    xinput1_4,
    d3d8,
    d2d1,
};
use crate::end::End;
use super::handles::Object;
use super::kernel32::affinity::Mask;
use super::kernel32::mapping;
use super::kernel32::objects::Shared;
use super::Env;
use super::comdlg32;

/// 複数のプロセスの、システム全体の覚え。
#[derive(Debug)]
pub(super) struct Procs {
    /// 最初のプロセス (実行ファイルから始めたもの)。これが回収されると実行が終わる。
    pub(super) root: ProcessId,
    /// 休んでいるプロセスの、プロセスごとの状態。
    pub(super) parked: BTreeMap<ProcessId, Parked>,
    /// 次に作るプロセスのプロセス ID。
    pub(super) next_pid: u32,
    /// 回収された子のプロセス (親のハンドルが問う)。
    pub(super) ended: BTreeMap<ProcessId, Ended>,
    /// ゲストから見える音の出力装置 (新しいプロセスの winmm の始めの状態)。
    pub(super) speakers: crate::run::Speakers,
    /// 始まりから全てのプロセスが使った CPU の時間 (ナノ秒)。
    busy: u64,
}

/// 回収された子のプロセスの、ハンドルが残る間に答えるもの。
#[derive(Clone, Copy, Debug)]
pub(super) struct Ended {
    /// 終了コード。
    code: u32,
    /// 終わったときの CPU の割り当て (guest/termproc.golden の child.ended.kept)。
    affinity: Mask,
}

impl Procs {
    /// 最初のプロセスだけの覚え。
    ///
    /// # 契約
    /// - 後: 最初のプロセスが `root`、休んでいるプロセスも回収した子も無く、次のプロセス ID が `next_pid` @test(sake::guests childproc::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(ProcessId, u32, crate::run::Speakers) -> Procs)]
    pub(super) const fn new(root: ProcessId, next_pid: u32, speakers: crate::run::Speakers) -> Procs {
        Procs { root, parked: BTreeMap::new(), next_pid, ended: BTreeMap::new(), speakers, busy: 0 }
    }
}

/// 休んでいるプロセスの、プロセスごとの状態。
#[derive(Debug)]
pub(super) struct Parked {
    pub(super) core: Core,
    pub(super) kernel32: kernel32::Kernel32,
    pub(super) winmm: winmm::Winmm,
    pub(super) avrt: avrt::Avrt,
    pub(super) ddraw: ddraw::Ddraw,
    pub(super) dsound: dsound::Dsound,
    pub(super) dxgi: dxgi::Dxgi,
    pub(super) dwrite: dwrite::Dwrite,
    pub(super) ole32: ole32::Ole32,
    pub(super) oleaut32: oleaut32::Oleaut32,
    pub(super) shell32: shell32::Shell32,
    pub(super) gdiplus: gdiplus::Gdiplus,
    pub(super) msacm32: msacm32::Msacm32,
    pub(super) msvfw32: msvfw32::Msvfw32,
    pub(super) d3d12: d3d12::D3d12,
    pub(super) d2d1: d2d1::D2d1,
    pub(super) d3d8: d3d8::D3d8,
    pub(super) d3d9: d3d9::D3d9,
    pub(super) d3dcompiler: d3dcompiler::D3dcompiler,
    pub(super) d3dx9: d3dx9::D3dx9,
    pub(super) dinput8: dinput8::Dinput8,
    pub(super) opengl32: opengl32::Opengl32,
    pub(super) quartz: quartz::Quartz,
    pub(super) ws2_32: ws2_32::Ws2_32,
    pub(super) comctl32: comctl32::Comctl32,
    /// comdlg32 の状態。
    pub(super) comdlg32: comdlg32::Comdlg32,
    pub(super) usp10: usp10::Usp10,
    pub(super) uxtheme: uxtheme::Uxtheme,
    pub(super) rpcrt4: rpcrt4::Rpcrt4,
    pub(super) windowscodecs: windowscodecs::Windowscodecs,
    pub(super) xinput1_4: xinput1_4::Xinput,
    pub(super) shlwapi: shlwapi::Shlwapi,
    pub(super) win16: win16::Win16,
    /// x64 のプログラムの状態。
    pub(super) win64: win64::Win64,
    /// user32 のうちプロセスごとのもの (user32 のウィンドウとメッセージの列はプロセスをまたいで一つ)。
    pub(super) user32: user32::Local,
}

impl Parked {
    /// 新しいプロセスの、何も読み込んでいない状態。
    ///
    /// # 契約
    /// - 後: 核が `core` で、各 DLL の状態が始めの状態
    pub(super) fn fresh(core: Core, speakers: crate::run::Speakers) -> Parked {
        Parked {
            core,
            kernel32: kernel32::Kernel32::new(),
            winmm: winmm::Winmm::new(speakers),
            avrt: avrt::Avrt::default(),
            ddraw: ddraw::Ddraw::default(),
            dsound: dsound::Dsound::default(),
            dxgi: dxgi::Dxgi::default(),
            dwrite: dwrite::Dwrite::default(),
            ole32: ole32::Ole32::default(),
            oleaut32: oleaut32::Oleaut32::default(),
            shell32: shell32::Shell32::default(),
            gdiplus: gdiplus::Gdiplus::default(),
            msacm32: msacm32::Msacm32::default(),
            msvfw32: msvfw32::Msvfw32::default(),
            d3d12: d3d12::D3d12::default(),
            d2d1: d2d1::D2d1::default(),
            d3d8: d3d8::D3d8::default(),
            d3d9: d3d9::D3d9::default(),
            d3dcompiler: d3dcompiler::D3dcompiler::default(),
            d3dx9: d3dx9::D3dx9::default(),
            dinput8: dinput8::Dinput8::default(),
            opengl32: opengl32::Opengl32::default(),
            quartz: quartz::Quartz::default(),
            ws2_32: ws2_32::Ws2_32::default(),
            comctl32: comctl32::Comctl32::default(),
            comdlg32: comdlg32::Comdlg32::default(),
            usp10: usp10::Usp10::default(),
            uxtheme: uxtheme::Uxtheme::default(),
            rpcrt4: rpcrt4::Rpcrt4::default(),
            windowscodecs: windowscodecs::Windowscodecs::default(),
            xinput1_4: xinput1_4::Xinput::default(),
            shlwapi: shlwapi::Shlwapi::default(),
            win16: win16::Win16::default(),
            win64: win64::Win64::default(),
            user32: user32::Local::default(),
        }
    }
}

impl Windows {
    /// 動いているプロセスの状態 (user32 はプロセスごとの [`user32::Local`] だけ) と `parked` を入れ替える。名前空間と mutex と写像とディレクトリの変化の通知の表と周期のタイマの表は、
    /// 全てのプロセスで一つなので動いている側に残す。
    ///
    /// # 契約
    /// - 後: プロセスごとの欄と `parked` の中身が入れ替わる。kernel32 の名前空間と mutex と写像とコンソールと、変化の通知と周期のタイマの表は元のまま @test(sake::guests chgchild::the_default_host_matches_windows)
    /// - 変える: self, parked
    pub(super) const fn exchange(&mut self, parked: &mut Parked) {
        // 欄を全て並べる (`..` を書かない)。DLL の状態を足すと、プロセスごとか共有かを決めるまでコンパイルが通らない。
        let Windows {
            // 下で入れ替える、プロセスごとのもの (user32 は `local` だけ)。
            core: _,
            kernel32: _,
            winmm: _,
            ddraw: _,
            dsound: _,
            dwrite: _,
            ole32: _,
            oleaut32: _,
            shell32: _,
            dxgi: _,
            avrt: _,
            gdiplus: _,
            msacm32: _,
            msvfw32: _,
            d2d1: _,
            d3d12: _,
            d3d8: _,
            d3d9: _,
            d3dcompiler: _,
            d3dx9: _,
            dinput8: _,
            opengl32: _,
            quartz: _,
            ws2_32: _,
            comctl32: _,
            usp10: _,
            uxtheme: _,
            rpcrt4: _,
            win16: _,
            win64: _,
            windowscodecs: _,
            xinput1_4: _,
            shlwapi: _,
            user32: _,
            comdlg32: _,
            // システム全体のもの。
            gdi32: _,
            advapi32: _,
            imm32: _,
            wtsapi32: _,
            version: _,
            procs: _,
            // 状態の無いもの。空の型の値で並べるので、状態 (欄) を足すとコンパイルが通らず、上のどちらかへ移すことになる。
            appcore: appcore::Appcore,
            x3daudio1_7: x3daudio1_7::X3daudio,
            mpr: mpr::Mpr,
            msimg32: msimg32::Msimg32,
            crt: crt::Crt,
            combase: combase::Combase,
            shcore: shcore::Shcore,
            hid: hid::Hid,
            psapi: psapi::Psapi,
            winhttp: winhttp::Winhttp,
            crypt32: crypt32::Crypt32,
            dnsapi: dnsapi::Dnsapi,
            imagehlp: imagehlp::Imagehlp,
            msdmo: msdmo::Msdmo,
        } = &*self;
        core::mem::swap(&mut self.core, &mut parked.core);
        core::mem::swap(&mut self.core.watches, &mut parked.core.watches);
        core::mem::swap(&mut self.core.cycles, &mut parked.core.cycles);
        core::mem::swap(&mut self.kernel32, &mut parked.kernel32);
        core::mem::swap(&mut self.kernel32.objects, &mut parked.kernel32.objects);
        core::mem::swap(&mut self.kernel32.mutexes, &mut parked.kernel32.mutexes);
        core::mem::swap(&mut self.kernel32.mappings, &mut parked.kernel32.mappings);
        core::mem::swap(&mut self.kernel32.pipes, &mut parked.kernel32.pipes);
        core::mem::swap(&mut self.kernel32.consoles, &mut parked.kernel32.consoles);
        core::mem::swap(&mut self.kernel32.section_reads, &mut parked.kernel32.section_reads);
        core::mem::swap(&mut self.winmm, &mut parked.winmm);
        core::mem::swap(&mut self.avrt, &mut parked.avrt);
        core::mem::swap(&mut self.ddraw, &mut parked.ddraw);
        core::mem::swap(&mut self.dsound, &mut parked.dsound);
        core::mem::swap(&mut self.dxgi, &mut parked.dxgi);
        core::mem::swap(&mut self.dwrite, &mut parked.dwrite);
        core::mem::swap(&mut self.ole32, &mut parked.ole32);
        core::mem::swap(&mut self.oleaut32, &mut parked.oleaut32);
        core::mem::swap(&mut self.shell32, &mut parked.shell32);
        core::mem::swap(&mut self.gdiplus, &mut parked.gdiplus);
        core::mem::swap(&mut self.msacm32, &mut parked.msacm32);
        core::mem::swap(&mut self.msvfw32, &mut parked.msvfw32);
        core::mem::swap(&mut self.d3d12, &mut parked.d3d12);
        core::mem::swap(&mut self.d2d1, &mut parked.d2d1);
        core::mem::swap(&mut self.d3d8, &mut parked.d3d8);
        core::mem::swap(&mut self.d3d9, &mut parked.d3d9);
        core::mem::swap(&mut self.d3dcompiler, &mut parked.d3dcompiler);
        core::mem::swap(&mut self.d3dx9, &mut parked.d3dx9);
        core::mem::swap(&mut self.dinput8, &mut parked.dinput8);
        core::mem::swap(&mut self.opengl32, &mut parked.opengl32);
        core::mem::swap(&mut self.quartz, &mut parked.quartz);
        core::mem::swap(&mut self.ws2_32, &mut parked.ws2_32);
        core::mem::swap(&mut self.comctl32, &mut parked.comctl32);
        core::mem::swap(&mut self.comdlg32, &mut parked.comdlg32);
        core::mem::swap(&mut self.usp10, &mut parked.usp10);
        core::mem::swap(&mut self.uxtheme, &mut parked.uxtheme);
        core::mem::swap(&mut self.rpcrt4, &mut parked.rpcrt4);
        core::mem::swap(&mut self.windowscodecs, &mut parked.windowscodecs);
        core::mem::swap(&mut self.xinput1_4, &mut parked.xinput1_4);
        core::mem::swap(&mut self.shlwapi, &mut parked.shlwapi);
        core::mem::swap(&mut self.win16, &mut parked.win16);
        core::mem::swap(&mut self.win64, &mut parked.win64);
        core::mem::swap(&mut self.user32.local, &mut parked.user32);
    }

    /// `process` を動いているプロセスにする。
    ///
    /// # 契約
    /// - 拒む: 動いてもいず休んでもいないプロセスなら内部の不変条件の違反 (何も変えない)
    /// - 後: `process` の状態が欄にあり、前に動いていたプロセスの状態は休んでいる
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(crate) fn switch_to(&mut self, process: ProcessId) -> Result<(), End> {
        if self.core.process == process {
            return Ok(());
        }
        let mut parked = self.procs.parked.remove(&process).ok_or(state("休んでいるプロセスが無い"))?;
        self.exchange(&mut parked);
        let previous = parked.core.process;
        self.procs.parked.insert(previous, parked);
        Ok(())
    }

    /// `thread` のプロセスを動いているプロセスにする。
    ///
    /// # 契約
    /// - 拒む: kome が知らないスレッドか、そのプロセスの状態が無ければ `End` (何も変えない)
    /// - 後: `thread` のプロセスの状態が欄にある
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(crate) fn enter_thread(&mut self, kernel: &Kernel, thread: ThreadId) -> Result<(), End> {
        let process = kernel.process_of(thread).map_err(End::from)?;
        self.switch_to(process)
    }

    /// 実行していたスレッド `thread` に CPU の時間 `nanos` (ナノ秒) を付ける。
    ///
    /// # 契約
    /// - 前: 動いているプロセスは `thread` のプロセス @caller
    /// - 拒む: スレッドの状態か記録が無ければ内部の不変条件の違反 (何も変えない)
    /// - 後: スレッドとそのプロセスとシステムの使った時間が `nanos` 増える @test(sake::cputime computing_threads_are_charged_the_cpu_time)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 時間はどの値でも (足し算は端で止まる)
    #[flux_rs::spec(fn(&mut Self, ThreadId, u64) -> Result<(), End>)]
    pub(crate) fn charge(&mut self, thread: ThreadId, nanos: u64) -> Result<(), End> {
        let id = self.core.threads.get(&thread).ok_or(state("時間を付けるスレッドの状態が無い"))?.id;
        self.core.records.charge(id, nanos).ok_or(state("時間を付けるスレッドの記録が無い"))?;
        self.procs.busy = self.procs.busy.saturating_add(nanos);
        Ok(())
    }

    /// 始まりから全てのプロセスが使った CPU の時間 (ナノ秒)。
    ///
    /// # 契約
    /// - 後: [`Windows::charge`] で付けた時間の和 @test(sake::cputime computing_threads_are_charged_the_cpu_time)
    ///
    /// 篩型で絞らない: 時間はどの値でも (覚えた値を返すだけ)
    #[flux_rs::spec(fn(&Self) -> u64)]
    pub(super) const fn busy_nanos(&self) -> u64 {
        self.procs.busy
    }

    /// 番号 `id` のスレッドが、休んでいる終わっていないプロセスにあるか。
    ///
    /// # 契約
    /// - 後: 動いているプロセスの他の、終わっていないプロセスに番号 `id` のスレッドがあれば真 @test(sake::guests procthr::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, u32) -> bool)]
    pub(super) fn foreign_thread(&self, id: u32) -> bool {
        self.procs.parked.values().any(|parked| parked.core.exit.is_none() && parked.core.threads.values().any(|thread| thread.id == id))
    }

    /// 進行中の要求 `io` を待つスレッドのプロセスを動いているプロセスにする。どのプロセスも待っていなければ
    /// 何もしない。
    ///
    /// # 契約
    /// - 拒む: [`Windows::switch_to`] の拒むもの
    /// - 後: `io` を待つプロセスがあれば、その状態が欄にある @test(sake::guests childproc::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(crate) fn enter_io(&mut self, io: kome::IoId) -> Result<(), End> {
        if self.core.transfers.contains_key(&io) {
            return Ok(());
        }
        let mut owner = None;
        for (process, parked) in &self.procs.parked {
            if parked.core.transfers.contains_key(&io) {
                owner = Some(*process);
            }
        }
        match owner {
            Some(process) => self.switch_to(process),
            None => Ok(()),
        }
    }

    /// 最初のプロセス (実行ファイルから始めたもの)。
    ///
    /// # 契約
    /// - 後: 最初のプロセス @test(sake::guests childproc::the_default_host_matches_windows)
    #[must_use]
    pub const fn root(&self) -> ProcessId {
        self.procs.root
    }

    /// 最初のプロセス (実行ファイルから始めたもの) の核。
    ///
    /// # 契約
    /// - 拒む: 最初のプロセスの状態が無ければ `None`
    /// - 後: 最初のプロセスの核
    pub(crate) fn root_core(&self) -> Option<&Core> {
        if self.core.process == self.procs.root {
            Some(&self.core)
        } else {
            self.procs.parked.get(&self.procs.root).map(|parked| &parked.core)
        }
    }

    /// 全てのプロセスの核 (動いているもの、休んでいるもの)。
    ///
    /// # 契約
    /// - 後: 動いているプロセスの核、続いて休んでいるプロセスの核 @test(sake::guests enumthread::the_default_host_matches_windows)
    pub(crate) fn cores(&self) -> impl Iterator<Item = &Core> {
        core::iter::once(&self.core).chain(self.procs.parked.values().map(|parked| &parked.core))
    }

    /// `process` の核 (動いていても休んでいても)。
    ///
    /// # 契約
    /// - 拒む: 状態が無ければ `None`
    /// - 後: `process` の核
    pub(crate) fn core_of(&self, process: ProcessId) -> Option<&Core> {
        if self.core.process == process {
            Some(&self.core)
        } else {
            self.procs.parked.get(&process).map(|parked| &parked.core)
        }
    }

    /// 回収されたプロセスの状態を捨てる。動いていれば最初のプロセスへ入れ替えてから捨てる。
    ///
    /// # 契約
    /// - 拒む: 最初のプロセスなら内部の不変条件の違反 (何も変えない)
    /// - 後: `process` の状態が無く、終了コードと CPU の割り当てを覚える @test(sake::guests childproc::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 最初のプロセスへ入れ替えた後で止まる
    pub(crate) fn forget_process(&mut self, process: ProcessId) -> Result<(), End> {
        if process == self.procs.root {
            return Err(state("最初のプロセスの状態は捨てない"));
        }
        let root = self.procs.root;
        if self.core.process == process {
            self.switch_to(root)?;
        }
        self.user32.raw_inputs.remove(&process);
        if let Some(parked) = self.procs.parked.remove(&process) {
            self.procs.ended.insert(process, Ended { code: parked.core.exit.unwrap_or(0), affinity: parked.core.records.fresh().mask() });
        }
        Ok(())
    }
}

impl Windows {
    /// 終わるプロセスのハンドルのうち、システム全体の名前空間に数えたもの (イベント・セマフォ・mutex・写像) を閉じたと数え、パイプの端を閉じ、写像の見え方を外したと数え、
    /// 見張っていたディレクトリの変化の通知と、動いている周期のタイマを表から消す。保持は kome がプロセスの終わりに放す。
    ///
    /// # 契約
    /// - 拒む: 名前空間に登録の無いハンドルなら内部の不変条件の違反
    /// - 後: 各ハンドルの数を一つずつ減らし、最後のハンドルなら名前を消す (mutex は状態も消す)。写像は、ハンドルも見え方もどのプロセスにも無くなれば表から外して実体の参照を放す (guest/sharemap.golden の kept.*・view.*・orphan.*)。他のプロセスが開いたものは残る。このプロセスの変化の通知と周期のタイマは表に無い @test(sake::guests childproc::the_default_host_matches_windows) @test(sake::guests chgchild::the_default_host_matches_windows)
    /// - 変える: env, self.core, self.kernel32
    /// - 失敗: 変えうる env, self.core, self.kernel32 — 途中まで数えて止まる
    pub(super) fn close_shared_at_exit(&mut self, env: &mut Env<'_>) -> Result<(), End> {
        use super::kernel32::objects::Closed;
        self.core.watches.forget(self.core.process);
        self.core.cycles.forget(self.core.process);
        for index in 0..self.core.handles.slot_count() {
            let Some(object) = self.core.handles.slot(index) else { continue };
            if let Object::Pipe(end) = object {
                super::kernel32::pipe::close(&mut self.kernel32, env, end)?;
            }
            match exit_count(&object) {
                Some(Shared::Mutex(key)) => match self.kernel32.objects.closed(Shared::Mutex(key))? {
                    Closed::Open => {}
                    Closed::Last => drop(self.kernel32.mutexes.table.remove(&key)),
                },
                Some(Shared::Section(key)) => match self.kernel32.objects.closed(Shared::Section(key))? {
                    Closed::Open => {}
                    Closed::Last => {
                        if let Some(unused) = self.kernel32.mappings.handles_closed(key)? {
                            mapping::release(env, unused)?;
                        }
                    }
                },
                Some(shared @ (Shared::Event(_) | Shared::Semaphore(_))) => drop(self.kernel32.objects.closed(shared)?),
                None => {}
            }
        }
        for view in self.kernel32.allocations.values().filter_map(|allocation| allocation.mapped_view()) {
            if let Some(unused) = self.kernel32.mappings.view_removed(view.section)? {
                mapping::release(env, unused)?;
            }
        }
        Ok(())
    }

    /// `process` の終了コード。動いていれば `None`。
    ///
    /// # 契約
    /// - 拒む: 状態も終了の記録も無いプロセスなら内部の不変条件の違反
    /// - 後: 状態があればその終了コード (動いていれば `None`)、回収されていれば覚えた終了コード @test(sake::guests childproc::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 終了コードはどの値でも (覚えた値を返すだけ)
    #[flux_rs::spec(fn(&Self, ProcessId) -> Result<Option<u32>, End>)]
    pub(crate) fn process_exit_code(&self, process: ProcessId) -> Result<Option<u32>, End> {
        match self.core_of(process) {
            Some(core) => Ok(core.exit),
            None => self.procs.ended.get(&process).map(|ended| Some(ended.code)).ok_or(state("終了の記録の無いプロセス")),
        }
    }

    /// `process` を走らせてよい CPU。終わったプロセスは終わったときのもの。
    ///
    /// # 契約
    /// - 拒む: 状態も終了の記録も無いプロセスなら内部の不変条件の違反
    /// - 後: 最後に [`Windows::confine_process`] で置いたマスク (置いていなければ見せる CPU の全て) @test(sake::guests termproc::the_default_host_matches_windows)
    pub(in crate::win) fn process_affinity(&self, process: ProcessId) -> Result<Mask, End> {
        match self.core_of(process) {
            Some(core) => Ok(core.records.fresh().mask()),
            None => self.procs.ended.get(&process).map(|ended| ended.affinity).ok_or(state("終了の記録の無いプロセス")),
        }
    }

    /// 動いている `process` と、その全てのスレッドを走らせてよい CPU を `mask` にする。
    ///
    /// # 契約
    /// - 拒む: 状態の無いプロセスなら内部の不変条件の違反
    /// - 後: `process` の新しいスレッドと今のスレッドの割り当てが `mask` @test(sake::guests termproc::the_default_host_matches_windows) @test(sake::guests kernmisc::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(in crate::win) fn confine_process(&mut self, process: ProcessId, mask: Mask) -> Result<(), End> {
        if self.core.process == process {
            self.core.records.confine(mask);
            return Ok(());
        }
        let Some(parked) = self.procs.parked.get_mut(&process) else { return Err(state("状態の無いプロセス")) };
        parked.core.records.confine(mask);
        Ok(())
    }

    /// `process` の最初のスレッド (ID はプロセス ID から決まる) の終了コード。動いていれば `None`。
    ///
    /// # 契約
    /// - 拒む: 状態も終了の記録も無いプロセスなら内部の不変条件の違反
    /// - 後: スレッドの記録に終了コードがあればそれ、プロセスが終わっていればプロセスの終了コード (プロセスの終わりで終えたスレッド)、
    ///   他は `None` (guest/childproc.golden の exitthread.after) @test(sake::guests childproc::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号と終了コードはどの値でも (覚えた値を返すだけ)
    #[flux_rs::spec(fn(&Self, ProcessId) -> Result<Option<u32>, End>)]
    pub(crate) fn main_thread_exit_code(&self, process: ProcessId) -> Result<Option<u32>, End> {
        let recorded = self.core_of(process).and_then(|core| core.records.code(super::main_thread_id(core.pid)).ok().flatten());
        match recorded {
            Some(code) => Ok(Some(code)),
            None => self.process_exit_code(process),
        }
    }
}

/// 終わる子のプロセスのハンドルの中身 `object` のうち、システム全体の名前空間に数えたもの。
///
/// # 契約
/// - 拒む: 名前空間に数えないものは `None` @kani(procs_exit_count)
/// - 後: イベント・セマフォ・mutex・写像はその名前空間の項目 @kani(procs_exit_count) @test(sake::guests childproc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 中身はどの値でも (種類を見るだけ)
#[flux_rs::spec(fn(&Object) -> Option<Shared>)]
pub(super) const fn exit_count(object: &Object) -> Option<Shared> {
    match *object {
        Object::Event(signal) => Some(Shared::Event(signal)),
        Object::Semaphore(signal) => Some(Shared::Semaphore(signal)),
        Object::Mutex(key) => Some(Shared::Mutex(key)),
        Object::Section(key, _) => Some(Shared::Section(key)),
        Object::Null
        | Object::Pipe(_)
        | Object::ConsoleOutput(_)
        | Object::File(_)
        | Object::Thread(_)
        | Object::Key(..)
        | Object::Desktop
        | Object::Station
        | Object::Process(_)
        | Object::Timer(_)
        | Object::Change(_) | Object::Port(_)
        | Object::ChildProcess(_)
        | Object::ChildThread(_)
        | Object::Token(_)
        | Object::Socket(_)
        | Object::Snapshot(_) => None,
    }
}

#[cfg(kani)]
mod proofs;
