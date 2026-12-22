//! ウィンドウの面の画素と、それを書く唯一の道。
//!
//! 子のウィンドウは自分の面を持たず、いちばん上の親の面に描く ([`super::shared`])。面の欄はこのファイルの外から見えないので、GDI も
//! DirectDraw も動画も [`User::draw`] か [`User::cover`] を通り、子の面だけに書いて画面に出ないことは起こらない。

use std::borrow::Cow;

use super::shared::Shared;
use super::{Hwnd, User};

/// ウィンドウのクライアントの画素 (32 ビット、上から下への行)。最初に描くまでは空。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Canvas(Vec<u8>);

impl Canvas {
    /// クライアントの大きさが `before` から `after` に変わった面を、描いてある所を左上をそろえて残して作り直す。
    ///
    /// # 契約
    /// - 後: まだ描いていなければ空のまま。他は画素を後の行の幅へ並べ直す ([`super::grow::relaid`]) @test(sake::guests formmove::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows) @test(a_resized_form_keeps_its_pixels)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 大きさはどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, (u32, u32), (u32, u32)))]
    pub(super) fn reflow(&mut self, before: (u32, u32), after: (u32, u32)) {
        if !self.0.is_empty() {
            self.0 = super::grow::relaid(&self.0, crate::guest::host_len(before.0), crate::guest::host_len(after.0), crate::guest::host_len(after.1));
        }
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
    /// ウィンドウ `hwnd` のクライアントの画素。まだ描いていなければ短いか空。
    ///
    /// # 契約
    /// - 拒む: ウィンドウか先祖が無ければ `None`
    /// - 後: 面の画素。子はいちばん上の親の面の中の写し @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(a_child_draws_on_the_surface_the_host_sees)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self, Hwnd) -> Option<Cow<[u8]>>)]
    pub(in crate::win) fn pixels(&self, hwnd: Hwnd) -> Option<Cow<'_, [u8]>> {
        let root = self.root(hwnd)?;
        let canvas = &self.windows.get(&root)?.canvas;
        Some(match self.shared(hwnd) {
            Some(shared) => Cow::Owned(shared.lift(&canvas.0)),
            None => Cow::Borrowed(&canvas.0),
        })
    }

    /// 大きさ `width` × `height` の画面の画素 (青・緑・赤・0 の並び、上の行から)。
    ///
    /// # 契約
    /// - 後: 見えるウィンドウのクライアントを Z 順の奥から重ねた画素。他は 0 @test(sake::guests d3d8cursor::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (画素を並べるだけ)
    #[flux_rs::spec(fn(&Self, (u32, u32)) -> Vec<u8>)]
    pub(in crate::win) fn screen_pixels(&self, (width, height): (u32, u32)) -> Vec<u8> {
        let mut screen = vec![0; Shared::len((width, height))];
        let whole = super::Rect { left: 0, top: 0, right: width.cast_signed(), bottom: height.cast_signed() };
        for window in self.desktop.zorder.iter().rev().filter_map(|hwnd| self.windows.get(hwnd)).filter(|window| window.visible) {
            let Some(seen) = super::monitors::clipped(whole, window.client) else { continue };
            let row = |across: i32, y: i32, x: i32| usize::try_from(i64::from(y).saturating_mul(i64::from(across)).saturating_add(i64::from(x)).saturating_mul(4)).unwrap_or(usize::MAX);
            let len = row(0, 0, seen.right.saturating_sub(seen.left));
            let across = window.client.right.saturating_sub(window.client.left);
            for y in seen.top..seen.bottom {
                let from = row(across, y.saturating_sub(window.client.top), seen.left.saturating_sub(window.client.left));
                let to = row(whole.right, y, seen.left);
                let line = window.canvas.0.get(from..from.saturating_add(len));
                if let (Some(to), Some(line)) = (screen.get_mut(to..to.saturating_add(len)), line) {
                    to.copy_from_slice(line);
                }
            }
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
        let canvas = &mut window.canvas.0;
        canvas.resize(Shared::len(size), 0);
        let drawn = match shared {
            Some(shared) => {
                let mut pixels = shared.lift(canvas);
                let drawn = draw(&mut pixels);
                if drawn.is_ok() {
                    shared.lower(canvas, &pixels);
                }
                drawn
            }
            None => draw(canvas),
        };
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
        shared.unwrap_or_else(|| Shared::whole(root, window.client.size())).rows(&mut window.canvas.0, draw);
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
        if let Some(window) = self.windows.get_mut(&hwnd) && !window.canvas.0.is_empty() {
            window.drawn = Drawn(true);
        }
    }

    /// いちばん上の親 `root` の面を前に見せてから描いていれば、その画素を渡して描いた印を消す。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無いか、前に見せてから描いていなければ `None`
    /// - 後: 面の画素の写し。描いた印は無い @test(a_child_draws_on_the_surface_the_host_sees)
    /// - 変える: self.windows
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, Hwnd) -> Option<Vec<u8>>)]
    pub(super) fn take_drawn(&mut self, root: Hwnd) -> Option<Vec<u8>> {
        let window = self.windows.get_mut(&root)?;
        let Drawn(drawn) = core::mem::take(&mut window.drawn);
        drawn.then(|| window.canvas.0.clone())
    }
}

#[cfg(test)]
mod tests;
