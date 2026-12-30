//! 窓の画面と、待つ画面との突き合わせ。

use super::*;

impl Scenes {
    /// 画面 `frame` のうち比べる升: `desktop` の大きさの画面に全体が入るもの (大きさが無ければ全て)。
    ///
    /// # 契約
    /// - 後: ウィンドウの位置から、画面に全体が入る升 @test(the_part_outside_the_desktop_is_not_compared)
    pub(super) fn seen(desktop: Option<(u32, u32)>, frame: &Frame) -> Part {
        desktop.map(|(width, height)| {
            let visible = Rect::<i64>::at(Point { x: 0, y: 0 }, Size { width: i64::from(width), height: i64::from(height) }).shift(Point { x: i64::from(frame.left).saturating_neg(), y: i64::from(frame.top).saturating_neg() });
            Part::inside(Size { width: frame.width, height: frame.height }, visible)
        }).absent_with(Absent::Omitted, Part::whole)
    }

    /// 画面 `frame` が `goal` の記録と同じか。
    ///
    /// # 契約
    /// - 後: 大きさが同じで、画面の中の升の違う数と差の和が境を超えないか @test(a_screen_is_the_same_within_the_limits) @test(the_part_outside_the_desktop_is_not_compared)
    pub(super) fn matches(same: Same, desktop: Option<(u32, u32)>, goal: &Goal, frame: &Frame) -> bool {
        (frame.width, frame.height) == (goal.width, goal.height)
            && cells(frame).is_some_and(|colors| colors.is(&goal.cells, &Scenes::seen(desktop, frame), same))
    }

    /// 見せた画面を受け取る。
    ///
    /// # 契約
    /// - 後: ウィンドウの最後の画面を `frame` にし、着く画面を待っているなら、比べる印を付け、前に比べてから間隔が過ぎていればすぐに比べる ([`Scenes::look`]) @test(a_screen_that_does_not_hold_still_is_not_an_arrival) @test(screens_between_looks_are_not_painted)
    pub fn frame(&mut self, frame: Frame) {
        let (window, now) = (frame.window, frame.at);
        self.latest = Some(window);
        self.shown.insert(window, frame);
        if let (Some(Step::Arrive(_)), Some(_)) = (self.steps.front(), self.begun) {
            self.unseen.insert(window);
            self.look(now);
        }
    }

    /// 見せた枠を受け取る。着く画面の記録はクライアントの画面なので、比べるのには使わず、置く画面に付ける。
    ///
    /// # 契約
    /// - 後: ウィンドウの最後の枠を `border` にする @test(a_border_surrounds_its_client)
    pub fn border(&mut self, border: Border) {
        self.borders.insert(border.window, border);
    }

    /// 最後に見せた画面を、そのウィンドウの枠の中に置いたウィンドウの全体。枠を見せていないウィンドウなら `None`。
    ///
    /// # 契約
    /// - 拒む: 画面か、そのウィンドウの枠をまだ見せていなければ `None`
    /// - 後: [`Border::around`] の画面 @test(a_border_surrounds_its_client)
    #[must_use]
    pub fn last_window(&self) -> Option<Frame> {
        let frame = self.last()?;
        self.borders.get(&frame.window).map(|border| border.around(frame))
    }
}
