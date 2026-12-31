//! user32 の状態のうち、ウィンドウの表とハンドルをキーにした表を一緒に動かす所。表そのものは [`sake_user32_core::windows`]。

use super::roles::Birth;
use super::{Family, Hwnd, NewWindow, User, Window};
use sake_gdi32::surface::Region;
use sake_gdi32::windowed::WindowSurfaces;

impl User {
    /// 作るウィンドウ `new` を、面と一緒に表の `hwnd` に入れ、ハンドルをキーにした表の覚えも置く。
    ///
    /// # 契約
    /// - 後: 表に入り、gdi32 の面の表にも同じ場所の描いていない面があり、描き直しの状態は何も待たない @test(sake::guests reframeshown::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut WindowSurfaces, Hwnd, NewWindow, Birth))]
    pub(super) fn open(&mut self, surfaces: &mut WindowSurfaces, hwnd: Hwnd, new: NewWindow, birth: Birth) {
        if matches!(new.family, Family::Child { .. }) {
            self.scrolls.born_child(hwnd, new.style);
        }
        self.windows.open(surfaces, hwnd, new);
        self.roles.put(hwnd, birth.role);
        self.words.reserve(hwnd, birth.extra);
        self.marks.set_cues(hwnd, birth.cues);
        self.marks.set_size_pending(hwnd, birth.size_pending);
        self.paints.open(hwnd);
    }

    /// ウィンドウ `hwnd` を、面と描き直しの状態と一緒に表から外す。
    ///
    /// # 契約
    /// - 拒む: 無いウィンドウなら `None` で何も変えない
    /// - 後: 外したウィンドウ。gdi32 の面と描き直しの状態も無い @test(sake::guests destroynest::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut WindowSurfaces, Hwnd) -> Option<Window>)]
    pub(super) fn close(&mut self, surfaces: &mut WindowSurfaces, hwnd: Hwnd) -> Option<Window> {
        let closed = self.windows.close(surfaces, hwnd)?;
        self.paints.close(hwnd);
        Some(closed)
    }

    /// ウィンドウ `hwnd` のクライアントの全体 (子のウィンドウは先祖のクライアントの中の所) と、見える子孫の見える所を更新の領域にして消去を求める。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無ければ `None` で何も変えない
    /// - 後: ウィンドウと見える子孫の全てが描き直しを待つ @test(sake::guests bootdlg::the_default_host_matches_windows)
    pub(super) fn invalidate_family(&mut self, hwnd: Hwnd) -> Option<()> {
        let client = self.windows.get(&hwnd)?.client();
        self.paints.get_mut(hwnd)?.renew(client);
        // 子は先祖のクライアントの外が描けない。見える所の無い子は描き直さない (guest/showpopup.golden の button)。
        if let Some(area) = self.windows.child_area(hwnd)
            && let Some(paint) = self.paints.get_mut(hwnd)
        {
            paint.erase = !area.is_empty();
            paint.update.replace(Region::rect(area));
        }
        for child in self.windows.descendants(hwnd) {
            if let Some(area) = self.windows.child_area(child).filter(|area| !area.is_empty())
                && let Some(entry) = self.paints.get_mut(child)
            {
                entry.update.replace(Region::rect(area));
                entry.erase = true;
            }
        }
        Some(())
    }

    /// ウィンドウ `hwnd` のいちばん上の親 (親の無いウィンドウは自分)。
    ///
    /// # 契約
    /// - 拒む: ウィンドウか、先祖のどれかが無ければ `None`
    /// - 後: 親を辿った先の、親の無いウィンドウ @test(sake::guests ctlpaint::the_default_host_matches_windows)
    #[must_use]
    pub(crate) fn root(&self, hwnd: Hwnd) -> Option<Hwnd> {
        let mut at = hwnd;
        loop {
            match self.windows.get(&at)?.family {
                Family::Top | Family::Owned { .. } => return Some(at),
                Family::Child { parent, .. } => at = parent,
            }
        }
    }
}

#[cfg(test)]
pub(super) mod tests;
