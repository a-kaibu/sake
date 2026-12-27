//! ゲストから見える画面の大きさ。

use kome::Instant;
use sake_geom::Size;
use sake_save::Save;

use crate::Output;

/// 描いた面を見せる先: 今の時刻と、まだホストへ渡していない出力の並び。
pub struct Viewer<'a> {
    /// 今の時刻。
    pub now: Instant,
    /// まだホストへ渡していない出力。
    pub outputs: &'a mut Vec<Output>,
}

/// ゲストから見える画面の、始めの大きさ。Windows 実機で測った大きさだけがある (guest/screenhd.golden・screen800.golden)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Screen {
    /// 1024x768 (CI の Windows 実機と同じ)。
    #[default]
    #[save(1)]
    Xga,
    /// 800x600。始めに全画面にする古い作品 (体験版 4025 など) が替える大きさ。
    #[save(2)]
    Svga,
    /// 1280x720。横に長い画面を要る作品のため。
    #[save(3)]
    Hd,
    /// 640x480。全画面の装置が替える大きさ (guest/d3d8full.golden)。
    #[save(4)]
    Vga,
}

#[cfg(kani)]
impl kani::Arbitrary for Screen {
    fn any() -> Screen {
        Screen::ALL[kani::any_where(|at: &usize| *at < Screen::ALL.len())]
    }
}

impl Screen {
    /// 測った全ての大きさ。
    pub const ALL: [Screen; 4] = [Screen::Xga, Screen::Svga, Screen::Hd, Screen::Vga];

    /// 幅と高さが `width`・`height` の測った大きさ。
    ///
    /// # 契約
    /// - 後: [`Screen::size`] がその幅と高さになる大きさ、無ければ `None` @test(sake::guests d3d8full::the_default_host_matches_windows)
    #[must_use]
    pub fn sized(Size { width, height }: Size<u32>) -> Option<Screen> {
        Screen::ALL.into_iter().find(|screen| screen.size() == (width.cast_signed(), height.cast_signed()))
    }

    /// 幅と高さ (画素)。
    ///
    /// # 契約
    /// - 後: どちらも 640・480 以上の、記録の形の名前と同じ大きさ @test(sake::guests screenhd::the_default_host_matches_windows) @kani(user_screen_metrics_follow_the_screen)
    #[must_use]
    pub const fn size(self) -> (i32, i32) {
        match self {
            Screen::Xga => (1024, 768),
            Screen::Svga => (800, 600),
            Screen::Hd => (1280, 720),
            Screen::Vga => (640, 480),
        }
    }

    /// 記録の形の名前。
    ///
    /// # 契約
    /// - 後: 記録の形の名前 (`from_name` で戻る) @test(any_recorded_run_replays_the_same)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Screen::Xga => "1024x768",
            Screen::Svga => "800x600",
            Screen::Hd => "1280x720",
            Screen::Vga => "640x480",
        }
    }

    /// 記録の形の名前から。
    ///
    /// # 契約
    /// - 拒む: 知らない名前なら `None`
    /// - 後: その名前の大きさ (`name` の逆) @test(any_recorded_run_replays_the_same)
    #[must_use]
    pub fn from_name(name: &str) -> Option<Screen> {
        Screen::ALL.into_iter().find(|screen| screen.name() == name)
    }
}

/// 知らない画面の大きさの名前。表示は渡した名前と選べる名前の全部 (呼び手が一覧を書き写すと、大きさを足したときに古くなる)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownScreen(String);

impl core::fmt::Display for UnknownScreen {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}: {}", self.0, Screen::ALL.map(Screen::name).join(" か "))
    }
}

impl core::str::FromStr for Screen {
    type Err = UnknownScreen;

    fn from_str(name: &str) -> Result<Screen, UnknownScreen> {
        Screen::from_name(name).ok_or_else(|| UnknownScreen(name.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::Screen;
    use proptest::prelude::*;
    use sake_geom::Size;

    proptest! {
        /// 大きさと名前からは、その大きさと名前を持つ画面だけが戻る。
        #[test]
        fn a_screen_comes_back_from_its_size_and_name(screen in prop::sample::select(Screen::ALL.to_vec()), width in 0u32..2000, height in 0u32..1000) {
            let (across, down) = screen.size();
            prop_assert_eq!(Screen::sized(Size { width: across.unsigned_abs(), height: down.unsigned_abs() }), Some(screen));
            prop_assert_eq!(Screen::from_name(screen.name()), Some(screen));
            let name = format!("{width}x{height}");
            let known = Screen::ALL.into_iter().find(|known| (i64::from(known.size().0), i64::from(known.size().1)) == (i64::from(width), i64::from(height)));
            prop_assert_eq!((Screen::sized(Size { width, height }), Screen::from_name(&name)), (known, known));
        }
    }
}
