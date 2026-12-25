//! 実行の途中で何度も、実行の全体を保存して開き直すもの。保存に書き落とした状態があれば、その後の実行が変わる。

use sake::host::deliver;
use sake::run::{MachineFont, Options, Outcome, Pause, Program, Reference, Slice, Wait};
use sake::session::{Advanced, Flow, Started};
use sake_host_fake::FakeHost;
use sake_windows::Session;

/// 初めに保存するまでの命令の数と、保存するたびにその数に掛ける数。
const FIRST: u64 = 1 << 11;
const GROWTH: u64 = 8;

/// `session` を保存し、止めて返ったホストで開く。開いたときにもう一度出る出力は、ホストが既に受けているので渡さない。
fn reopened(mut session: Session<FakeHost, Reference>, fonts: &[MachineFont<'_>]) -> Result<Session<FakeHost, Reference>, String> {
    let saved = session.save().map_err(|error| format!("保存できない: {error:?}"))?;
    let host = session.cancel().host;
    let mut session = Session::<FakeHost, Reference>::open(host, Reference, &saved, fonts, Flow::default()).map_err(|(error, _)| format!("開けない: {error:?}"))?;
    while session.output().is_some() {}
    Ok(session)
}

/// `program` を、途中で何度も保存して開き直しながら、終わるまで実行する。
pub fn run(host: FakeHost, program: Program<'_>, options: Options) -> Result<(Outcome, FakeHost), String> {
    let fonts = program.fonts;
    let mut steps = FIRST;
    let mut session = match Session::start(host, Reference, program, options, Flow::default()) {
        Started::Running(session) => session,
        Started::Ended(ended) => return Ok((ended.outcome, ended.host)),
    };
    loop {
        match session.advance(Slice { steps, wait: Wait::Sleep }) {
            Advanced::Ended(mut ended) => {
                for output in ended.outputs {
                    deliver(&mut ended.host, output);
                }
                return Ok((ended.outcome, ended.host));
            }
            Advanced::Paused(mut paused, pause) => {
                while let Some(output) = paused.output() {
                    deliver(paused.host_mut(), output);
                }
                session = if pause == Pause::Budget {
                    steps = steps.saturating_mul(GROWTH);
                    reopened(paused, fonts)?
                } else {
                    paused
                };
            }
        }
    }
}
