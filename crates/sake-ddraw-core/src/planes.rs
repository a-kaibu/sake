//! 面・色表・クリッパが持つ状態のうち、ほかのオブジェクトを指すのに番地だけを使うもの。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_raster::surface::plane::{Format, Rect};
use sake_save::Save;
use sake_winapi::args::Hwnd;

use crate::palette;

/// 作った DirectDraw への参照。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Owner {
    /// 作った DirectDraw のインターフェイス。
    pub face: u32,
    /// `face` に持つ参照の数。
    pub refs: u32,
}

impl Owner {
    /// 作った DirectDraw の参照を持たない面の持ち主 (DuplicateSurface の写し、ミップマップの段とキューブの面、試しに作る面)。
    ///
    /// # 契約
    /// - 後: `face` に持つ参照は 0 で、面が消えても本体の参照の数は変わらない @kani(ddraw_copies_hold_nothing) @test(a_borrowed_owner_holds_nothing) @test(sake::guests ddhold::any_working_host_matches_windows)
    #[must_use]
    pub const fn borrowed(face: u32) -> Self {
        Self { face, refs: 0 }
    }
}

/// 面の画素のメモリ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Backing {
    /// 画素の先頭の番地。
    pub pixels: u32,
    /// 確保した長さ。
    pub reserved: u32,
}

/// 一度の CreateSurface で共に作った面の中の位置。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Chain {
    /// 一つだけの面。
    None,
    /// 連鎖の先頭 (front buffer)。`next` は最初の裏の面。
    Front {
        /// 連鎖の次の面。
        next: u32,
        /// 裏の面の数 (GetSurfaceDesc の dwBackBufferCount)。
        backs: u32,
    },
    /// 連鎖の裏の面 (back buffer)。`next` は次の面 (最後は先頭)。
    Back {
        /// 連鎖の次の面。
        next: u32,
    },
    /// ミップマップやキューブマップの根の面。
    Whole {
        /// 付いている面。キューブマップなら面の旗の上から順に並び、最後が次の段。
        parts: Vec<u32>,
    },
    /// ミップマップの下の段か、キューブマップの根でない面。根の面と共に消える。
    Part {
        /// 付いている次の段 (最後の段なら空)。
        parts: Vec<u32>,
    },
}

impl Chain {
    /// ほかの面と共に消える面か。
    ///
    /// # 契約
    /// - 後: 連鎖の裏の面と、ミップマップやキューブマップの根でない面なら真 @test(sake::guests ddrefs::the_default_host_matches_windows) @test(sake::guests ddmips::the_default_host_matches_windows) @test(only_backs_and_parts_vanish_with_their_root)
    #[must_use]
    pub const fn is_part(&self) -> bool {
        match self {
            Chain::Back { .. } | Chain::Part { .. } => true,
            Chain::None | Chain::Front { .. } | Chain::Whole { .. } => false,
        }
    }
}

/// Lock している矩形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Held {
    /// 面の座標の矩形。
    pub area: Rect,
    /// 読むだけ (DDLOCK_READONLY) の Lock か。
    pub readonly: bool,
}

/// 色表の項目。
#[derive(Clone, Debug, Save)]
pub enum Entries {
    /// PALETTEENTRY (赤・緑・青・フラグ)。
    Colors(Vec<[u8; 4]>),
    /// DDPCAPS_8BITENTRIES の色表の、項目ごとの 1 バイト (実機: 作成・SetEntries・GetEntries が項目の数だけのバイトを渡す — kikizake ddpal の entries8)。
    Indices(Vec<u8>),
}

/// 色表の状態。
#[derive(Debug, Save)]
pub struct Palette {
    /// 作った DirectDraw。
    pub owner: Owner,
    /// 作ったときの DDPCAPS_* (GetCaps はこれを返す)。
    pub caps: u32,
    /// 深さに応じた数 (1 ビットなら 2、2 ビットなら 4、4 ビットなら 16、8 ビットなら 256) の項目。
    pub entries: Entries,
}

impl Palette {
    /// 面に付けられるか。
    ///
    /// # 契約
    /// - 前: `caps` は作った色表の DDPCAPS_*
    /// - 後: 8 ビットの色表の番号の面と、256 色の色表の組だけ真 @kani(ddraw_palettes_fit_indexed_surfaces) @test(only_256_colour_palettes_fit_indexed_surfaces)
    #[must_use]
    pub const fn fits(caps: u32, format: Format) -> bool {
        matches!(format, Format::Indexed8) && palette::colors(caps) == 256
    }
}

/// SetClipList の RGNDATA。
#[derive(Clone, Debug, Save)]
pub struct ClipList {
    /// rcBound。渡されたまま持つ (実機: GetClipList が同じ値を返す — kikizake ddclip の list)。
    pub bound: Rect,
    /// 矩形。渡された並びのまま持つ。
    pub rects: Vec<Rect>,
}

/// クリッパの状態。
#[derive(Debug, Save)]
pub struct Clipper {
    /// 作った DirectDraw。DirectDrawCreateClipper で作ったものはどの本体の子でもない (`None`)。
    pub owner: Option<Owner>,
    /// SetHWnd のウィンドウ。
    pub hwnd: Option<Hwnd>,
    /// SetClipList のリスト (決めていなければ `None`)。
    pub list: Option<ClipList>,
    /// CoCreateInstance で作って、Initialize をまだ呼んでいないか。
    pub pending: bool,
}
