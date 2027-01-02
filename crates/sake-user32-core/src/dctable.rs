//! 渡したウィンドウの DC の表と、消去の残り。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_gdi32_core::dc::Hgdi;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::Hwnd;

use crate::endpaint::{Held, PaintDcs};
use crate::releasedc::{Origin, ReleaseDcs};
use crate::styles::{CS_CLASSDC, CS_OWNDC};
use crate::unregister::SharedDcs;

/// ウィンドウの DC の出どころ (返す関数が違う)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum DcKind {
    /// GetDC と GetWindowDC (ReleaseDC で返す)。
    Get,
    /// BeginPaint (EndPaint で返す)。
    Paint,
    /// CS_OWNDC のクラスのウィンドウが持つ DC (GetDC と BeginPaint が同じ DC を返し、ReleaseDC と
    /// EndPaint は消さない。選んだものと原点は残る)。
    Own,
    /// CS_CLASSDC のクラス (アトム) のウィンドウが分け合う一つの DC (GetDC と BeginPaint は同じ DC の描く先をそのウィンドウへ
    /// 移して返し、ReleaseDC と EndPaint は何も変えず、ウィンドウを壊しても残る。Windows 実機 guest/classdc.golden)。
    Class(u16),
}

impl DcKind {
    /// 様式 `style` のクラス `atom` のウィンドウが、消さずに使い続ける DC の種類。
    ///
    #[must_use]
    pub const fn kept(style: u32, atom: u16) -> Option<DcKind> {
        match (style & CS_OWNDC != 0, style & CS_CLASSDC != 0) {
            (true, false) => Some(DcKind::Own),
            (false, true) => Some(DcKind::Class(atom)),
            (false, false) | (true, true) => None,
        }
    }
}

/// 渡したウィンドウの DC。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct WindowDc {
    /// ウィンドウ。
    pub hwnd: Hwnd,
    /// 出どころ。
    pub kind: DcKind,
}

/// 渡したウィンドウの DC の表。返した DC は [`Dcs::release`] だけが外し、最後に返したものを覚える。
#[derive(Debug, Default, Save)]
pub struct Dcs {
    /// まだ返していない DC。
    given: BTreeMap<Hgdi, WindowDc>,
    /// 最後に返した DC と、そのウィンドウ (Windows は返した DC を次に渡すまで取っておくので、返した後の DC を NULL や
    /// 知らない値と区別する。guest/endstray.golden の twice・got)。
    released: Option<(Hgdi, Hwnd)>,
}

impl Dcs {
    /// まだ返していない DC。
    ///
    #[must_use]
    pub fn get(&self, dc: Hgdi) -> Option<WindowDc> {
        self.given.get(&dc).copied()
    }

    /// ウィンドウ `hwnd` へ渡したままの DC があるか。
    ///
    #[must_use]
    pub fn any_of(&self, hwnd: Hwnd) -> bool {
        self.given.values().any(|dc| dc.hwnd == hwnd)
    }

    /// 渡した DC を覚える。
    ///
    pub fn give(&mut self, dc: Hgdi, window: WindowDc) {
        self.given.insert(dc, window);
    }

    /// 種類 `kind` の使い続ける DC と、その描く先のウィンドウ。
    ///
    #[must_use]
    pub fn kept(&self, kind: DcKind, hwnd: Hwnd) -> Option<(Hgdi, Hwnd)> {
        let shared = matches!(kind, DcKind::Class(_));
        self.given.iter().find(|(_, dc)| dc.kind == kind && (shared || dc.hwnd == hwnd)).map(|(handle, dc)| (*handle, dc.hwnd))
    }

    /// DC を返す。
    pub fn release(&mut self, dc: Hgdi) {
        if let Some(window) = self.given.remove(&dc) {
            self.released = Some((dc, window.hwnd));
        }
    }

    /// `dc` がウィンドウ `hwnd` の、最後に返した DC か。
    #[must_use]
    pub fn released(&self, dc: Hgdi, hwnd: Hwnd) -> bool {
        self.released == Some((dc, hwnd))
    }

    /// 壊したウィンドウ `hwnd` の DC を忘れる。クラスの分け合う DC は残る (Windows 実機 guest/classdc.golden)。
    ///
    pub fn forget(&mut self, hwnd: Hwnd) {
        self.given.retain(|_, dc| dc.hwnd != hwnd || matches!(dc.kind, DcKind::Class(_)));
        if self.released.is_some_and(|(_, released)| released == hwnd) {
            self.released = None;
        }
    }
}

impl PaintDcs for Dcs {
    fn held(&self, dc: u32, hwnd: Hwnd) -> Option<Held> {
        let given = self.get(Hgdi(dc))?;
        Some(match given.kind {
            _ if given.hwnd != hwnd => Held::Other,
            DcKind::Paint | DcKind::Get => Held::Temporary,
            DcKind::Own | DcKind::Class(_) => Held::Kept,
        })
    }

    fn released(&self, dc: u32, hwnd: Hwnd) -> bool {
        Dcs::released(self, Hgdi(dc), hwnd)
    }
}

impl ReleaseDcs for Dcs {
    fn given(&self, dc: u32) -> Option<(Hwnd, Origin)> {
        let given = self.get(Hgdi(dc))?;
        Some((given.hwnd, match given.kind {
            DcKind::Get => Origin::Get,
            DcKind::Paint => Origin::Paint,
            DcKind::Own => Origin::Own,
            DcKind::Class(atom) => Origin::Class(atom),
        }))
    }

    fn released(&self, dc: u32, hwnd: Hwnd) -> bool {
        Dcs::released(self, Hgdi(dc), hwnd)
    }
}

impl SharedDcs for Dcs {
    fn shares(&self, atom: u16) -> bool {
        self.given.values().any(|dc| dc.kind == DcKind::Class(atom))
    }
}

/// WM_PAINT の手続きが戻ったウィンドウの様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Left {
    /// 見えるか。
    pub visible: bool,
    /// 消去を求められたままか。
    pub erase: bool,
    /// 更新の領域が空か。
    pub empty: bool,
}

/// WM_PAINT の手続きが戻ったウィンドウに、Windows が消去を送るか (見えていて、消去を求められたままで、更新の領域が残っている。
/// Windows 実機 guest/enddisp.golden)。
#[must_use]
pub const fn erase_left(Left { visible, erase, empty }: Left) -> bool {
    visible && erase && !empty
}
