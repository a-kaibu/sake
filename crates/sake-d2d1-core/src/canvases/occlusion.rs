//! ウィンドウの描画先の CheckWindowState が答える、隠れ方の記録 (guest/d2dfail.golden)。

use sake_save::Save;

/// D2D1_WINDOW_STATE_OCCLUDED。
const OCCLUDED: u32 = 1;

/// 最後に見せた画素が、最小化したウィンドウに隠れたか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Occlusion {
    /// 隠れていない。
    #[default]
    Shown,
    /// 隠れた。まだ答えていない。
    Unread,
    /// 隠れたと答えた。
    Read,
}

impl Occlusion {
    /// 画素を見せた後の記録。`minimized` は見せたときにウィンドウが最小化していたか。
    ///
    /// # 契約
    /// - 後: 最小化していれば、答えていない隠れ。他は隠れていない @test(sake_d2d1_core::canvases::tests::occlusion_follows_the_last_present) @test(sake::guests d2dfail::the_default_host_matches_windows)
    #[must_use]
    pub const fn presented(minimized: bool) -> Occlusion {
        if minimized { Occlusion::Unread } else { Occlusion::Shown }
    }

    /// CheckWindowState の答えと、その後の記録。
    ///
    /// # 契約
    /// - 後: 隠れた後の最初の問いは、今の様子を見ずに隠れていると答える。次からは今も最小化していれば隠れている @test(sake_d2d1_core::canvases::tests::occlusion_follows_the_last_present) @test(sake::guests d2dfail::the_default_host_matches_windows)
    #[must_use]
    pub const fn asked(self, minimized: bool) -> (u32, Occlusion) {
        match self {
            Occlusion::Unread => (OCCLUDED, Occlusion::Read),
            Occlusion::Read if minimized => (OCCLUDED, Occlusion::Read),
            Occlusion::Shown | Occlusion::Read => (0, Occlusion::Shown),
        }
    }
}
