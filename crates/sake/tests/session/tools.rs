//! 接続を始めて進める道具。

use proptest::prelude::*;
use sake::end::End;
use sake_host_fake::{Behavior, FakeHost};
use sake::host::{Clock, Output, Transfers};
use sake::run::{CodePage, Executor, Options, Outcome, Program, Reference, Speakers};
use sake::run::{Pause, Requests, Slice, Wait};
use sake::session::{Advanced, Ended, Flow, Started};
use sake_windows::{Run, Session};
use sake_testkit::{GUI, HEADLESS_DATA};
use sake_wasm::TargetProfile;
use sake_wasm::dispatch::{Limits as CacheLimits, Translator};
use sake_wasmi::Wasmi;
use slices::Slices;

/// 翻訳した実行 (wasmi)。
pub fn jit() -> sake_jit::Jit<Wasmi> {
    sake_jit::Jit(Translator::new(Wasmi::new().unwrap(), TargetProfile::OPTIMIZING, CacheLimits::DEFAULT))
}

pub fn quiet() -> Options {
    Options { speakers: Speakers::None, code_page: CodePage::Western, ..Options::default() }
}

pub fn host(behavior: Behavior) -> FakeHost {
    let mut host = FakeHost::new(behavior);
    host.add_file("data.txt", HEADLESS_DATA);
    host
}

/// run の結果と、ホスト (受けた出力を、画面と音を混ぜて受けた順に持つ)。
pub fn reference(exe: &[u8], mut host: FakeHost, options: Options) -> (Outcome, FakeHost) {
    let outcome = host.run(exe, options);
    (outcome, host)
}

pub fn start(exe: &[u8], host: FakeHost, options: Options, flow: Flow) -> Session<FakeHost, Reference> {
    start_with(Reference, exe, host, options, flow)
}

pub fn start_with<'p, X: Executor>(executor: X, program: impl Into<Program<'p>>, host: FakeHost, options: Options, flow: Flow) -> Session<FakeHost, X> {
    match Session::start(host, executor, program, options, flow) {
        Started::Running(session) => session,
        Started::Ended(ended) => panic!("起動で終わった: {:?}", ended.outcome),
    }
}

pub mod slices {
    /// 区切りの長さの列。正の長さを一つ以上含む (0 命令の区切りは何も実行しないので、0 だけでは終わらない)。
    /// 欄は見せず、作るのは [`Slices::new`] だけ。
    #[derive(Clone, Debug)]
    pub struct Slices(Vec<u64>);

    impl Slices {
        /// 正の長さが一つ以上あれば、その列。
        pub fn new(lengths: Vec<u64>) -> Option<Slices> {
            lengths.iter().any(|steps| *steps > 0).then_some(Slices(lengths))
        }

        /// `index` 番目 (列を繰り返して) の長さ。
        pub fn at(&self, index: usize) -> u64 {
            self.0.get(index.checked_rem(self.0.len()).unwrap_or(0)).copied().unwrap_or(u64::MAX)
        }
    }
}

/// `slices` の長さで順に区切って終わるまで進める。取り出した出力も返す。
pub fn drive<X: Executor>(mut session: Session<FakeHost, X>, slices: &Slices, wait: Wait) -> (Ended<FakeHost>, Vec<Output>) {
    let mut taken = Vec::new();
    let mut index = 0usize;
    loop {
        index = index.wrapping_add(1);
        let steps = slices.at(index);
        session = match session.advance(Slice { steps, wait }) {
            Advanced::Ended(mut ended) => {
                taken.append(&mut ended.outputs);
                return (ended, taken);
            }
            Advanced::Paused(mut session, pause) => {
                match pause {
                    // 終端の時刻の分からない要求: その終端か次の出来事の時刻まで待つ。
                    Pause::Idle { until, host: Requests::Unannounced } => session.host_mut().await_ready(until),
                    Pause::Idle { until: Some(at), host: Requests::Settled } => session.host_mut().sleep_until(at),
                    // 待つ出来事が無い: run なら Hung で終わる。
                    Pause::Idle { until: None, host: Requests::Settled } => {
                        let mut ended = session.cancel();
                        ended.outcome.end = End::Hung;
                        taken.append(&mut ended.outputs);
                        return (ended, taken);
                    }
                    Pause::Budget | Pause::Backlog => {}
                }
                taken.extend(std::iter::from_fn(|| session.output()));
                session
            }
        };
    }
}

/// 取り出した出力が、run でホストが受けた出力と同じ列 (画面と音の間の順も含めて)。
pub fn same_outputs(taken: &[Output], host: &FakeHost) {
    assert_eq!(taken, host.outputs());
}

/// 区切りの長さの列: 0 を含みうるが、正の長さを一つ以上含む。
pub fn slicing() -> impl Strategy<Value = Slices> {
    (1u64..40_000, prop::collection::vec(0u64..40_000, 0..5), any::<prop::sample::Index>()).prop_filter_map("正の長さが無い", |(positive, mut rest, at)| {
        rest.insert(at.index(rest.len().saturating_add(1)), positive);
        Slices::new(rest)
    })
}

/// `zeros` 回の 0 命令の区切りの後に、終わるまで進める。
pub fn zero_then_finish<X: Executor>(executor: X, zeros: usize) -> Result<(), TestCaseError> {
    let (outcome, expected) = reference(GUI, FakeHost::new(Behavior::default()), Options { code_page: CodePage::Western, ..Options::default() });
    let mut session = start_with(executor, GUI, FakeHost::new(Behavior::default()), Options { code_page: CodePage::Western, ..Options::default() }, Flow::default());
    let before = session.status();
    for _ in 0..zeros {
        session = match session.advance(Slice { steps: 0, wait: Wait::Return }) {
            Advanced::Paused(session, pause) => {
                prop_assert_eq!(pause, Pause::Budget);
                session
            }
            Advanced::Ended(ended) => return Err(TestCaseError::fail(format!("0 命令の区切りで終わった: {:?}", ended.outcome))),
        };
        prop_assert_eq!((session.status().steps, session.status().time), (before.steps, before.time));
    }
    let (ended, taken) = drive(session, &Slices::new(vec![10_000]).unwrap(), Wait::Return);
    prop_assert_eq!(&ended.outcome, &outcome);
    prop_assert_eq!(taken.as_slice(), expected.outputs());
    Ok(())
}
