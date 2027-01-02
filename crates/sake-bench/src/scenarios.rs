//! 計数のシナリオと、その測り方。
//!
//! どのシナリオも偽のホスト (仮想の時計、決まった応答) で動かすので、同じビルドからは同じ数になる。
//! 一つのシナリオを二度動かす: 計測器なし ([`sake_meter::Off`]) で実行の数・翻訳の数・確保・ホストの
//! 境界を数え、記録器で段・kome の操作・API・入口ごとの回数と確保を数える (記録器の時計は読んだ回数を
//! 返すだけで、実時間を読まない)。

use sake::end::End;
use sake_host_fake::{Behavior, FakeHost};
use sake::run::{CodePage, Executor, Metered, Options, Outcome, Program, Reference};
use sake_windows::run_program;
use sake_meter::event::Gauge;
use sake_meter::experience::{Experience, Spread};
use sake_meter::profile::Profile;
use sake_meter::recorder::{Allocs, Clock, Recorder};
use sake_num::Clamped;
use sake_prof::alloc::Counting;
use sake_prof::cli::Engine;
use sake_wasm::TargetProfile;
use sake_wasm::dispatch::{Limits, Translator};
use sake_meter::jit::Stats;
use sake_wasmi::Wasmi;

use crate::synth;
use crate::table::Table;
use crate::tally::{Crossings, Tally};
mod measure;
pub use measure::{Plain, plain_run, recorded_run, add_plain, add_profile, measure};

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

/// 一回の性能の契約の Direct3D 9 のゲストが読む画面の数 ([`synth::CALLS`] と、その二倍)。
const FRAMES_ONCE: &[(&str, &[u8])] = &[("frames.txt", b"64")];
/// [`FRAMES_ONCE`] の二倍の画面の数。
const FRAMES_TWICE: &[(&str, &[u8])] = &[("frames.txt", b"128")];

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
pub const SCENARIOS: [Scenario; 78] = [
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
    made("rewriteloop.1x.optimizing", synth::rewrite_loop::<{ synth::CALLS }>, Engine::Optimizing, None),
    made("rewriteloop.2x.optimizing", synth::rewrite_loop::<{ synth::CALLS * 2 }>, Engine::Optimizing, None),
    made("convertloop.1x.optimizing", synth::convert_loop::<{ synth::CALLS }>, Engine::Optimizing, None),
    made("convertloop.2x.optimizing", synth::convert_loop::<{ synth::CALLS * 2 }>, Engine::Optimizing, None),
    made("messageloop.1x.optimizing", synth::message_loop::<{ synth::CALLS }>, Engine::Optimizing, None),
    made("messageloop.2x.optimizing", synth::message_loop::<{ synth::CALLS * 2 }>, Engine::Optimizing, None),
    Scenario { name: "readloop.1x.optimizing", exe: Exe::Made(synth::read_loop::<{ synth::CALLS }>), files: HEADLESS_FILES, engine: Engine::Optimizing, chunk: None },
    Scenario { name: "readloop.2x.optimizing", exe: Exe::Made(synth::read_loop::<{ synth::CALLS * 2 }>), files: HEADLESS_FILES, engine: Engine::Optimizing, chunk: None },
    made("blitloop.1x.optimizing", synth::blit_loop::<{ synth::CALLS }>, Engine::Optimizing, None),
    made("blitloop.2x.optimizing", synth::blit_loop::<{ synth::CALLS * 2 }>, Engine::Optimizing, None),
    made("openloop.1x.optimizing", synth::open_loop::<{ synth::CALLS }>, Engine::Optimizing, None),
    made("openloop.2x.optimizing", synth::open_loop::<{ synth::CALLS * 2 }>, Engine::Optimizing, None),
    made("moduleloop.1x.optimizing", synth::module_loop::<{ synth::CALLS }>, Engine::Optimizing, None),
    made("moduleloop.2x.optimizing", synth::module_loop::<{ synth::CALLS * 2 }>, Engine::Optimizing, None),
    Scenario { name: "findloop.1x.optimizing", exe: Exe::Made(synth::find_loop::<{ synth::CALLS }>), files: HEADLESS_FILES, engine: Engine::Optimizing, chunk: None },
    Scenario { name: "findloop.2x.optimizing", exe: Exe::Made(synth::find_loop::<{ synth::CALLS * 2 }>), files: HEADLESS_FILES, engine: Engine::Optimizing, chunk: None },
    Scenario { name: "glloop.1x.optimizing", exe: Exe::Built(sake_testkit::GLLOOP), files: FRAMES_ONCE, engine: Engine::Optimizing, chunk: None },
    Scenario { name: "d3d9loop.1x.optimizing", exe: Exe::Built(sake_testkit::D3D9LOOP), files: FRAMES_ONCE, engine: Engine::Optimizing, chunk: None },
    Scenario { name: "glloop.2x.optimizing", exe: Exe::Built(sake_testkit::GLLOOP), files: FRAMES_TWICE, engine: Engine::Optimizing, chunk: None },
    Scenario { name: "d3d9loop.2x.optimizing", exe: Exe::Built(sake_testkit::D3D9LOOP), files: FRAMES_TWICE, engine: Engine::Optimizing, chunk: None },
    Scenario { name: "d3d11loop.1x.optimizing", exe: Exe::Built(sake_testkit::D3D11LOOP), files: FRAMES_ONCE, engine: Engine::Optimizing, chunk: None },
    Scenario { name: "d3d11loop.2x.optimizing", exe: Exe::Built(sake_testkit::D3D11LOOP), files: FRAMES_TWICE, engine: Engine::Optimizing, chunk: None },
    Scenario { name: "d3d8loop.1x.optimizing", exe: Exe::Built(sake_testkit::D3D8LOOP), files: FRAMES_ONCE, engine: Engine::Optimizing, chunk: None },
    Scenario { name: "d3d8loop.2x.optimizing", exe: Exe::Built(sake_testkit::D3D8LOOP), files: FRAMES_TWICE, engine: Engine::Optimizing, chunk: None },
    Scenario { name: "ddrawloop.1x.optimizing", exe: Exe::Built(sake_testkit::DDRAWLOOP), files: FRAMES_ONCE, engine: Engine::Optimizing, chunk: None },
    Scenario { name: "ddrawloop.2x.optimizing", exe: Exe::Built(sake_testkit::DDRAWLOOP), files: FRAMES_TWICE, engine: Engine::Optimizing, chunk: None },
    Scenario { name: "dsoundloop.1x.optimizing", exe: Exe::Built(sake_testkit::DSOUNDLOOP), files: FRAMES_ONCE, engine: Engine::Optimizing, chunk: None },
    Scenario { name: "dsoundloop.2x.optimizing", exe: Exe::Built(sake_testkit::DSOUNDLOOP), files: FRAMES_TWICE, engine: Engine::Optimizing, chunk: None },
    Scenario { name: "wndprocloop.1x.optimizing", exe: Exe::Built(sake_testkit::WNDPROCLOOP), files: FRAMES_ONCE, engine: Engine::Optimizing, chunk: None },
    Scenario { name: "wndprocloop.2x.optimizing", exe: Exe::Built(sake_testkit::WNDPROCLOOP), files: FRAMES_TWICE, engine: Engine::Optimizing, chunk: None },
    Scenario { name: "dibloop.1x.optimizing", exe: Exe::Built(sake_testkit::DIBLOOP), files: FRAMES_ONCE, engine: Engine::Optimizing, chunk: None },
    Scenario { name: "dibloop.2x.optimizing", exe: Exe::Built(sake_testkit::DIBLOOP), files: FRAMES_TWICE, engine: Engine::Optimizing, chunk: None },
    Scenario { name: "waveoutloop.1x.optimizing", exe: Exe::Built(sake_testkit::WAVEOUTLOOP), files: FRAMES_ONCE, engine: Engine::Optimizing, chunk: None },
    Scenario { name: "waveoutloop.2x.optimizing", exe: Exe::Built(sake_testkit::WAVEOUTLOOP), files: FRAMES_TWICE, engine: Engine::Optimizing, chunk: None },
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

