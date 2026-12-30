//! 台本の終わりと、着いた画面の答え。

use super::*;

impl Scenes {
    /// 台本が終わったか (止まったのも含む)。
    ///
    /// # 契約
    /// - 後: 全ての手を終えて入力も届け終えたか、期限を過ぎて止まったなら真 @test(a_program_plays_to_its_end) @test(a_late_screen_stops_the_run)
    #[must_use]
    pub fn ended(&self) -> bool {
        self.late || (self.steps.is_empty() && self.pending.is_empty())
    }

    /// 着いた画面 (着いた順)。
    ///
    /// # 契約
    /// - 後: 着いた画面を着いた順に @test(a_program_plays_to_its_end)
    #[must_use]
    pub fn arrivals(&self) -> &[Arrival] {
        &self.arrivals
    }

    /// 最後に見せた画面。
    ///
    /// # 契約
    /// - 拒む: まだ何も見せていなければ `None`
    /// - 後: 最後に見せたウィンドウの画面 @test(a_late_screen_stops_the_run)
    #[must_use]
    pub fn last(&self) -> Option<&Frame> {
        self.latest.and_then(|window| self.shown.get(&window))
    }

    /// 台本がどこにいるか。
    ///
    /// # 契約
    /// - 後: 全て終えたか、待っている手か、期限を過ぎた手。着く画面の説明は、最後に見せた画面との違い (違う升の数と差の和) を持つ @test(a_late_screen_stops_the_run) @test(a_program_plays_to_its_end)
    #[must_use]
    pub fn stand(&self) -> Stand {
        let about = match self.steps.front() {
            None => return Stand::Done,
            Some(Step::Wait(_)) => "wait".to_owned(),
            Some(Step::Act(_)) => "do".to_owned(),
            Some(Step::Arrive(goal)) => {
                let last = self.last().map(|frame| match cells(frame) {
                    Some(colors) if (frame.width, frame.height) == (goal.width, goal.height) => {
                        let Difference { cells, total } = colors.difference(&goal.cells, &Scenes::seen(self.desktop, frame), self.same.gap);
                        format!("違う升 {cells} 差の和 {total}")
                    }
                    Some(_) | None => format!("大きさが違う {}x{}", frame.width, frame.height),
                }).absent_with(Absent::Empty, || "画面が出ていない".to_owned());
                format!("arrive {} {last}", goal.name)
            }
        };
        if self.late { Stand::Late(about) } else { Stand::Waiting(about) }
    }

    /// 止まった訳 `stopped` (ゲームが自分で終わったなら無い) と命令の数 `steps` を添えた報告。crates/sake-trials が読む:
    ///
    /// ```text
    /// arrive <名前> <着いたミリ秒>
    /// done | late <待っていた手> | waiting <待っていた手>
    /// exited | stopped <終わり方>
    /// ```
    ///
    /// # 契約
    /// - 後: 着いた画面を着いた順に、台本がどこにいるか、ゲームが自分で終わったか @test(the_report_tells_arrivals_the_stand_and_the_end)
    #[must_use]
    pub fn report(&self, stopped: Option<&dyn Debug>, steps: u64) -> String {
        let mut lines: Vec<String> = self.arrivals.iter().map(|arrival| format!("arrive {} {}", arrival.name, arrival.at.nanos() / 1_000_000)).collect();
        lines.push(match self.stand() {
            Stand::Done => "done".to_owned(),
            Stand::Late(about) => format!("late {about}"),
            Stand::Waiting(about) => format!("waiting {about}"),
        });
        lines.push(match stopped {
            None => "exited".to_owned(),
            Some(stopped) => format!("stopped {stopped:?} ({steps} 命令)"),
        });
        lines.push(String::new());
        lines.join("\n")
    }
}
