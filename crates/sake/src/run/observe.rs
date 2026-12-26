//! 実行統括の時系列の計測点: 画面・音・入力・資源の量・API の引数と戻り値・停止・実装していない
//! import・翻訳の数を、実行器が持つ計測器 ([`super::Metered`]) へ伝える。
//!
//! どの関数も [`Executor::METERED`] が偽の実行器では何もしない (定数なので、計測しない実行では
//! 呼び出しごと消える)。出来事を組み立てるのは、計測するときだけである。

use crate::win::leaf::Leaves;
use sake_num::{Absent, Clamped, OrAbsent as _};
use sake_ordered::BTreeMap;

use kome::ThreadId;
use sake_cpu::{Cpu, Reg};
use sake_meter::{Event, Gauge, Gauges, InputKind, Returned};

use super::{Executor, Runtime, sample};
use crate::end::{End, Unsupported};
use crate::guest::Va;
use crate::host::{Host, InputEvent, Output, Sound};
use crate::mem::Memory;
use crate::win::Windows;

/// 資源の量を記録する仮想の時刻の間隔 (ナノ秒)。
pub(super) const GAUGE_EVERY_NS: u64 = 100_000_000;

/// 計測の途中の状態。
#[derive(Debug, Default)]
pub(super) struct Observed {
    /// 次に資源の量を記録する仮想の時刻。
    next_gauge_ns: u64,
    /// 音の出力装置ごとの、前に見た止まった回数。
    starved: BTreeMap<u32, u64>,
    /// 止まった回数の合計 (閉じた装置の分も含む)。
    starved_total: u64,
    /// 停止の出来事を伝えた。
    stop_noted: bool,
    /// 最後に取ったゲストの呼び出しの連なりの標本 ([`super::metered`] の標本の間隔を守る)。
    pub(super) last_sample: Option<LastSample>,
}

/// 最後に取った標本。実行は API の出入りごとに短く分かれるので、標本は実行の区切りごとではなく、同じ
/// スレッドが間隔の命令を実行するたびに取り直す。間の実行は最後の標本の連なりの枠に入れる。
#[derive(Debug)]
pub(super) struct LastSample {
    /// 標本を取ったスレッド。
    pub(super) thread: ThreadId,
    /// 標本を取ってから、そのスレッドが実行した命令の数。
    pub(super) since: u64,
    /// 読んだ呼び出しの連なり (外側から)。
    pub(super) frames: Vec<sake_meter::Frame>,
}

/// 引数を読んだ API の呼び出し (戻り方を見るまで持つ)。
pub(super) struct Captured {
    module: &'static str,
    name: &'static str,
    /// 戻り先。
    ret: u32,
    /// すぐ戻ったときの ESP。
    esp_after: u32,
    args: Vec<u32>,
}

/// 入力の種類。
///
/// # 契約
/// - 後: 入力の種類 (ボタンとキーと文字は押したか離したか) @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
const fn input_kind(event: &InputEvent) -> InputKind {
    match event {
        InputEvent::Move { .. } => InputKind::Move,
        InputEvent::Button { down: true, .. } => InputKind::ButtonDown,
        InputEvent::Button { down: false, .. } => InputKind::ButtonUp,
        InputEvent::Wheel { .. } => InputKind::Wheel,
        InputEvent::Key { down: true, .. } | InputEvent::Text { down: true, .. } => InputKind::KeyDown,
        InputEvent::Key { down: false, .. } | InputEvent::Text { down: false, .. } => InputKind::KeyUp,
        InputEvent::Focus { .. } => InputKind::Focus,
        InputEvent::Ime(_) => InputKind::Ime,
        InputEvent::Restore => InputKind::Restore,
    }
}

/// 出力の出来事と、その仮想の時刻。音楽を鳴らし始めたこと、流れを閉じたこと、大きさは出来事にしない。
///
/// # 契約
/// - 拒む: 枠か、音楽を鳴らし始めたか、音の流れの速さを変えたか閉じたか、大きさを変えた出力か HTML の部品の変化なら `None`
/// - 後: 画面は見せた時刻の画面の出来事、音を開いたら形式 (一秒のバイト数は周波数 × チャンネル × バイト)、鳴らしたら鳴らし終えた時刻とバイト数 @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
///
/// 篩型で絞らない: 時刻はどの値でも (写すだけ)
fn output_event(output: &Output, now_ns: u64) -> Option<(u64, Event)> {
    match output {
        Output::Frame(frame) => Some((frame.at.nanos(), Event::Frame { window: frame.window, width: frame.width, height: frame.height })),
        Output::Sound(Sound::Open { stream, format }) => {
            let bytes_per_second = format.rate.saturating_mul(u32::from(format.channels)).saturating_mul(u32::from(format.sample.bytes()));
            Some((now_ns, Event::SoundOpen { stream: stream.0, rate: format.rate, bytes_per_second }))
        }
        Output::Sound(Sound::Play { stream, at, bytes }) => Some((at.nanos(), Event::Sound { stream: stream.0, bytes: u32::clamped(bytes.len()) })),
        Output::Sound(Sound::Music { .. } | Sound::Speed { .. } | Sound::Close { .. } | Sound::Volume { .. })
        // 枠は画面と同じ present で出るので、出来事は画面の一つにする。
        | Output::Border(_)
        | Output::Page(_) => None,
    }
}

impl<H: Host, X: Executor, L: Leaves> Runtime<H, X, L> {
    /// 仮想の時刻 `at_ns` の出来事 `event` を計測器へ伝える。
    ///
    /// # 契約
    /// - 後: 計測する実行器なら計測器へ伝える。他は何もしない @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
    /// - 変える: self.executor
    ///
    /// 篩型で絞らない: 時刻はどの値でも (記録するだけ)
    #[flux_rs::spec(fn(&mut Self, u64, Event))]
    fn note_at(&mut self, at_ns: u64, event: Event) {
        if !X::METERED {
            return;
        }
        if let Some(meter) = self.executor.meter() {
            meter.event(at_ns, event);
        }
    }

    /// 互換層が出した、まだ渡していない出力 (画面と音) を出来事として伝える。
    ///
    /// # 契約
    /// - 後: 計測する実行器なら、出力ごとに output_event の出来事を出した順に伝える @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
    /// - 変える: self.executor
    pub(super) fn note_outputs(&mut self) {
        if !X::METERED || self.outputs.is_empty() {
            return;
        }
        let now_ns = self.kernel.now().nanos();
        let events: Vec<(u64, Event)> = self.outputs.iter().filter_map(|output| output_event(output, now_ns)).collect();
        for (at_ns, event) in events {
            self.note_at(at_ns, event);
        }
    }

    /// 互換層へ渡す入力を出来事として伝える。
    ///
    /// # 契約
    /// - 後: 計測する実行器なら、今の仮想の時刻に入力の種類を伝える @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
    /// - 変える: self.executor
    pub(super) fn note_input(&mut self, event: &InputEvent) {
        if !X::METERED {
            return;
        }
        let at_ns = self.kernel.now().nanos();
        self.note_at(at_ns, Event::Input(input_kind(event)));
    }

    /// 音の出力装置が止まった回数が増えていたら、増えた分だけ止まった出来事を伝える。資源の量を記録する
    /// 時刻を過ぎていたか `force` なら、資源の量も伝える。
    ///
    /// # 契約
    /// - 後: 計測する実行器なら、前に見た回数より増えた装置ごとに増えた数だけ止まった出来事を伝え、`force` か記録の時刻を過ぎていれば資源の量 (ハンドル・kome の資源・実体・翻訳の数・止まった回数の合計) を伝えて次の記録の時刻を GAUGE_EVERY_NS 先にする @test(a_profiled_run_records_gauges_and_sound_starvation)
    /// - 変える: self.executor, self.observed
    pub(super) fn note_progress(&mut self, win: &Windows, force: bool) {
        if !X::METERED {
            return;
        }
        let now_ns = self.kernel.now().nanos();
        let starved = win.sound_starved(&mut self.lent_env().1);
        for (stream, count) in starved {
            let seen = self.observed.starved.insert(stream, count).absent(Absent::Unset, 0);
            for _ in seen..count {
                self.observed.starved_total = self.observed.starved_total.saturating_add(1);
                self.note_at(now_ns, Event::SoundStarved { stream });
            }
        }
        if !force && now_ns < self.observed.next_gauge_ns {
            return;
        }
        self.observed.next_gauge_ns = now_ns.saturating_add(GAUGE_EVERY_NS);
        let census = self.kernel.census();
        let counts = self.executor.counts().absent_default(Absent::Unset);
        let wide = |count: usize| u64::clamped(count);
        let gauges = Gauges::default()
            .with(Gauge::Handles, wide(win.open_handles()))
            .with(Gauge::Threads, u64::from(census.threads()))
            .with(Gauge::Objects, u64::from(census.objects()))
            .with(Gauge::Timers, u64::from(census.timers()))
            .with(Gauge::Ios, u64::from(census.ios()))
            .with(Gauge::Backings, wide(self.backings.len()))
            .with(Gauge::GuestBytes, self.backings.total_bytes())
            .with(Gauge::Translated, counts.translated)
            .with(Gauge::Invalidated, counts.invalidated)
            .with(Gauge::Compiled, counts.compiled)
            .with(Gauge::Interpreted, counts.interpreted)
            .with(Gauge::SoundStarved, self.observed.starved_total);
        self.note_at(now_ns, Event::Gauges(gauges));
    }

    /// 境界の入口 `addr` で止まった `cpu` の呼び出しが、計測器が引数を求める API なら、引数と戻り先を読む。
    ///
    /// # 契約
    /// - 前: `cpu` は境界の入口 `addr` で止まったスレッドの状態 @caller
    /// - 拒む: 計測しない、API の入口でない、計測器が求めない、スタックを読めなければ `None`
    /// - 後: API のモジュールと名前、戻り先、すぐ戻ったときの ESP、スタックの引数 @test(captured_calls_carry_arguments_and_results)
    /// - 変える: self.backings, self.executor, self.region
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &Windows, &Cpu, u32) -> Option<Captured>)]
    pub(super) fn call_begin(&mut self, win: &Windows, cpu: &Cpu, addr: u32) -> Option<Captured> {
        if !X::METERED {
            return None;
        }
        let (module, name, count) = win.call_spec(addr)?;
        if !self.executor.meter()?.wants_args(module, name) {
            return None;
        }
        let esp = cpu.reg(Reg::Esp);
        let mut memory = Memory::new(&self.kernel, win.process(), &mut self.backings, &mut self.region);
        let ret = memory.read_u32(Va::new(esp)).ok()?;
        let mut args = Vec::with_capacity(usize::from(count));
        for index in 1..=u32::from(count) {
            args.push(memory.read_u32(Va::new(esp.wrapping_add(index.wrapping_mul(4)))).ok()?);
        }
        let esp_after = esp.wrapping_add(4u32.wrapping_mul(u32::from(count).wrapping_add(1)));
        Some(Captured { module, name, ret, esp_after, args })
    }

    /// 引数を読んだ呼び出し `call` の戻り方を見て、呼び出しの出来事を伝える。
    ///
    /// # 契約
    /// - 前: `call` は `thread` の今の呼び出しの call_begin の結果 @caller
    /// - 後: スレッドが戻り先にいて ESP が引数を捨てた位置なら EAX と最後のエラー (読めなければ無し)、他はすぐ戻らなかったとして、呼び出しの出来事を伝える @test(captured_calls_carry_arguments_and_results)
    /// - 変える: self
    pub(super) fn call_end(&mut self, win: &Windows, thread: ThreadId, call: Captured) {
        if !X::METERED {
            return;
        }
        let returned = match win.cpu(thread) {
            Some(cpu) if cpu.eip == call.ret && cpu.reg(Reg::Esp) == call.esp_after => Returned::Value { eax: cpu.reg(Reg::Eax), last_error: win.last_error_of(&mut self.env(), thread).ok() },
            Some(_) | None => Returned::Later,
        };
        let at_ns = self.kernel.now().nanos();
        self.note_at(at_ns, Event::Call { module: call.module, name: call.name, caller: call.ret, args: call.args, returned });
    }

    /// スレッド `thread` が `end` で実行を止めた。止まった位置とゲストの呼び出しの連なりを伝える。
    ///
    /// # 契約
    /// - 前: `cpu` は止まったときのスレッドの状態 @caller
    /// - 後: 計測する実行器なら、止まった位置・終わり方・呼び出しの連なり (標本と同じ読み方) の停止の出来事を伝え、伝えた印を付ける @test(an_unsupported_stop_names_its_caller_stack)
    /// - 変える: self.backings, self.executor, self.images, self.observed, self.region
    pub(super) fn note_stop(&mut self, win: &Windows, thread: ThreadId, cpu: &Cpu, end: &End) {
        if !X::METERED {
            return;
        }
        if self.images.len() != win.image_count() {
            self.images = win.image_ranges();
        }
        let stack = {
            let mut memory = Memory::new(&self.kernel, win.process(), &mut self.backings, &mut self.region);
            sample::stop_stack(cpu, &mut memory, &self.images, win.thread_start(thread), |addr| win.gate_frame(addr))
        };
        let at_ns = self.kernel.now().nanos();
        self.note_at(at_ns, Event::Stop { eip: cpu.eip, reason: format!("{end:?}"), stack });
        self.observed.stop_noted = true;
    }

    /// 位置と呼び出しの連なりの無い停止を伝える。起動 (イメージと DLL を置く・結ぶ) で止まった実行は互換層が
    /// できる前なのでこれで伝え (記録の終わり方を「記録に無い」にしない)、停止を伝えずに終えた実行も終わりにこれで伝える。
    ///
    /// # 契約
    /// - 後: 計測する実行器なら、位置 0 と呼び出しの連なり無しで停止を伝え、伝えた印を付ける @test(a_start_failure_is_the_end_of_the_profile) @test(missing_imports_are_listed_before_the_first_one_is_called)
    /// - 変える: self.executor, self.observed
    pub(super) fn note_bare_stop(&mut self, end: &End) {
        if !X::METERED {
            return;
        }
        let at_ns = self.kernel.now().nanos();
        self.note_at(at_ns, Event::Stop { eip: 0, reason: format!("{end:?}"), stack: Vec::new() });
        self.observed.stop_noted = true;
    }

    /// 実行を終える前に、最後の資源の量、(まだなら) 停止、実装していない import、翻訳の数と実行の数を伝える。
    ///
    /// # 契約
    /// - 後: 計測する実行器なら、資源の量を (終了したなら期限が来ていたときだけ) 伝え、停止を伝えていなければ位置 0 と呼び出しの連なり無しで伝え、実装していない import を (終わり方がその import の呼び出しなら呼ばれたとして) 全て伝え、翻訳の数と命令の数とゲストのメモリの最大を数として伝える @test(missing_imports_are_listed_before_the_first_one_is_called)
    /// - 変える: self.executor, self.observed
    pub(super) fn note_end(&mut self, win: &Windows, end: &End) {
        if !X::METERED {
            return;
        }
        // 終了したプロセスは資源を返し終えているので、最後の資源の量は終了の前の標本のまま (漏れを読めるように)。
        self.note_progress(win, !matches!(end, End::Exited { .. }));
        if !self.observed.stop_noted {
            self.note_bare_stop(end);
        }
        let called = if let End::Unsupported(Unsupported::Import { module, symbol }) = end { Some((module.as_str(), symbol.as_str())) } else { None };
        let counts = self.executor.counts();
        let (steps, peak) = (self.state.steps, self.backings.peak_bytes());
        let Some(meter) = self.executor.meter() else { return };
        for (module, symbol) in win.missing_imports() {
            meter.missing(&module, &symbol, called == Some((module.as_str(), symbol.as_str())));
        }
        if let Some(counts) = counts {
            for (key, value) in counts.named() {
                meter.stat(key, value);
            }
        }
        meter.stat("run.steps", steps);
        meter.stat("run.peak_guest_bytes", peak);
    }
}
