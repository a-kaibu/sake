//! winmm の waveOut: 仮想の出力装置 ([`device`]) と、開いた装置ごとの通知の仕方と通知の
//! スレッド。関数は [`api`]。
//!
//! 開いた装置ごとに、Windows の winmm と同じく通知のためのスレッド (ゲストから見える一つの
//! スレッド) を作る。そのスレッドは装置の知らせ (送り出し・再開・閉じる) か次のバッファの返る
//! 時刻まで待ち、起きたら装置を今まで進めて、返ったバッファに印を付けて通知する
//! (CALLBACK_FUNCTION の手続きはこのスレッドで呼ぶ)。

#[cfg(flux)]
extern crate flux_core;

pub mod cases;
pub mod api;
pub mod device;
pub mod errortext;
mod mcitext;
pub mod joystick;
pub mod mci;
mod mcicommand;
pub mod mcimovie;
mod mcistring;
pub(crate) mod mciwave;
pub mod mixer;
mod movie;
pub mod mmio;
mod needs;
pub mod timer;
mod volume;
mod waveinfo;
pub mod wasapi;

#[cfg(kani)]
mod proofs;

use sake_user32::desk::Desk;
use sake_save::Save;
use sake_ordered::BTreeMap;
use std::collections::VecDeque;

use kome::{ObjectId, ProcessId, ThreadId};

use sake::end::End;
use sake::host::{Output, Sound, SoundStream};
use sake::win::api::At;
use sake::win::companions::Deed;
use sake::win::ctx::{Ctx, DllState};
use sake::win::leaf::{Aggregation, Class, Continues, Hooks, Loans, Maker, Reads, Waits, enter};
use sake::win::ole32::com::guid;
use sake::win::args::Hwnd;
use sake::win::{Env, Reply, Windows, state};
use self::device::Device;
use self::needs::Service;

/// 通知の仕方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Notify {
    /// 通知しない (CALLBACK_NULL)。
    #[save(1)]
    Nothing,
    /// イベントを知らせる (CALLBACK_EVENT)。
    #[save(2)]
    Event(#[save(1)] ObjectId),
    /// ウィンドウへ投函する (CALLBACK_WINDOW)。
    #[save(3)]
    Window(#[save(1)] Hwnd),
    /// 手続きを呼ぶ (CALLBACK_FUNCTION)。
    #[save(4)]
    Function {
        /// 手続き。
        #[save(1)]
        proc_addr: u32,
        /// 手続きへ渡す値。
        #[save(2)]
        instance: u32,
    },
}

/// 開いた装置。
#[derive(Debug, Save)]
pub struct Wave {
    /// 仮想の装置。
    #[save(1)]
    pub device: Device,
    /// 開いたときの先 (番号 0 か WAVE_MAPPER)。
    #[save(2)]
    route: waveinfo::Route,
    /// 通知の仕方。
    #[save(3)]
    pub notify: Notify,
    /// 通知のスレッド。
    #[save(4)]
    pub service: ThreadId,
    /// 通知のスレッドを起こす資源。
    #[save(5)]
    pub wake: ObjectId,
    /// 通知のスレッドが呼ぶ手続きの引数 (メッセージ、param1)。呼ぶ順。
    #[save(6)]
    pub calls: VecDeque<(u32, u32)>,
    /// 閉じた (通知のスレッドは手続きから戻ったら終わる)。
    #[save(7)]
    pub closed: bool,
}

/// 開いた装置の全て。
#[derive(Debug, Default, Save)]
pub struct Winmm {
    /// HWAVEOUT から装置へ。
    #[save(1)]
    pub waves: BTreeMap<u32, Wave>,
    /// 通知のスレッドから HWAVEOUT へ。
    #[save(2)]
    pub services: BTreeMap<ThreadId, u32>,
    /// マルチメディアの時計 ([`timer`])。
    #[save(3)]
    pub timers: timer::Timers,
    /// MCI ([`mci`])。
    #[save(4)]
    pub mci: mci::Mci,
    /// 動画の装置 ([`mcimovie`])。
    #[save(5)]
    pub movies: mcimovie::Movies,
    /// WAVE の装置 ([`mciwave`])。
    #[save(6)]
    pub(crate) decks: mciwave::WaveDecks,
    /// ミキサー ([`mixer`])。
    #[save(7)]
    pub mixers: mixer::Mixers,
    /// メモリの上の RIFF のファイル ([`mmio`])。
    #[save(8)]
    pub mmio: mmio::Mmio,
    /// プロセスの音の大きさ ([`volume`])。
    #[save(9)]
    loudness: volume::Loudness,
    /// 音の終端と WASAPI ([`wasapi`])。
    #[save(10)]
    pub audio: wasapi::Audio,
    /// 次の HWAVEOUT。
    #[save(11)]
    next: u32,
    /// 装置の数を尋ねたか。
    #[save(12)]
    counted: bool,
}

/// 最初の HWAVEOUT。
const FIRST_WAVE: u32 = 0x0000_C001;

/// 装置の数を尋ねる: 数えたことがあるか `counted`、次の HWAVEOUT の番号 `next` (0 なら装置を開いたことが無い)。
///
/// # 契約
/// - 後: 初めの問い合わせで、装置を開いたことが無ければ真。以後は偽 @kani(winmm_first_count) @test(sake::guests oncewavein::the_default_host_matches_windows)
/// - 変える: counted
///
/// 篩型で絞らない: 番号はどの値でも (0 と比べるだけ)
#[flux_rs::spec(fn(&mut bool, u32) -> bool)]
const fn first_count(counted: &mut bool, next: u32) -> bool {
    !core::mem::replace(counted, true) && next == 0
}

impl Winmm {
    /// 裏のスレッド `thread` の種類。
    ///
    /// # 契約
    /// - 拒む: winmm のスレッドでなければ `None`
    /// - 後: スレッドの表が分ける種類 @test(sake::guests mmtimer::the_default_host_matches_windows) @test(sake::guests mcivideo::the_default_host_matches_windows)
    fn service_of(&self, thread: ThreadId) -> Option<Service> {
        if self.timers.serves(thread) {
            Some(Service::Timer)
        } else if self.movies.serves(thread) {
            Some(Service::Movie)
        } else {
            self.services.contains_key(&thread).then_some(Service::Wave)
        }
    }

    /// 開いている HWAVEOUT があるか。
    ///
    /// # 契約
    /// - 後: 閉じていない装置が一つでもあれば真 @test(sake::guests waveinfo::the_default_host_matches_windows)
    fn any_open(&self) -> bool {
        self.waves.values().any(|wave| !wave.closed)
    }

    /// 装置の数を尋ねる。装置をまだ数えても開いてもいなかったかを答える。
    ///
    /// # 契約
    /// - 後: [`first_count`] の答え @test(sake::guests oncewavein::the_default_host_matches_windows)
    /// - 変える: self.counted
    #[flux_rs::spec(fn(&mut Self) -> bool)]
    const fn count(&mut self) -> bool {
        first_count(&mut self.counted, self.next)
    }

    /// 新しい HWAVEOUT の値。
    ///
    /// # 契約
    /// - 拒む: 値を使い切った (次の値があふれる) なら `None` で何も変えない
    /// - 後: 新しい HWAVEOUT の値 (初めは FIRST_WAVE、以後 2 ずつ増える) @test(the_audio_scenario_matches_windows)
    /// - 変える: self.next
    /// - 失敗: 何も変えない @test(the_audio_scenario_matches_windows)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self) -> Option<u32>)]
    pub fn take_handle(&mut self) -> Option<u32> {
        let handle = if self.next == 0 { FIRST_WAVE } else { self.next };
        self.next = handle.checked_add(2)?;
        Some(handle)
    }
}

sake::win::leaf::leaf!(Winmm, Winmm, continues mmio::run::Job, over Desk, reads READS, interfaces &wasapi::vtables::INTERFACES, classes &CLASSES, hooks HOOKS);

impl Continues for Winmm {
    fn returned(ctx: &mut Ctx<'_, '_, Self>, job: mmio::run::Job, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
        mmio::run::returned(ctx, job, result, contents)
    }
}

/// CLSID_MMDeviceEnumerator {BCDE0395-E52F-467C-8E3D-C4579291692E}。
const CLSID_MM_DEVICE_ENUMERATOR: [u8; 16] = guid(0xBCDE_0395, 0xE52F, 0x467C, [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E]);

/// CoCreateInstance で作れるクラス。
static CLASSES: [Class; 1] = [
    Class { ids: &[CLSID_MM_DEVICE_ENUMERATOR], deed: Deed::SoundEnumerator, aggregation: Aggregation::Unmeasured, make: Maker(|loans, process, at, api, iid| wasapi::activate(&mut enter(loans, process, at)?, api, iid)) },
];

/// MCI の動画と WAVE のファイルの読み込みの続き。
const READS: Reads = Reads {
    settled: |loans, process, at, finished| {
        let ctx = &mut enter::<Winmm>(loans, process, at)?;
        if ctx.dll().decks.loading(finished.io) { mciwave::settled(ctx, finished) } else { mcimovie::settled(ctx, finished) }
    },
    resumed: Some(|loans, process, at, io| {
        let ctx = &mut enter::<Winmm>(loans, process, at)?;
        if ctx.dll().decks.loading(io) { mciwave::resumed(ctx, io).map(Some) } else { Ok(None) }
    }),
    forget: |loans, win, io| {
        let winmm = borrowed(loans, win.process())?;
        winmm.decks.forget_read(io);
        winmm.movies.forget_read(io);
        Ok(())
    },
};

/// 本体の出来事を受ける関数。
const HOOKS: Hooks = Hooks {
    serve: Some(serve),
    release_host: Some(release_host),
    starved: Some(|loans, process| match Winmm::lend(loans, process) {
        Some((winmm, _, _)) => winmm.waves.iter().map(|(handle, wave)| (*handle, wave.device.starved())).collect(),
        None => Vec::new(),
    }),
    waits: Some(Waits {
        woken: |loans, process, at, _| mciwave::woken(&mut enter(loans, process, at)?),
        forget: |loans, win, thread| {
            borrowed(loans, win.process())?.decks.forget_wait(thread);
            Ok(())
        },
    }),
    ..Hooks::NONE
};

/// `loans` から借りた、プロセス `process` の状態。
fn borrowed<'l>(loans: &'l mut Loans<'_>, process: ProcessId) -> Result<&'l mut Winmm, End> {
    Ok(Winmm::lend(loans, process).ok_or(state("winmm の状態"))?.0)
}

/// 裏のスレッド `thread` の一回分。winmm のスレッドでなければ `None`。
///
/// # 契約
/// - 拒む: スレッドの種類ごとの処理の拒むもの
/// - 後: 時計・映像・装置の通知のスレッドの一回分の答え @test(sake::guests mmtimer::the_default_host_matches_windows) @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: loans, win, env
/// - 失敗: 変えうる loans, win, env — 待ちを登録する途中で止まる
fn serve(loans: &mut Loans<'_>, (win, env): (&mut Windows, &mut Env<'_>), thread: ThreadId) -> Result<Option<Reply>, End> {
    let Some(service) = borrowed(loans, win.process())?.service_of(thread) else { return Ok(None) };
    let eip = service.gate(win)?;
    let ctx = &mut enter(loans, (win, env), At { thread, eip })?;
    match service {
        Service::Timer => timer::serve(ctx),
        Service::Movie => mcimovie::serve(ctx),
        Service::Wave => api::serve(ctx),
    }
    .map(Some)
}

/// 実行かプロセスが終わるので、開いている音の流れを全て閉じる。二度目は何もしない。
///
/// # 契約
/// - 後: 開いている音の流れを一度だけ閉じる知らせを出す @test(a_step_limit_anywhere_returns_every_host_file)
/// - 変える: loans, env
fn release_host(loans: &mut Loans<'_>, process: ProcessId, env: &mut Env<'_>) {
    let Some((winmm, _, _)) = Winmm::lend(loans, process) else { return };
    winmm.movies.release(env);
    winmm.audio.close(env);
    winmm.decks.release(env);
    for (handle, wave) in &mut winmm.waves {
        if !wave.closed {
            wave.closed = true;
            env.outputs.push(Output::Sound(Sound::Close { stream: SoundStream(*handle) }));
        }
    }
}

/// この DLL の関数の表。win/winmm/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &api::APIS,
    &errortext::APIS,
    &joystick::APIS,
    &mci::APIS,
    &mcicommand::APIS,
    &mcistring::APIS,
    &mixer::APIS,
    &mmio::APIS,
    &timer::APIS,
    &waveinfo::APIS,
];

impl sake::win::ctx::SetsLastError for Winmm {}
