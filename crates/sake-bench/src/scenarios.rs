//! 計数のシナリオと、その測り方。
//!
//! どのシナリオも偽のホスト (仮想の時計、決まった応答) で動かすので、同じビルドからは同じ数になる。
//! 一つのシナリオを二度動かす: 計測器なし ([`sake_meter::Off`]) で実行の数・翻訳の数・確保・ホストの
//! 境界を数え、記録器で段・kome の操作・API・入口ごとの回数と確保を数える (記録器の時計は読んだ回数を
//! 返すだけで、実時間を読まない)。

use sake::end::End;
use sake_host_fake::{Behavior, FakeHost};
use sake::run::{CodePage, Executor, Metered, Options, Outcome, Program, Reference, run_program};
use sake_meter::event::Gauge;
use sake_meter::experience::{Experience, Spread};
use sake_meter::profile::Profile;
use sake_meter::recorder::{Allocs, Clock, Recorder};
use sake_prof::alloc::Counting;
use sake_prof::cli::Engine;
use sake_wasm::TargetProfile;
use sake_wasm::dispatch::{Limits, Translator};
use sake_meter::jit::Stats;
use sake_wasmi::Wasmi;

use crate::synth;
use crate::table::Table;
use crate::tally::{Crossings, Tally};

/// 一つのシナリオ。
#[derive(Clone, Copy, Debug)]
pub struct Scenario {
    /// 表のシナリオの名前 (`ゲスト.実行器[.変種]`)。
    pub name: &'static str,
    /// 実行ファイル。
    pub exe: Exe,
    /// 偽のホストに置くファイル (C:\ の名前と内容)。
    pub files: &'static [(&'static str, &'static [u8])],
    /// 命令を実行するもの。
    pub engine: Engine,
    /// 一度の転送で運ぶ最大のバイト数 (`None` なら全てを一度に)。
    pub chunk: Option<u32>,
}

/// シナリオの実行ファイル。
#[derive(Clone, Copy, Debug)]
pub enum Exe {
    /// 試験のゲスト (sake-testkit がビルドしたもの)。
    Built(&'static [u8]),
    /// その場で組み立てる実行ファイル ([`crate::synth`])。
    Made(fn() -> Vec<u8>),
}

impl Exe {
    /// 実行ファイルの内容。
    ///
    /// # 契約
    /// - 後: Built ならその内容、Made なら組み立てた内容 @test(the_scenarios_of_shard_0_exit)
    #[must_use]
    pub fn bytes(self) -> std::borrow::Cow<'static, [u8]> {
        match self {
            Exe::Built(bytes) => std::borrow::Cow::Borrowed(bytes),
            Exe::Made(make) => std::borrow::Cow::Owned(make()),
        }
    }

    /// 動かす Windows の ANSI コードページ。
    ///
    /// # 契約
    /// - 後: 試験のゲストは golden と比べる試験と同じ 1252、組み立てるものは sake の既定 @test(the_scenarios_of_shard_0_exit)
    #[must_use]
    pub fn code_page(self) -> CodePage {
        match self {
            Exe::Built(_) => CodePage::Western,
            Exe::Made(_) => Options::default().code_page,
        }
    }
}

/// 縦断シナリオのゲストが読むファイル。
const HEADLESS_FILES: &[(&str, &[u8])] = &[("data.txt", sake_testkit::HEADLESS_DATA)];

/// シナリオ `name` の、ファイルを置かず全てを一度に運ぶ形。
///
/// # 契約
/// - 後: 名前 `name`、実行ファイル `exe`、実行器 `engine` の、ファイルも転送の区切りも無いシナリオ @test(the_scenarios_of_shard_0_exit)
const fn plain(name: &'static str, exe: &'static [u8], engine: Engine) -> Scenario {
    Scenario { name, exe: Exe::Built(exe), files: &[], engine, chunk: None }
}

/// 組み立てる実行ファイル `exe` を、ファイルを置かず一度に `chunk` バイトまで運ぶホストで動かすシナリオ。
///
/// # 契約
/// - 後: 名前 `name`、組み立てる実行ファイル `exe`、実行器 `engine`、転送の区切り `chunk` のシナリオ @test(the_scenarios_of_shard_0_exit)
const fn made(name: &'static str, exe: fn() -> Vec<u8>, engine: Engine, chunk: Option<u32>) -> Scenario {
    Scenario { name, exe: Exe::Made(exe), files: &[], engine, chunk }
}

/// 全てのシナリオ。名前は重ならない。
pub const SCENARIOS: [Scenario; 44] = [
    Scenario { name: "headless.reference", exe: Exe::Built(sake_testkit::HEADLESS), files: HEADLESS_FILES, engine: Engine::Reference, chunk: None },
    Scenario { name: "headless.baseline", exe: Exe::Built(sake_testkit::HEADLESS), files: HEADLESS_FILES, engine: Engine::Baseline, chunk: None },
    Scenario { name: "headless.optimizing", exe: Exe::Built(sake_testkit::HEADLESS), files: HEADLESS_FILES, engine: Engine::Optimizing, chunk: None },
    // 部分的な転送: 16 バイトずつ運ぶホストで、続きの要求が運ぶ量と確保を数える。
    Scenario { name: "headless.optimizing.chunk16", exe: Exe::Built(sake_testkit::HEADLESS), files: HEADLESS_FILES, engine: Engine::Optimizing, chunk: Some(16) },
    plain("compute.reference", sake_testkit::COMPUTE, Engine::Reference),
    plain("compute.baseline", sake_testkit::COMPUTE, Engine::Baseline),
    plain("compute.optimizing", sake_testkit::COMPUTE, Engine::Optimizing),
    plain("window.optimizing", sake_testkit::WINDOW, Engine::Optimizing),
    plain("gdi.optimizing", sake_testkit::GDI, Engine::Optimizing),
    plain("gui.optimizing", sake_testkit::GUI, Engine::Optimizing),
    plain("frame.optimizing", sake_testkit::FRAME, Engine::Optimizing),
    plain("audio.optimizing", sake_testkit::AUDIO, Engine::Optimizing),
    plain("input.optimizing", sake_testkit::INPUT, Engine::Optimizing),
    plain("ddraw.optimizing", sake_testkit::DDRAW, Engine::Optimizing),
    plain("crt.optimizing", sake_testkit::CRT, Engine::Optimizing),
    plain("heap.optimizing", sake_testkit::HEAP, Engine::Optimizing),
    // 固定費: 何もしない実行ファイルの、エンジンと実行時を作って終わるまでの命令の数。
    made("empty.baseline", synth::empty, Engine::Baseline, None),
    made("empty.optimizing", synth::empty, Engine::Optimizing, None),
    // 性能契約 (crate::contracts) の対: 回数だけ違う二つの実行の差が、一回ごとの定常の費用。
    made("ramloop.1x.baseline", synth::ram_loop::<{ synth::LOOP }>, Engine::Baseline, None),
    made("ramloop.2x.baseline", synth::ram_loop::<{ synth::LOOP * 2 }>, Engine::Baseline, None),
    made("ramloop.1x.optimizing", synth::ram_loop::<{ synth::LOOP }>, Engine::Optimizing, None),
    made("ramloop.2x.optimizing", synth::ram_loop::<{ synth::LOOP * 2 }>, Engine::Optimizing, None),
    made("floatloop.1x.optimizing", synth::float_loop::<{ synth::LOOP }>, Engine::Optimizing, None),
    made("floatloop.2x.optimizing", synth::float_loop::<{ synth::LOOP * 2 }>, Engine::Optimizing, None),
    made("floatsse.1x.optimizing", synth::sse_loop::<{ synth::LOOP }>, Engine::Optimizing, None),
    made("floatsse.2x.optimizing", synth::sse_loop::<{ synth::LOOP * 2 }>, Engine::Optimizing, None),
    made("floatpacked.1x.optimizing", synth::packed_loop::<{ synth::LOOP }>, Engine::Optimizing, None),
    made("floatpacked.2x.optimizing", synth::packed_loop::<{ synth::LOOP * 2 }>, Engine::Optimizing, None),
    made("apiloop.1x.optimizing", synth::api_loop::<{ synth::CALLS }>, Engine::Optimizing, None),
    made("apiloop.2x.optimizing", synth::api_loop::<{ synth::CALLS * 2 }>, Engine::Optimizing, None),
    made("gateloop.1x.optimizing", synth::gate_loop::<{ synth::CALLS }>, Engine::Optimizing, None),
    made("gateloop.2x.optimizing", synth::gate_loop::<{ synth::CALLS * 2 }>, Engine::Optimizing, None),
    made("peekloop.1x.optimizing", synth::peek_loop::<{ synth::CALLS }>, Engine::Optimizing, None),
    made("peekloop.2x.optimizing", synth::peek_loop::<{ synth::CALLS * 2 }>, Engine::Optimizing, None),
    made("sectionloop.1x.optimizing", synth::section_loop::<{ synth::CALLS }>, Engine::Optimizing, None),
    made("sectionloop.2x.optimizing", synth::section_loop::<{ synth::CALLS * 2 }>, Engine::Optimizing, None),
    made("allocloop.1x.optimizing", synth::alloc_loop::<{ synth::CALLS }>, Engine::Optimizing, None),
    made("allocloop.2x.optimizing", synth::alloc_loop::<{ synth::CALLS * 2 }>, Engine::Optimizing, None),
    made("writeloop.1x.optimizing", synth::write_loop::<{ synth::CALLS }>, Engine::Optimizing, None),
    made("writeloop.2x.optimizing", synth::write_loop::<{ synth::CALLS * 2 }>, Engine::Optimizing, None),
    made("write.quarter.whole", synth::writer::<{ synth::WRITE / 4 }>, Engine::Optimizing, None),
    made("write.quarter.chunk4k", synth::writer::<{ synth::WRITE / 4 }>, Engine::Optimizing, Some(4096)),
    made("write.full.whole", synth::writer::<{ synth::WRITE }>, Engine::Optimizing, None),
    made("write.full.chunk4k", synth::writer::<{ synth::WRITE }>, Engine::Optimizing, Some(4096)),
];

/// 名前 `name` のシナリオ。
///
/// # 契約
/// - 拒む: その名前のシナリオが無ければ `None` @test(every_scenario_has_a_distinct_name)
/// - 後: 名前が `name` のシナリオ @test(every_scenario_has_a_distinct_name)
#[must_use]
pub fn find(name: &str) -> Option<Scenario> {
    SCENARIOS.into_iter().find(|scenario| scenario.name == name)
}

/// 読んだ回数を返す時計 (記録器の時間を、実時間を読まずに決まった値にする)。
#[derive(Clone, Copy, Debug, Default)]
struct Ticks(u64);

impl Clock for Ticks {
    fn now_ns(&mut self) -> u64 {
        self.0 = self.0.saturating_add(1);
        self.0
    }
}

/// 計測器なしで動かした結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plain {
    /// 実行の結果。
    pub outcome: Outcome,
    /// 翻訳の内訳 (参照実行器なら `None`)。
    pub stats: Option<Stats>,
    /// 翻訳して置いたブロックの Wasm のバイト数 (終わったとき)。
    pub wasm_bytes: u64,
    /// ホストの境界。
    pub crossings: Crossings,
    /// 実行の間の確保の回数。
    pub allocs: u64,
    /// 実行の間の確保のバイト数。
    pub alloc_bytes: u64,
}

/// `scenario` の偽のホスト (数えるホストで包んだもの)。
///
/// # 契約
/// - 後: 転送の区切りが scenario.chunk で、scenario.files を置いた、何も数えていない偽のホスト @test(the_scenarios_of_shard_0_exit)
fn host(scenario: Scenario) -> Tally<FakeHost> {
    let mut fake = FakeHost::new(Behavior { chunk: scenario.chunk, ..Behavior::default() });
    for (name, contents) in scenario.files {
        fake.add_file(name, contents);
    }
    Tally::new(fake)
}

/// wasmi で動かす翻訳の統括。
type Jit = sake_jit::Jit<Wasmi>;

/// `scenario` の実行器の段の選び方。参照実行器なら `None`。
///
/// # 契約
/// - 後: 参照実行器なら None、baseline なら TargetProfile::BASELINE、最適化なら TargetProfile::OPTIMIZING @test(the_scenarios_of_shard_0_exit)
const fn tiers(engine: Engine) -> Option<TargetProfile> {
    match engine {
        Engine::Reference => None,
        Engine::Baseline => Some(TargetProfile::BASELINE),
        Engine::Optimizing => Some(TargetProfile::OPTIMIZING),
    }
}

/// `scenario` を `executor` で、ホストを数えながら動かす。
///
/// # 契約
/// - 後: scenario を偽のホストで終わるまで動かした結果と、ホストの境界の数 @test(the_scenarios_of_shard_0_exit)
fn execute<X: Executor>(scenario: Scenario, executor: &mut X) -> (Outcome, Crossings) {
    let mut host = host(scenario);
    let exe = scenario.exe.bytes();
    let outcome = run_program(&mut host, executor, Program::from(&*exe), Options { code_page: scenario.exe.code_page(), ..Options::default() });
    (outcome, host.crossings)
}

/// `scenario` を計測器なしで動かす。
///
/// # 契約
/// - 拒む: wasmi を作れなければ、その理由
/// - 後: scenario を計測器なしで動かした結果・翻訳の内訳・ホストの境界と、その間の確保 (大域のアロケータが Counting のときだけ数える) @test(the_scenarios_of_shard_0_exit)
pub fn plain_run(scenario: Scenario) -> Result<Plain, String> {
    let before = Counting.totals();
    let (outcome, stats, wasm_bytes, crossings) = match tiers(scenario.engine) {
        None => {
            let (outcome, crossings) = execute(scenario, &mut Reference);
            (outcome, None, 0, crossings)
        }
        Some(profile) => {
            let mut jit: Jit = sake_jit::Jit(Translator::new(Wasmi::new().map_err(|error| format!("wasmi を作れない: {error:?}"))?, profile, Limits::DEFAULT));
            let (outcome, crossings) = execute(scenario, &mut jit);
            (outcome, Some(jit.stats()), u64::try_from(jit.bytes()).unwrap_or(u64::MAX), crossings)
        }
    };
    let used = Counting.totals().since(before);
    Ok(Plain { outcome, stats, wasm_bytes, crossings, allocs: used.count, alloc_bytes: used.bytes })
}

/// `scenario` を記録器で動かした記録。
///
/// # 契約
/// - 拒む: wasmi を作れなければ、その理由
/// - 後: scenario を、読んだ回数を時刻にする記録器 (標本なし) で動かした記録 @test(the_scenarios_of_shard_0_exit)
pub fn recorded_run(scenario: Scenario) -> Result<Profile, String> {
    let recorder = Recorder::new(Ticks::default(), Counting, None);
    match tiers(scenario.engine) {
        None => {
            let mut metered = Metered { inner: Reference, meter: recorder };
            execute(scenario, &mut metered);
            Ok(metered.meter.finish())
        }
        Some(profile) => {
            let jit: Jit = sake_jit::Jit(Translator::new(Wasmi::new().map_err(|error| format!("wasmi を作れない: {error:?}"))?, profile, Limits::DEFAULT));
            let mut metered = Metered { inner: jit, meter: recorder };
            execute(scenario, &mut metered);
            Ok(metered.meter.finish())
        }
    }
}

/// 表の一行を足す。
///
/// # 契約
/// - 後: (scenario, name) の値を value にする
/// - 変える: table
fn put(table: &mut Table, scenario: &str, name: &str, value: u64) {
    table.insert((scenario.to_owned(), name.to_owned()), value);
}

/// 計測器なしの実行の数を表へ足す。
///
/// # 契約
/// - 拒む: ゲストが終了しなければ、その終わり方
/// - 後: 終了コード・命令の数・ゲストのメモリの最大・確保・ホストの境界と、翻訳したなら翻訳の内訳・落ちた理由を `scenario` の行として足す @test(the_counts_of_a_scenario_are_the_same_every_time)
/// - 変える: table
/// - 失敗: 何も変えない
pub fn add_plain(table: &mut Table, scenario: &str, plain: &Plain) -> Result<(), String> {
    let End::Exited { code, .. } = plain.outcome.end else {
        return Err(format!("{scenario}: ゲストが終了しなかった ({:?}、{} 命令)", plain.outcome.end, plain.outcome.steps));
    };
    put(table, scenario, "exit", u64::from(code));
    put(table, scenario, "steps", plain.outcome.steps);
    put(table, scenario, "peak_guest_bytes", plain.outcome.peak_guest_bytes);
    put(table, scenario, "allocs", plain.allocs);
    put(table, scenario, "alloc_bytes", plain.alloc_bytes);
    for (name, value) in plain.crossings.rows() {
        put(table, scenario, name, value);
    }
    if let Some(stats) = plain.stats {
        for (name, value) in stats.named() {
            put(table, scenario, name, value);
        }
        put(table, scenario, "jit.wasm_bytes", plain.wasm_bytes);
    }
    Ok(())
}

/// 記録の枠ごとの数を表へ足す: 段・kome の操作・入口は枠の名前ごとに、API は全ての和。入った回数と、
/// 自分の (内側の枠を除いた) 確保の回数・バイト数 (0 でないものだけ)。
///
/// # 契約
/// - 後: 記録の一番内側の枠の名前ごとの入った回数・確保 (API は `[API]` の和、ゲストの標本は数えない) を `scenario` の行として足す @test(the_counts_of_a_scenario_are_the_same_every_time)
/// - 変える: table
pub fn add_profile(table: &mut Table, scenario: &str, profile: &Profile) {
    let mut sums: std::collections::BTreeMap<String, (u64, u64, u64)> = std::collections::BTreeMap::new();
    for row in &profile.rows {
        let Some(label) = row.stack.last() else { continue };
        let key = if label.starts_with("[API]") { "[API]".to_owned() } else { label.clone() };
        if key.starts_with("[ゲスト]") {
            continue;
        }
        let sum = sums.entry(key).or_default();
        *sum = (sum.0.saturating_add(row.calls), sum.1.saturating_add(row.allocs), sum.2.saturating_add(row.alloc_bytes));
    }
    for (key, (calls, allocs, bytes)) in sums {
        put(table, scenario, &format!("calls {key}"), calls);
        if allocs > 0 {
            put(table, scenario, &format!("allocs {key}"), allocs);
            put(table, scenario, &format!("alloc_bytes {key}"), bytes);
        }
    }
    add_experience(table, scenario, &Experience::of(profile));
}

/// 体感の指標のうち、仮想の時刻と資源の量 (実行ごとに同じ値) を `experience.` の行として足す。実時間の
/// 欄は機械で変わるので載せない。0 の欄は行にしない (0 から増えれば記録に無い行として落ちる)。
///
/// # 契約
/// - 後: 0 でない指標の行を足す @test(the_counts_of_a_scenario_are_the_same_every_time)
/// - 変える: table
fn add_experience(table: &mut Table, scenario: &str, experience: &Experience) {
    let mut nonzero = |name: &str, value: u64| {
        if value > 0 {
            put(table, scenario, &format!("experience.{name}"), value);
        }
    };
    nonzero("frames", experience.frames);
    nonzero("unanswered", experience.unanswered);
    nonzero("sound_starved", experience.sound_starved);
    let spreads: [(&str, Spread); 3] = [("frame_gap", experience.frame_gap), ("input_to_frame", experience.input_to_frame), ("sound_gap", experience.sound_gap)];
    for (name, spread) in spreads {
        nonzero(&format!("{name}.p50"), spread.p50);
        nonzero(&format!("{name}.p95"), spread.p95);
        nonzero(&format!("{name}.max"), spread.max);
    }
    for gauge in Gauge::ALL {
        nonzero(&format!("peak.{}", gauge.name()), experience.peak.get(gauge));
        nonzero(&format!("growth.{}", gauge.name()), experience.growth.get(gauge));
    }
}

/// `scenario` の数 (ホストの CPU の命令の数を除く) を測って表へ足す。
///
/// # 契約
/// - 拒む: wasmi を作れない、ゲストが終了しなければ、その理由
/// - 後: add_plain と add_profile の行を足す @test(the_counts_of_a_scenario_are_the_same_every_time)
/// - 変える: table
/// - 失敗: 変えうる table — 計測器なしの実行の行を足した後に記録器の実行が失敗すれば、その行が残る
pub fn measure(table: &mut Table, scenario: Scenario) -> Result<(), String> {
    add_plain(table, scenario.name, &plain_run(scenario)?)?;
    add_profile(table, scenario.name, &recorded_run(scenario)?);
    Ok(())
}
