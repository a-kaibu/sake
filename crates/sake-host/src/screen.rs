//! ゲストから見える画面の大きさと、画面へ見せる面。

use kome::Instant;
use sake_geom::{Rect, Size};
use sake_save::Save;

use crate::{Output, Shown};

/// 描いた面を見せる先: 今の時刻と、まだホストへ渡していない出力の並び。
pub struct Viewer<'a> {
    /// 今の時刻。
    pub now: Instant,
    /// まだホストへ渡していない出力。
    pub outputs: &'a mut Vec<Output>,
}

/// 互換層が見せた画面: 一つのウィンドウのクライアントの画素 (描いた後の EndPaint・ReleaseDC で渡す)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// ウィンドウのハンドル。
    pub window: u32,
    /// 画面の座標のクライアントの左上。
    pub left: i32,
    /// 画面の座標のクライアントの左上。
    pub top: i32,
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
    /// 見せた時刻 (仮想の時計)。
    pub at: Instant,
    /// 見せた画素。
    pub shown: Shown,
    /// 画面に在る所 (クライアントの座標の長方形の並び。SetWindowRgn)。`None` は全体。外の画素は画面に出さず、後ろが見える。
    pub shape: Option<Box<[Rect<i32>]>>,
    /// 画面の不透明さ (SetLayeredWindowAttributes の LWA_ALPHA)。255 は不透明で、0 は後ろだけが見える。
    pub alpha: u8,
}

/// 互換層が見せた枠: GetWindowDC の DC でウィンドウの枠 (クライアントの外) に描いた画素。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Border {
    /// ウィンドウのハンドル。
    pub window: u32,
    /// 画面の座標のウィンドウの左上。
    pub left: i32,
    /// 画面の座標のウィンドウの左上。
    pub top: i32,
    /// ウィンドウの幅。
    pub width: u32,
    /// ウィンドウの高さ。
    pub height: u32,
    /// 見せた時刻 (仮想の時計)。
    pub at: Instant,
    /// ウィンドウの大きさの画素 (BGR と四つ目のバイト)。四つ目が 255 の画素が描いた画素で、0 の画素 (描いていない画素と
    /// クライアントの中) はホストの飾る枠か [`Frame`] の画素のまま。
    pub shown: Shown,
}

impl Border {
    /// この枠の中にクライアントの画面 `frame` を置いた、ウィンドウの全体の画面。描いていない枠の画素は黒。
    ///
    /// # 契約
    /// - 後: 大きさと左上はウィンドウのもので、時刻は遅い方。描いた枠の画素は枠から、クライアントの中の画素は `frame` から取る @test(a_border_surrounds_its_client)
    #[must_use]
    pub fn around(&self, frame: &Frame) -> Frame {
        let border = self.shown.pixels();
        let client = frame.shown.pixels();
        let (across, down) = (i64::from(frame.left).saturating_sub(i64::from(self.left)), i64::from(frame.top).saturating_sub(i64::from(self.top)));
        let width = sake_num::host_len(self.width).max(1);
        let inner = sake_num::host_len(frame.width);
        let mut whole = Vec::with_capacity(border.len());
        for (at, pixel) in border.as_chunks::<4>().0.iter().enumerate() {
            let place = |along: Option<usize>, offset: i64, size: u32| {
                along.and_then(|along| i64::try_from(along).ok()).and_then(|along| along.checked_sub(offset)).and_then(|along| u32::try_from(along).ok()).filter(|along| *along < size)
            };
            let inside = place(at.checked_rem(width), across, frame.width).zip(place(at.checked_div(width), down, frame.height));
            let from_client = inside.and_then(|(x, y)| client.as_chunks::<4>().0.get(sake_num::host_len(y).saturating_mul(inner).saturating_add(sake_num::host_len(x))));
            let [blue, green, red, drawn] = *pixel;
            whole.extend(match from_client {
                Some(seen) => *seen,
                None if drawn == 0 => [0; 4],
                None => [blue, green, red, 0],
            });
        }
        Frame { window: self.window, left: self.left, top: self.top, width: self.width, height: self.height, at: self.at.max(frame.at), shown: Shown::Pixels(whole), shape: frame.shape.clone(), alpha: frame.alpha }
    }
}

/// ゲストから見える画面の、始めの大きさ。Windows 実機で測った大きさだけがある (guest/screenhd.golden・screen800.golden)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Screen {
    /// 1024x768 (CI の Windows 実機と同じ)。
    #[default]
    Xga,
    /// 800x600。始めに全画面にする古い作品 (体験版 4025 など) が替える大きさ。
    Svga,
    /// 1280x720。横に長い画面を要る作品のため。
    Hd,
    /// 640x480。全画面の装置が替える大きさ (guest/d3d8full.golden)。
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
        Screen::ALL.into_iter().find(|screen| screen.size() == Size { width: width.cast_signed(), height: height.cast_signed() })
    }

    /// 幅と高さ (画素)。
    ///
    /// # 契約
    /// - 後: どちらも 640・480 以上の、記録の形の名前と同じ大きさ @test(sake::guests screenhd::the_default_host_matches_windows) @kani(user_screen_metrics_follow_the_screen)
    #[must_use]
    pub const fn size(self) -> Size<i32> {
        match self {
            Screen::Xga => Size { width: 1024, height: 768 },
            Screen::Svga => Size { width: 800, height: 600 },
            Screen::Hd => Size { width: 1280, height: 720 },
            Screen::Vga => Size { width: 640, height: 480 },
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
            let Size { width: across, height: down } = screen.size();
            prop_assert_eq!(Screen::sized(Size { width: across.unsigned_abs(), height: down.unsigned_abs() }), Some(screen));
            prop_assert_eq!(Screen::from_name(screen.name()), Some(screen));
            let name = format!("{width}x{height}");
            let known = Screen::ALL.into_iter().find(|known| (i64::from(known.size().width), i64::from(known.size().height)) == (i64::from(width), i64::from(height)));
            prop_assert_eq!((Screen::sized(Size { width, height }), Screen::from_name(&name)), (known, known));
        }
    }
}
