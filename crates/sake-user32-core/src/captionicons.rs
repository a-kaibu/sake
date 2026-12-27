//! ウィンドウごとのアイコンの覚え (WM_SETICON・WM_GETICON) と、題名の欄のためにアイコンを尋ねたかの表。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use core::num::NonZeroU32;

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::Hwnd;

/// ウィンドウの小さいアイコン。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Small {
    /// 無い。
    #[default]
    None,
    /// WM_SETICON の ICON_SMALL で置いたアイコン。
    Given(NonZeroU32),
    /// 大きいアイコンから作ったアイコン (小さいアイコンを置いていないとき)。
    Made(NonZeroU32),
}

/// ウィンドウのアイコンの覚え (WM_SETICON・WM_GETICON) と、題名の欄のためにアイコンを尋ねたか。
///
/// Windows 実機 (guest/seticon.golden・iconown.golden): WM_SETICON は種類ごとの前のアイコンを返し、尋ねた印を消す。小さいアイコンを
/// 置いていなければ、大きいアイコンから小さいアイコンを作り、ICON_SMALL2 だけがそれを答える。大きいアイコンが同じなら作り直さない。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Icons {
    /// WM_SETICON の ICON_BIG のアイコン。
    #[save(1)]
    big: Option<NonZeroU32>,
    /// 小さいアイコン ([`Icons::small`])。
    #[save(2)]
    small: Option<NonZeroU32>,
    /// 小さいアイコンが、大きいアイコンから作ったものか。
    #[save(3)]
    made: bool,
    /// 題名の欄のアイコンを WM_GETICON で尋ねたか。Windows 実機 guest/dragaccept.golden: 枠の変化 (SetMenu・DrawMenuBar・
    /// SWP_FRAMECHANGED・スクロールバーの範囲・動かす SetWindowPos)・WM_NCACTIVATE の既定の処理・WM_STYLECHANGED の既定の処理のうち
    /// 最初のものが尋ね、次の WM_SETICON まで尋ねない (guest/ncactcap.golden・menuicon.golden・seticon.golden も)。
    #[save(4)]
    asked: bool,
}

/// アイコンの種類 (WM_SETICON・WM_GETICON の wParam)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// ICON_SMALL2 (WM_GETICON だけ)。
    #[save(1)]
    SmallOrMade,
    /// ICON_SMALL。
    #[save(2)]
    Small,
    /// ICON_BIG。
    #[save(3)]
    Big,
}

impl Kind {
    /// WM_GETICON の wParam の種類。
    ///
    /// # 契約
    /// - 拒む: 0・1・2 の他なら `None`
    /// - 後: 0 は ICON_SMALL、1 は ICON_BIG、2 は ICON_SMALL2 @kani(user_icon_kind)
    #[must_use]
    #[flux_rs::spec(fn(u32) -> Option<Kind>)]
    pub const fn of(word: u32) -> Option<Kind> {
        match word {
            0 => Some(Kind::Small),
            1 => Some(Kind::Big),
            2 => Some(Kind::SmallOrMade),
            _ => None,
        }
    }

    /// WM_GETICON の wParam。
    ///
    /// # 契約
    /// - 後: [`Kind::of`] の逆 @kani(user_icon_kind)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn word(self) -> u32 {
        match self {
            Kind::Small => 0,
            Kind::Big => 1,
            Kind::SmallOrMade => 2,
        }
    }

    /// 題名の欄のために尋ねる順 (ICON_SMALL2・ICON_SMALL・ICON_BIG) の次の種類。
    ///
    /// # 契約
    /// - 拒む: 最後の ICON_BIG なら `None`
    /// - 後: 順の次の種類 @kani(user_icon_kind)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> Option<Kind>)]
    pub const fn next(self) -> Option<Kind> {
        match self {
            Kind::SmallOrMade => Some(Kind::Small),
            Kind::Small => Some(Kind::Big),
            Kind::Big => None,
        }
    }
}

/// 置いた後の小さいアイコンの扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Making {
    /// 覚えの小さいアイコンのまま。
    Keep,
    /// このアイコンから小さいアイコンを作る。
    From(NonZeroU32),
}

impl Icons {
    /// 小さいアイコン。
    ///
    /// # 契約
    /// - 後: [`Icons::with`] で置いたもの @kani(user_icons_set)
    #[flux_rs::spec(fn(Self) -> Small)]
    const fn small(self) -> Small {
        match (self.small, self.made) {
            (None, _) => Small::None,
            (Some(icon), false) => Small::Given(icon),
            (Some(icon), true) => Small::Made(icon),
        }
    }

    /// 小さいアイコンを `small` にした覚え。
    ///
    /// # 契約
    /// - 後: 小さいアイコンだけが替わる @kani(user_icons_set)
    #[flux_rs::spec(fn(Self, Small) -> Icons)]
    const fn with(self, small: Small) -> Icons {
        let (small, made) = match small {
            Small::None => (None, false),
            Small::Given(icon) => (Some(icon), false),
            Small::Made(icon) => (Some(icon), true),
        };
        Icons { small, made, ..self }
    }

    /// 今のアイコンで、題名の欄のアイコンをもう尋ねたか。
    ///
    /// # 契約
    /// - 後: 尋ねた印 @test(sake::guests fullwin::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub const fn asked(&self) -> bool {
        self.asked
    }

    /// WM_GETICON の答え (無ければ 0)。
    ///
    /// # 契約
    /// - 後: ICON_BIG は大きいアイコン、ICON_SMALL は置いた小さいアイコン、ICON_SMALL2 は置いたか作った小さいアイコン。無ければ 0 @kani(user_icons_set)
    #[must_use]
    #[flux_rs::spec(fn(Self, Kind) -> u32)]
    pub const fn get(self, kind: Kind) -> u32 {
        let icon = match (kind, self.small()) {
            (Kind::Big, _) => self.big,
            (Kind::Small | Kind::SmallOrMade, Small::Given(icon)) | (Kind::SmallOrMade, Small::Made(icon)) => Some(icon),
            (Kind::Small, Small::Made(_)) | (Kind::Small | Kind::SmallOrMade, Small::None) => None,
        };
        match icon {
            Some(icon) => icon.get(),
            None => 0,
        }
    }

    /// WM_SETICON で大きい (`big`) か小さいアイコンを `icon` にした後の覚えと、小さいアイコンを作るか。
    ///
    /// # 契約
    /// - 後: 置いた種類だけが `icon` になり、尋ねた印は消える。小さいアイコンが無くて大きいアイコンが在るとき、大きいアイコンを同じものに替えただけなら前に作ったもののまま、他は (小さいアイコンを前から無いのに NULL にしたときも) 大きいアイコンから作る (guest/bigicon.golden の small.null.twice)。大きいアイコンが無ければ作ったものは消える @kani(user_icons_set)
    #[must_use]
    #[flux_rs::spec(fn(Self, bool, Option<NonZeroU32>) -> (Icons, Making))]
    pub fn set(self, big: bool, icon: Option<NonZeroU32>) -> (Icons, Making) {
        let after = if big { icon } else { self.big };
        let given = match (big, self.small()) {
            (false, _) => icon,
            (true, Small::Given(small)) => Some(small),
            (true, Small::None | Small::Made(_)) => None,
        };
        let (small, making) = match (given, after, self.small()) {
            (Some(small), _, _) => (Small::Given(small), Making::Keep),
            (None, None, _) => (Small::None, Making::Keep),
            (None, Some(_), Small::Made(made)) if big && after == self.big => (Small::Made(made), Making::Keep),
            (None, Some(source), _) => (Small::None, Making::From(source)),
        };
        (Icons { big: after, asked: false, ..self }.with(small), making)
    }

    /// 大きいアイコンから作った小さいアイコンを置いた覚え。
    ///
    /// # 契約
    /// - 後: 小さいアイコンだけが作った `made` になる @kani(user_icons_set)
    #[must_use]
    #[flux_rs::spec(fn(Self, NonZeroU32) -> Icons)]
    pub const fn made(self, made: NonZeroU32) -> Icons {
        self.with(Small::Made(made))
    }
}

/// ウィンドウから、そのアイコンの覚えへ。覚えの無いウィンドウは、置いていず尋ねてもいない。
#[derive(Debug, Default, Save)]
#[save(transparent)]
pub struct CaptionIcons(BTreeMap<Hwnd, Icons>);

impl CaptionIcons {
    /// `window` の覚え。
    #[must_use]
    pub fn of(&self, window: Hwnd) -> Icons {
        self.0.get(&window).copied().absent_default(Absent::Unset)
    }

    /// `window` の覚えを `icons` にする。
    pub fn keep(&mut self, window: Hwnd, icons: Icons) {
        self.0.insert(window, icons);
    }

    /// `window` の尋ねた印を `asked` にする。
    pub fn mark_asked(&mut self, window: Hwnd, asked: bool) {
        let icons = Icons { asked, ..self.of(window) };
        self.keep(window, icons);
    }

    /// `icon` が、どれかのウィンドウの大きいアイコンから作った小さいアイコンか。
    #[must_use]
    pub fn is_made(&self, icon: u32) -> bool {
        self.0.values().any(|icons| matches!(icons.small(), Small::Made(made) if made.get() == icon))
    }

    /// 壊した `window` の覚えを捨てる。
    pub fn forget(&mut self, window: Hwnd) {
        self.0.remove(&window);
    }
}
