//! 場面を走らせて、測った値を集める。

use super::*;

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
            (outcome, Some(jit.stats()), u64::clamped(jit.bytes()), crossings)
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
fn put(table: &mut Table, scenario: &str, name: &str, value: u64) {
    table.insert((scenario.to_owned(), name.to_owned()), value);
}

/// 計測器なしの実行の数を表へ足す。
///
/// # 契約
/// - 拒む: ゲストが終了しなければ、その終わり方
/// - 後: 終了コード・命令の数・ゲストのメモリの最大・確保・ホストの境界と、翻訳したなら翻訳の内訳・落ちた理由を `scenario` の行として足す @test(the_counts_of_a_scenario_are_the_same_every_time)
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
/// - 失敗: 変えうる table — 計測器なしの実行の行を足した後に記録器の実行が失敗すれば、その行が残る
pub fn measure(table: &mut Table, scenario: Scenario) -> Result<(), String> {
    add_plain(table, scenario.name, &plain_run(scenario)?)?;
    add_profile(table, scenario.name, &recorded_run(scenario)?);
    Ok(())
}
