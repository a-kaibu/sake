//! ウィンドウの面の画素と、それを書く唯一の道。
//!
//! 子のウィンドウは自分の面を持たず、いちばん上の親の面に描く ([`super::shared`])。面の欄はこのファイルの外から見えないので、GDI も
//! DirectDraw も動画も [`User::draw`] か [`User::cover`] を通り、子の面だけに書いて画面に出ないことは起こらない。

use super::shared::Shared;
use super::{Hwnd, User};
use crate::host::Shown;
use crate::win::drawing::Drawing;

/// ウィンドウのクライアントの画素 (32 ビット、上から下への行)。最初に描くまでは空。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Canvas {
    /// 塗った画素。
    Painted(Vec<u8>),
    /// Direct3D の見せた面。画素は、誰かが読むか書くときに塗る。
    Hung(Box<Drawing>),
}

impl Default for Canvas {
    /// # 契約
    /// - 後: まだ描いていない面 @test(a_child_draws_on_the_surface_the_host_sees)
    fn default() -> Self {
        Canvas::Painted(Vec::new())
    }
}

impl Canvas {
    /// 塗った画素を `act` に貸す。
    ///
    /// # 契約
    /// - 後: `act` の答え。面は `act` の残した画素 @test(a_hung_drawing_is_painted_when_read) @test(a_child_draws_on_the_surface_the_host_sees)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 画素はどの値でも (そのまま渡すだけ)
    #[flux_rs::spec(fn<R, F>(&mut Self, F) -> R)]
    fn lend<R, F: FnOnce(&mut Vec<u8>) -> R>(&mut self, act: F) -> R {
        let mut pixels = match std::mem::take(self) {
            Canvas::Painted(pixels) => pixels,
            Canvas::Hung(drawing) => drawing.into_pixels(),
        };
        let answer = act(&mut pixels);
        *self = Canvas::Painted(pixels);
        answer
    }

    /// 描いた画素があるか。
    ///
    /// # 契約
    /// - 後: 塗った画素が一つでもあるか、見せた面を持っていれば真 @test(a_moved_form_is_shown_again) @test(a_hung_drawing_is_painted_when_read)
    ///
    /// 篩型で絞らない: 面はどの値でも (種類と長さを見るだけ)
    #[flux_rs::spec(fn(&Self) -> bool)]
    const fn is_drawn(&self) -> bool {
        match self {
            Canvas::Painted(pixels) => !pixels.is_empty(),
            Canvas::Hung(_) => true,
        }
    }

    /// クライアントの大きさが `before` から `after` に変わった面を、描いてある所を左上をそろえて残して作り直す。
    ///
    /// # 契約
    /// - 後: まだ描いていなければ空のまま。他は画素を後の行の幅へ並べ直す ([`super::grow::relaid`]) @test(sake::guests formmove::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows) @test(a_resized_form_keeps_its_pixels)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 大きさはどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, (u32, u32), (u32, u32)))]
    pub(super) fn reflow(&mut self, before: (u32, u32), after: (u32, u32)) {
        self.lend(|pixels| {
            if !pixels.is_empty() {
                *pixels = super::grow::relaid(pixels, crate::guest::host_len(before.0), crate::guest::host_len(after.0), crate::guest::host_len(after.1));
            }
        });
    }
}

/// 前にホストへ見せてから面へ描いたか (画素と分けて、ウィンドウの状態の隙間に収める)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drawn(bool);

impl Drawn {
    /// 前にホストへ見せてから描いたか。
    ///
    /// # 契約
    /// - 後: 描いて、まだ見せていなければ真 @test(a_child_draws_on_the_surface_the_host_sees)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn unshown(self) -> bool {
        self.0
    }
}

impl User {
    /// ウィンドウ `hwnd` のクライアントの画素のうち、バイトの範囲 `range` の写し (子の写しの全体を作らない)。
    ///
    /// # 契約
    /// - 拒む: ウィンドウか先祖が無ければ `None`
    /// - 後: クライアントの画素 (上から下への 32 ビットの行) のその範囲。子はいちばん上の親の面の中の画素、面の外と、まだ描いていない面は 0 @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(a_child_draws_on_the_surface_the_host_sees) @test(a_hung_drawing_is_painted_when_read)
    /// - 変える: self.windows
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 範囲はどの値でも (外は 0)
    #[flux_rs::spec(fn(&mut Self, Hwnd, core::ops::Range<usize>) -> Option<Vec<u8>>)]
    pub(in crate::win) fn pixels_in(&mut self, hwnd: Hwnd, range: core::ops::Range<usize>) -> Option<Vec<u8>> {
        let shared = self.shared(hwnd);
        let root = self.root(hwnd)?;
        let canvas = &mut self.windows.get_mut(&root)?.canvas;
        Some(canvas.lend(|pixels| match shared {
            Some(shared) => shared.lift(pixels, range),
            None => pixels.get(range.clone()).map_or_else(|| vec![0; range.len()], <[u8]>::to_vec),
        }))
    }

    /// ウィンドウ `hwnd` の面を `drawing` にして、描いた印を付ける。子のウィンドウでなければ、画素は読むときまで塗らない。
    ///
    /// # 契約
    /// - 前: `drawing` はクライアントの大きさで、四つ目のバイトは 0 @caller
    /// - 拒む: ウィンドウか先祖が無ければ `None`
    /// - 後: 面の画素は `drawing` の画素。子はいちばん上の親の面の中の自分の所だけ @test(a_hung_drawing_is_painted_when_read) @test(sake::guests d3d9state::the_default_host_matches_windows)
    /// - 変える: self.windows
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, Hwnd, Drawing) -> Option<()>)]
    pub(in crate::win) fn hang(&mut self, hwnd: Hwnd, drawing: Drawing) -> Option<()> {
        let shared = self.shared(hwnd);
        let root = self.root(hwnd)?;
        let window = self.windows.get_mut(&root)?;
        window.drawn = Drawn(true);
        match shared {
            Some(shared) => window.canvas.lend(|canvas| shared.lower(canvas, &drawing.into_pixels())),
            None => window.canvas = Canvas::Hung(Box::new(drawing)),
        }
        Some(())
    }

    /// 大きさ `width` × `height` の画面の画素 (青・緑・赤・0 の並び、上の行から)。
    ///
    /// # 契約
    /// - 後: 見えるウィンドウのクライアントを Z 順の奥から重ねた画素。他は 0 @test(sake::guests d3d8cursor::the_default_host_matches_windows)
    /// - 変える: self.windows
    ///
    /// 篩型で絞らない: 大きさはどの値でも (画素を並べるだけ)
    #[flux_rs::spec(fn(&mut Self, (u32, u32)) -> Vec<u8>)]
    pub(in crate::win) fn screen_pixels(&mut self, (width, height): (u32, u32)) -> Vec<u8> {
        let mut screen = vec![0; Shared::len((width, height))];
        let whole = super::Rect { left: 0, top: 0, right: width.cast_signed(), bottom: height.cast_signed() };
        for hwnd in self.desktop.stack.front_first().iter().rev() {
            let Some(window) = self.windows.get_mut(hwnd) else { continue };
            let client = window.client;
            let Some(seen) = window.visible.then(|| super::monitors::clipped(whole, client)).flatten() else { continue };
            let row = |across: i32, y: i32, x: i32| crate::guest::host_len(y.unsigned_abs().saturating_mul(across.unsigned_abs()).saturating_add(x.unsigned_abs()).saturating_mul(4));
            let len = row(0, 0, seen.right.saturating_sub(seen.left));
            let across = client.right.saturating_sub(client.left);
            let canvas = &mut window.canvas;
            canvas.lend(|pixels| {
                for y in seen.top..seen.bottom {
                    let from = row(across, y.saturating_sub(client.top), seen.left.saturating_sub(client.left));
                    let to = row(whole.right, y, seen.left);
                    if let (Some(to), Some(line)) = (screen.get_mut(to..to.saturating_add(len)), pixels.get(from..from.saturating_add(len))) {
                        to.copy_from_slice(line);
                    }
                }
            });
        }
        screen
    }

    /// ウィンドウ `hwnd` の面をクライアントの大きさにして `draw` で書き、書けたら描いた印を付ける。
    ///
    /// # 契約
    /// - 拒む: ウィンドウか先祖が無ければ `None`、`draw` が拒めばその誤り
    /// - 後: `draw` の書いた画素に描いた印を付けた。子はいちばん上の親の面の中の写しに書いて戻す @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(a_child_draws_on_the_surface_the_host_sees)
    /// - 変える: self.windows
    /// - 失敗: 変えうる self.windows — 面を伸ばした後か、`draw` が書く途中で止まる
    /// - 順序: 面を伸ばしてから書き、描いた印を付ける
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn<E, F>(&mut Self, Hwnd, F) -> Option<Result<(), E>>)]
    pub(in crate::win) fn draw<E, F: FnOnce(&mut Vec<u8>) -> Result<(), E>>(&mut self, hwnd: Hwnd, draw: F) -> Option<Result<(), E>> {
        let shared = self.shared(hwnd);
        let root = self.root(hwnd)?;
        let window = self.windows.get_mut(&root)?;
        let size = window.client.size();
        let drawn = window.canvas.lend(|canvas| {
            canvas.resize(Shared::len(size), 0);
            let Some(shared) = shared else { return draw(canvas) };
            let mut pixels = shared.lift(canvas, 0..Shared::len(shared.size()));
            let drawn = draw(&mut pixels);
            if drawn.is_ok() {
                shared.lower(canvas, &pixels);
            }
            drawn
        });
        if drawn.is_ok() {
            window.drawn = Drawn(true);
        }
        Some(drawn)
    }

    /// ウィンドウ `hwnd` のクライアントの全ての画素を、面の行ごとに `draw` に直に書かせ、描いた印を付ける。前の画素を読まない絵
    /// (動画の一枚) のためで、子の写しを作って戻す [`User::draw`] より速い。
    ///
    /// # 契約
    /// - 拒む: ウィンドウか先祖が無ければ `None`
    /// - 後: 面の中に見えるクライアントの行ごとに、上から順に、クライアントの中の行・初めの列と、その画素の並びで `draw` を呼び、描いた印を付けた @test(sake::guests mcivideo::the_default_host_matches_windows) @test(a_child_draws_on_the_surface_the_host_sees)
    /// - 変える: self.windows
    /// - 順序: 書いてから描いた印を付ける
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn<F>(&mut Self, Hwnd, F) -> Option<()>)]
    pub(in crate::win) fn cover<F: FnMut(usize, usize, &mut [u8])>(&mut self, hwnd: Hwnd, draw: F) -> Option<()> {
        let shared = self.shared(hwnd);
        let root = self.root(hwnd)?;
        let window = self.windows.get_mut(&root)?;
        let shared = shared.unwrap_or_else(|| Shared::whole(root, window.client.size()));
        window.canvas.lend(|canvas| shared.rows(canvas, draw));
        window.drawn = Drawn(true);
        Some(())
    }

    /// ウィンドウ `hwnd` の面に描いた画素があれば、場所か大きさが変わったので同じ画素をもう一度見せる印を付ける。
    ///
    /// # 契約
    /// - 後: 面が空でなければ描いた印が付く。空の面とウィンドウの無い番号では何も変えない @test(sake::guests formmove::the_default_host_matches_windows) @test(a_moved_form_is_shown_again)
    /// - 変える: self.windows
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, Hwnd))]
    pub(super) fn redraw_same(&mut self, hwnd: Hwnd) {
        if let Some(window) = self.windows.get_mut(&hwnd) && window.canvas.is_drawn() {
            window.drawn = Drawn(true);
        }
    }

    /// いちばん上の親 `root` の面を前に見せてから描いていれば、その画素を渡して描いた印を消す。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無いか、前に見せてから描いていなければ `None`
    /// - 後: 面の画素か見せた面の写し。描いた印は無い @test(a_child_draws_on_the_surface_the_host_sees)
    /// - 変える: self.windows
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, Hwnd) -> Option<Shown>)]
    pub(super) fn take_drawn(&mut self, root: Hwnd) -> Option<Shown> {
        let window = self.windows.get_mut(&root)?;
        let Drawn(drawn) = core::mem::take(&mut window.drawn);
        drawn.then(|| match &window.canvas {
            Canvas::Painted(pixels) => Shown::Pixels(pixels.clone()),
            Canvas::Hung(drawing) => Shown::Drawing(drawing.clone()),
        })
    }
}

#[cfg(test)]
mod tests;
