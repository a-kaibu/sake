//! 描いた面をホストへ見せる。

use sake_geom::Size;
use sake_host::screen::Viewer;
use sake_host::{Border, Frame, Output, Shown};
use sake_num::host_len;
use sake_winapi::args::Hwnd;

use super::WindowSurfaces;
use super::area::layout_of;
use super::frame::FrameLayer;
use super::layered::{Blend, Seen, overlap, unkeyed};

impl WindowSurfaces {
    /// ウィンドウ `hwnd` の面に描いた画素があれば、場所か大きさが変わったので同じ画素をもう一度見せる印を付ける。
    ///
    /// # 契約
    /// - 後: 面が空でなければ描いた印が付く。空の面とウィンドウの無い番号では何も変えない @test(sake::guests formmove::the_default_host_matches_windows) @test(a_moved_form_is_shown_again)
    #[flux_rs::spec(fn(&mut Self, Hwnd))]
    pub fn redraw_same(&mut self, hwnd: Hwnd) {
        if let Some(window) = self.windows.get_mut(&hwnd) {
            window.drawn |= window.canvas.is_drawn();
            let Some(layer) = self.frames.get_mut(&hwnd) else { return };
            layer.show_again();
            window.drawn = true;
        }
    }

    /// いちばん上の親 `root` の面を前に見せてから描いていれば、その画素を渡して描いた印を消す。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無いか、前に見せてから描いていなければ `None`
    /// - 後: 面の画素か見せた面の写し。描いた印は無い @test(a_child_draws_on_the_surface_the_host_sees)
    #[flux_rs::spec(fn(&mut Self, Hwnd) -> Option<Shown>)]
    pub(super) fn take_drawn(&mut self, root: Hwnd) -> Option<Shown> {
        let window = self.windows.get_mut(&root)?;
        core::mem::take(&mut window.drawn).then(|| window.canvas.clone())
    }

    /// 前に見せてから描いた面を持つウィンドウ (番号の順)。
    pub(super) fn unshown(&self) -> impl Iterator<Item = Hwnd> {
        self.windows.iter().filter_map(|(&hwnd, window)| window.drawn.then_some(hwnd))
    }

    /// 描いたウィンドウの面をホストへ見せる (前に見せてから描いていなければ何もしない)。子はいちばん上の親の面を見せる。
    ///
    /// # 契約
    /// - 後: 前に見せてから描いていれば、ウィンドウの面の画面をホストへの出力に足し (様式の書き換えで隠したウィンドウなら足さず)、描いた印を消す。描いていなければ何もしない @test(the_gui_scenario_matches_windows)
    pub fn present(&mut self, viewer: &mut Viewer<'_>, hwnd: Hwnd) {
        let Some(root) = self.root(hwnd) else { return };
        let Some(shown) = self.take_drawn(root) else { return };
        if self.style_hidden(root) {
            return;
        }
        let blend = match self.layers.seen(root) {
            Seen::Plain => Blend::default(),
            Seen::Unset => return,
            Seen::Blended(blend) => blend,
        };
        let Some(client) = self.windows.get(&root).map(|window| window.client) else { return };
        if let Some(layout) = layout_of(client) {
            let shown = shown.sized(host_len(layout.bytes()));
            let size = Size { width: layout.width(), height: layout.height() };
            let mut shape = self.outline(root);
            if let Some(key) = blend.keyed() {
                let seen = unkeyed(size, &shown.pixels(), key);
                shape = Some(match shape {
                    Some(within) => overlap(&within, &seen).into(),
                    None => seen.into(),
                });
            }
            viewer.outputs.push(Output::Frame(Frame { window: root.0, left: client.left, top: client.top, width: size.width, height: size.height, at: viewer.now, shown, shape, alpha: self.layers.opacity(root, blend) }));
        }
        if let Some(layer) = self.frames.get_mut(&root) {
            let (rect, shown) = (layer.rect, layer.take_unshown());
            if let (Some(pixels), sake_geom::Size { width, height }) = (shown, rect.size()) {
                viewer.outputs.push(Output::Border(Box::new(Border { window: root.0, left: rect.left, top: rect.top, width, height, at: viewer.now, shown: Shown::Pixels(pixels) })));
            }
        }
    }

    /// 画素のある全てのウィンドウの面を、もう一度ホストへ見せる。
    ///
    /// # 契約
    /// - 後: 画素のある面を、番号の順に一度ずつホストへの出力に足した。描いた印は変えない (まだ見せていない面は、見せるはずだった時にも見せる) @test(any_order_agrees_with_the_naive_table) @test(sake::saves the_screen_and_the_sounds_come_back)
    pub fn present_all(&mut self, viewer: &mut Viewer<'_>) {
        // 子は自分の面を持たないので、いちばん上の親だけを見せる (子からも見せると、親が二度渡って描いた印が消える)。
        let roots: Vec<Hwnd> = self.windows.iter().filter_map(|(&hwnd, window)| window.parent.is_none().then_some(hwnd)).collect();
        for hwnd in roots {
            let unshown = self.windows.get(&hwnd).is_some_and(|window| window.drawn);
            let border = self.frames.get(&hwnd).is_some_and(FrameLayer::unshown);
            self.redraw_same(hwnd);
            self.present(viewer, hwnd);
            if let Some(window) = self.windows.get_mut(&hwnd) {
                window.drawn = unshown;
            }
            if let Some(layer) = self.frames.get_mut(&hwnd) {
                layer.mark(border);
            }
        }
    }

    /// 他の DLL の面 (DirectDraw の主面) を写すために、ウィンドウの面を `draw` で書き換えてホストへ見せる。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無ければ `None`、`draw` が拒めばその誤り
    /// - 後: `draw` が書いたウィンドウの面をホストへの出力に足した @test(sake::guests ddclip::the_default_host_matches_windows)
    /// - 順序: 書いてから描いた印を付け、最後にホストへ見せる
    #[flux_rs::spec(fn<E, F>(&mut Self, &mut Viewer, Hwnd, F) -> Option<Result<(), E>>)]
    pub fn draw_over<E, F: FnOnce(&mut Vec<u8>) -> Result<(), E>>(&mut self, viewer: &mut Viewer<'_>, hwnd: Hwnd, draw: F) -> Option<Result<(), E>> {
        let drawn = self.draw(hwnd, draw)?;
        if drawn.is_ok() {
            self.present(viewer, hwnd);
        }
        Some(drawn)
    }

    /// ウィンドウ `hwnd` の面を、塗っていないかもしれない面 `shown` にしてホストへ見せる (Direct3D の Present)。
    ///
    /// # 契約
    /// - 前: `shown` はクライアントの大きさで、四つ目のバイトは 0 @caller
    /// - 拒む: ウィンドウが無ければ `None`
    /// - 後: 面を `shown` にし、ホストへの出力に足した @test(sake::guests d3d9state::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut Viewer, Hwnd, Shown) -> Option<()>)]
    pub fn hang_over(&mut self, viewer: &mut Viewer<'_>, hwnd: Hwnd, shown: Shown) -> Option<()> {
        self.hang(hwnd, shown)?;
        self.present(viewer, hwnd);
        Some(())
    }
}
