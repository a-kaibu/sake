//! 面の画素の読み書き。

use sake_geom::Size;
use sake_host::Shown;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::Hwnd;

use super::{Pane, Reach, WindowSurfaces};
use crate::shared::Shared;
use crate::window::overlay_client;

/// 面の画素 `pixels` のうち範囲 `range`。面はまだ描かれていなければ短く、そのときの画素は作ったばかりの面の黒。
///
/// # 契約
/// - 後: `range` が面の中ならその画素、他は `range` の長さの 0 @test(a_child_draws_on_the_surface_the_host_sees)
fn painted(pixels: &[u8], range: core::ops::Range<usize>) -> Vec<u8> {
    let length = range.len();
    pixels.get(range).map(<[u8]>::to_vec).absent_with(Absent::Unset, || vec![0; length])
}

/// 幅と高さの組の大きさ。
pub(super) const fn sized((width, height): (u32, u32)) -> Size<u32> {
    Size { width, height }
}

impl WindowSurfaces {
    /// ウィンドウ `hwnd` のクライアントの画素のうち、バイトの範囲 `range` の写し (子の写しの全体を作らない)。
    ///
    /// # 契約
    /// - 拒む: ウィンドウか先祖が無ければ `None`
    /// - 後: クライアントの画素 (上から下への 32 ビットの行) のその範囲。子はいちばん上の親の面の中の画素、面の外と、まだ描いていない面は 0 @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(a_child_draws_on_the_surface_the_host_sees) @test(a_hung_drawing_is_painted_when_read)
    #[flux_rs::spec(fn(&mut Self, Pane, core::ops::Range<usize>) -> Option<Vec<u8>>)]
    pub fn pixels_in(&mut self, pane: Pane, range: core::ops::Range<usize>) -> Option<Vec<u8>> {
        let hwnd = match pane {
            Pane::Client(hwnd) => hwnd,
            Pane::Whole(hwnd) => {
                let window = self.windows.get_mut(&hwnd)?;
                let (client, layer) = (window.client, self.frames.get(&hwnd)?);
                return Some(window.canvas.lend(|canvas| layer.read(client, canvas, range)));
            }
        };
        let (root, shared) = self.shared(hwnd)?;
        Some(self.windows.get_mut(&root)?.canvas.lend(|pixels| match shared {
            Some(shared) => shared.lift(pixels, range),
            None => painted(pixels, range),
        }))
    }

    /// ウィンドウ `hwnd` の面を `shown` にして、描いた印を付ける。子のウィンドウでなければ、画素は読むときまで塗らない。
    ///
    /// # 契約
    /// - 前: `shown` はクライアントの大きさで、四つ目のバイトは 0 @caller
    /// - 拒む: ウィンドウか先祖が無ければ `None`
    /// - 後: 面の画素は `shown` の画素。子はいちばん上の親の面の中の自分の所だけ @test(a_hung_drawing_is_painted_when_read) @test(sake::guests d3d9state::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Hwnd, Shown) -> Option<()>)]
    pub(super) fn hang(&mut self, hwnd: Hwnd, shown: Shown) -> Option<()> {
        let (root, shared) = self.shared(hwnd)?;
        let window = self.windows.get_mut(&root)?;
        window.drawn = true;
        match shared {
            Some(shared) => window.canvas.lend(|canvas| shared.lower(canvas, &shown.into_pixels())),
            None => window.canvas = shown,
        }
        Some(())
    }

    /// 大きさ `size` の画面の画素 (青・緑・赤・0 の並び、上の行から)。`front_first` は重なりの上から並べたウィンドウ。
    ///
    /// # 契約
    /// - 後: 見えるウィンドウのクライアントを Z 順の奥から重ねた画素。他は 0 @test(sake::guests d3d8cursor::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Size<u32>, &[Hwnd]) -> Vec<u8>)]
    pub fn screen_pixels(&mut self, size: Size<u32>, front_first: &[Hwnd]) -> Vec<u8> {
        let mut screen = vec![0; Shared::len(size)];
        for hwnd in front_first.iter().rev() {
            let Some(window) = self.windows.get_mut(hwnd).filter(|window| window.reach == Reach::Shown) else { continue };
            let client = window.client;
            window.canvas.lend(|pixels| overlay_client(&mut screen, size, client, pixels));
        }
        screen
    }

    /// ウィンドウ `hwnd` のクライアントの面を `draw` で書き、書けたら描いた印を付ける。
    ///
    /// # 契約
    /// - 拒む: ウィンドウか先祖が無ければ `None`、`draw` が拒めばその誤り
    /// - 後: `draw` の書いた画素に描いた印を付けた。子はいちばん上の親の面の中の写しに書いて戻す @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(a_child_draws_on_the_surface_the_host_sees)
    /// - 順序: 面を伸ばしてから書き、描いた印を付ける
    #[flux_rs::spec(fn<E, F>(&mut Self, Hwnd, F) -> Option<Result<(), E>>)]
    pub fn draw<E, F: FnOnce(&mut Vec<u8>) -> Result<(), E>>(&mut self, hwnd: Hwnd, draw: F) -> Option<Result<(), E>> {
        let (root, shared) = self.shared(hwnd)?;
        let window = self.windows.get_mut(&root)?;
        let size = window.client.size();
        let drawn = window.canvas.lend(|canvas| {
            canvas.resize(Shared::len(sized(size)), 0);
            let Some(shared) = shared else { return draw(canvas) };
            let mut pixels = shared.lift(canvas, 0..Shared::len(shared.size()));
            let drawn = draw(&mut pixels);
            if drawn.is_ok() {
                shared.lower(canvas, &pixels);
            }
            drawn
        });
        window.drawn |= drawn.is_ok();
        Some(drawn)
    }

    /// `pane` の画素のバイトの範囲 `start..` に `bytes` を書き、描いた印を付ける。ウィンドウか先祖が無いか、範囲が面の外
    /// なら `None`。
    ///
    /// # 契約
    /// - 拒む: ウィンドウか先祖が無いか、範囲が面の外なら `None`
    /// - 後: 範囲の画素は `bytes`。ウィンドウの全体ではクライアントの所はクライアントの面、他は枠の層に書く。手間は `bytes` の長さに比例する (ウィンドウの全体を作らない) @test(a_range_of_the_whole_window_changes_only_itself) @test(sake::windc a_drawing_on_the_frame_reaches_the_host)
    #[flux_rs::spec(fn(&mut Self, Pane, usize, &[u8]) -> Option<()>)]
    pub fn write(&mut self, pane: Pane, start: usize, bytes: &[u8]) -> Option<()> {
        match pane {
            Pane::Client(hwnd) => {
                let range = start..start.checked_add(bytes.len())?;
                let written = self.draw(hwnd, |canvas| canvas.get_mut(range).map(|to| to.copy_from_slice(bytes)).ok_or(()))?;
                written.ok()
            }
            Pane::Whole(hwnd) => {
                let window = self.windows.get_mut(&hwnd)?;
                let (client, layer) = (window.client, self.frames.get_mut(&hwnd)?);
                window.canvas.lend(|canvas| {
                    canvas.resize(Shared::len(sized(client.size())), 0);
                    layer.write(client, canvas, start, bytes)
                })?;
                window.drawn = true;
                Some(())
            }
        }
    }

    /// ウィンドウ `hwnd` のクライアントの全ての画素を、面の行ごとに `draw` に直に書かせ、描いた印を付ける。前の画素を読まない絵
    /// (動画の一枚) のためで、子の写しを作って戻す [`WindowSurfaces::draw`] より速い。
    ///
    /// # 契約
    /// - 拒む: ウィンドウか先祖が無ければ `None`
    /// - 後: 面の中に見えるクライアントの行ごとに、上から順に、クライアントの中の行・初めの列と、その画素の並びで `draw` を呼び、描いた印を付けた @test(sake::guests mcivideo::the_default_host_matches_windows) @test(a_child_draws_on_the_surface_the_host_sees)
    /// - 順序: 書いてから描いた印を付ける
    #[flux_rs::spec(fn<F>(&mut Self, Hwnd, F) -> Option<()>)]
    pub fn cover<F: FnMut(usize, usize, &mut [u8])>(&mut self, hwnd: Hwnd, draw: F) -> Option<()> {
        let (root, shared) = self.shared(hwnd)?;
        let window = self.windows.get_mut(&root)?;
        let shared = shared.absent_with(Absent::Declined, || Shared::whole(sized(window.client.size())));
        window.canvas.lend(|canvas| shared.rows(canvas, draw));
        window.drawn = true;
        Some(())
    }
}
