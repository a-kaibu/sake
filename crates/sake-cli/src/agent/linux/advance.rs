//! ゲストを進めて、落ち着くのを待つ。

use kome::Instant;
use sake::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_linux::run::Progress;

use super::super::{after, millis};
use super::{Ended, Running, no_input};

/// 一つの命令で進める仮想の時刻の上限。
const PATIENCE: kome::Duration = millis(10_000);
/// 全てのプロセスが時限だけを待ち、一番早い時限がこれより先なら落ち着いた (点滅するキャレットの出ている間は、次の切り替えまで
/// これより長い)。Windows の画面と同じ値。
const QUIET: kome::Duration = millis(500);
/// ゲストを一度進めた後の様子。
enum Rest {
    /// まだ進む。
    Running,
    /// 全てのプロセスが待っていて、運ぶものも無い。時限を待つものがあれば、一番早い時刻。
    Waiting(Option<Instant>),
}

impl<H: Clock + Console + Control, S: Store> Running<'_, H, S> {
    /// ゲストを一度進めて、口を動かす。
    fn step(&mut self) -> Result<Rest, Box<Ended>> {
        let progress = self.processes.advance(&mut self.spaces, self.host, &mut no_input(), self.disk, self.options);
        let rest = match progress {
            Ok(Progress::Ran) => {
                self.pump()?;
                Rest::Running
            }
            Ok(Progress::Waiting) => {
                if self.pump()? { Rest::Running } else { Rest::Waiting(None) }
            }
            Ok(Progress::Dozing(until)) => {
                if self.pump()? { Rest::Running } else { Rest::Waiting(Some(until)) }
            }
            Ok(Progress::Over(end)) | Err(end) => return Err(Box::new(Ended::Guest(end))),
        };
        self.time = self.host.now();
        Ok(rest)
    }

    /// 仮想の時刻 `until` まで待つ。
    fn sleep(&mut self, until: Instant) {
        self.host.sleep_until(until);
        self.time = self.host.now();
    }

    /// 全てのプロセスが X サーバーの返事を待つか、時限が [`QUIET`] より先になるまで (`until` があれば、その時刻を過ぎてから)
    /// 進める。真偽は落ち着いたか。
    pub(super) fn run_until(&mut self, until: Instant) -> Result<bool, Box<Ended>> {
        let since = self.host.now().max(until);
        loop {
            if let Rest::Waiting(wake) = self.step()? {
                let quiet = wake.is_none_or(|at| at > after(self.time, QUIET));
                if quiet && self.time >= until {
                    return Ok(true);
                }
                // 次の時限か、頼まれた時刻の、早い方まで待つ。
                let next = match wake {
                    Some(at) if self.time < until => at.min(until),
                    Some(at) => at,
                    None => until,
                };
                self.sleep(next);
            }
            if self.time > after(since, PATIENCE) {
                return Ok(false);
            }
        }
    }

    /// アクセシビリティのバスに登録したアプリの部品の木を読む。真偽は読み終えたか。
    pub(super) fn read_tree(&mut self) -> Result<bool, Box<Ended>> {
        let since = self.host.now();
        self.accessibility.protocol.read().map_err(|stopped| Box::new(Ended::Accessibility(stopped)))?;
        while self.accessibility.protocol.busy() {
            // 呼び出しを運んで、アプリが返事を書くまで進める。
            self.pump()?;
            let deadline = after(since, PATIENCE);
            if let Rest::Waiting(wake) = self.step()? {
                // 期限まで待っても全てが待っているなら、アプリはもう返事を書かない。
                if self.time >= deadline {
                    return Ok(false);
                }
                self.sleep(wake.map_or(deadline, |at| at.min(deadline)));
            }
            if self.time > deadline {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
