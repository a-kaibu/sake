//! Windows の段。

use std::path::Path;
use std::process::ExitCode;

use sake::end::End;
use sake::host::Written;
use sake::run::{Arguments, FontList, Pause, Reference, Slice, Stdin, Wait, join_arguments};
use sake::session::{Advanced, Fed, Feed, Flow, Started};
use sake_host_native::{NativeHost, read_program};
use sake_mac::input::Span;

use super::{Source, Step, Taken, failed};
use crate::pipe::CAPACITY;
use crate::{NOT_EXITED, USAGE};

/// Windows の段を一度に進める命令の数。
const SLICE: u64 = 100_000;

type Session = sake_windows::Session<NativeHost, Reference>;

/// Windows の段。
pub(in super::super) struct Windows {
    /// 終わったら `None`。
    session: Option<Box<Session>>,
    /// 標準入力の書く側を閉じた。
    closed: bool,
    /// 終わり方 (起動で終わった)。
    code: u8,
}

/// Windows のプログラムの終わり方の終了コード。
fn windows_code(outcome: &sake::run::Outcome) -> u8 {
    match &outcome.end {
        End::Exited { code, exception } => {
            if let Some(exception) = exception {
                eprintln!("sake: 処理されなかった例外 {exception:x?}");
            }
            code.to_le_bytes()[0]
        }
        end @ (End::Unsupported(_) | End::BadImage(_) | End::Hung | End::StepLimit | End::Halted | End::Cancelled | End::Limit(_) | End::Host(_) | End::Broken(_)) => {
            eprintln!("sake: Windows: {end:?} ({} 命令)", outcome.steps);
            NOT_EXITED
        }
    }
}

pub(super) fn windows(host: NativeHost, path: &Path, arguments: &[String]) -> Result<Windows, ExitCode> {
    let usage = |message: String| {
        eprintln!("sake: {message}");
        ExitCode::from(USAGE)
    };
    let files = read_program(path).map_err(usage)?;
    let line = join_arguments(arguments);
    let arguments = Arguments::new(&line).ok_or_else(|| usage("引数に制御文字がある".to_owned()))?;
    let started = files
        .with(|program| sake_windows::Session::start(host, Reference, program.listing(FontList::Supplied).with_arguments(arguments).with_stdin(Stdin::Fed), sake::run::Options::default(), Flow::default()))
        .map_err(usage)?;
    let stage = match started {
        Started::Running(session) => Windows { session: Some(Box::new(session)), closed: false, code: 0 },
        Started::Ended(ended) => Windows { session: None, closed: true, code: windows_code(&ended.outcome) },
    };
    Ok(stage)
}

impl Windows {
    /// 届いている入力を標準入力へ書く。実行が続けば、書いたかを返す。
    fn feed(&mut self, mut session: Session, input: &mut Source<'_>) -> Result<(Option<Session>, bool), ExitCode> {
        if self.closed || session.unread_stdin() >= CAPACITY {
            return Ok((Some(session), false));
        }
        let taken = input.take().map_err(|why| failed("標準入力", &why))?;
        let feed = match &taken {
            Taken::Bytes(bytes) => Feed::Bytes(bytes),
            Taken::Ended => Feed::Close,
            Taken::Nothing => return Ok((Some(session), false)),
        };
        match session.stdin(feed) {
            Fed::Running(next, written) => {
                session = next;
                if matches!(taken, Taken::Ended) || written == Written::Unread {
                    self.closed = true;
                    input.abandon();
                }
                Ok((Some(session), true))
            }
            Fed::Ended(ended) => {
                self.code = windows_code(&ended.outcome);
                Ok((None, true))
            }
        }
    }
}

impl Windows {
    pub(super) fn step(&mut self, input: &mut Source<'_>) -> Result<Step, ExitCode> {
        let Some(session) = self.session.take() else { return Ok(Step::Over(self.code)) };
        let (Some(session), fed) = self.feed(*session, input)? else { return Ok(Step::Over(self.code)) };
        match session.advance(Slice { steps: SLICE, wait: Wait::Return }) {
            Advanced::Paused(mut session, pause) => {
                // 画面と音は、端末のパイプには出さない。
                while session.output().is_some() {}
                let step = match pause {
                    Pause::Budget | Pause::Backlog => Step::Ran,
                    Pause::Idle { .. } if fed => Step::Ran,
                    Pause::Idle { until: Some(until), .. } => Step::Sleeping(Span::from_nanos(until.nanos().saturating_sub(session.status().time.nanos()))),
                    Pause::Idle { until: None, .. } => Step::Starved,
                };
                self.session = Some(Box::new(session));
                Ok(step)
            }
            Advanced::Ended(ended) => Ok(Step::Over(windows_code(&ended.outcome))),
        }
    }
}
