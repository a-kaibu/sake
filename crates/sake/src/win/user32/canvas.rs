//! ウィンドウの面の画素と、それを書く唯一の道。
//!
//! 子のウィンドウは自分の面を持たず、いちばん上の親の面に描く ([`super::shared`])。面の欄はこのファイルの外から見えないので、GDI も
//! DirectDraw も動画も [`User::draw`] を通り、子の面だけに書いて画面に出ないことは起こらない。

use std::borrow::Cow;

use super::shared::Shared;
use super::{Hwnd, User};

/// ウィンドウの面。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Canvas {
    /// クライアントの画素 (32 ビット、上から下への行)。最初に描くまでは空。
    pixels: Vec<u8>,
    /// 前にホストへ見せてから描いたか。
    drawn: bool,
}

impl User {
    /// ウィンドウ `hwnd` のクライアントの画素。まだ描いていなければ短いか空。
    ///
    /// # 契約
    /// - 拒む: ウィンドウか先祖が無ければ `None`
    /// - 後: 面の画素。子はいちばん上の親の面の中の写し @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(a_child_draws_on_the_surface_the_host_sees)
    #[must_use]
    pub(in crate::win) fn pixels(&self, hwnd: Hwnd) -> Option<Cow<'_, [u8]>> {
        let root = self.root(hwnd)?;
        let canvas = &self.windows.get(&root)?.canvas;
        Some(match self.shared(hwnd) {
            Some(shared) => Cow::Owned(shared.lift(&canvas.pixels)),
            None => Cow::Borrowed(&canvas.pixels),
        })
    }

    /// ウィンドウ `hwnd` の面をクライアントの大きさにして `draw` で書き、書けたら描いた印を付ける。
    ///
    /// # 契約
    /// - 拒む: ウィンドウか先祖が無ければ `None`、`draw` が拒めばその誤り
    /// - 後: `draw` の書いた画素に描いた印を付けた。子はいちばん上の親の面の中の写しに書いて戻す @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(a_child_draws_on_the_surface_the_host_sees)
    /// - 変える: self.windows
    /// - 失敗: 変えうる self.windows — 面を伸ばした後か、`draw` が書く途中で止まる
    /// - 順序: 面を伸ばしてから書き、描いた印を付ける
    pub(in crate::win) fn draw<E, F: FnOnce(&mut Vec<u8>) -> Result<(), E>>(&mut self, hwnd: Hwnd, draw: F) -> Option<Result<(), E>> {
        let shared = self.shared(hwnd);
        let root = self.root(hwnd)?;
        let window = self.windows.get_mut(&root)?;
        let size = window.client.size();
        let canvas = &mut window.canvas;
        canvas.pixels.resize(Shared::len(size), 0);
        let drawn = match shared {
            Some(shared) => {
                let mut pixels = shared.lift(&canvas.pixels);
                let drawn = draw(&mut pixels);
                if drawn.is_ok() {
                    shared.lower(&mut canvas.pixels, &pixels);
                }
                drawn
            }
            None => draw(&mut canvas.pixels),
        };
        if drawn.is_ok() {
            canvas.drawn = true;
        }
        Some(drawn)
    }

    /// いちばん上の親 `root` の面を前に見せてから描いていれば、その画素を渡して描いた印を消す。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無いか、前に見せてから描いていなければ `None`
    /// - 後: 面の画素の写し。描いた印は無い @test(a_child_draws_on_the_surface_the_host_sees)
    /// - 変える: self.windows
    pub(super) fn take_drawn(&mut self, root: Hwnd) -> Option<Vec<u8>> {
        let canvas = &mut self.windows.get_mut(&root)?.canvas;
        core::mem::take(&mut canvas.drawn).then(|| canvas.pixels.clone())
    }
}
