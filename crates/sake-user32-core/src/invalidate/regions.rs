//! `InvalidateRgn`・`ValidateRgn`・`GetUpdateRgn`。GDI の領域のオブジェクトと消去の送信は DLL に尋ねる。
//!
//! Windows 実機の guest/validate.golden と validatemore.golden。

use sake_core::end::Broken;
use sake_gdi32_core::regions::complexity;
use sake_raster::gdi::region::{Area, Mode, Region, combine_scanline};
use sake_save::Save;
use sake_winapi::args::{Bool32, Hrgn, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use super::{Change, View, change, client_area, refused};
use crate::border::Border;
use crate::cases::User32Case;
use crate::stray::missing;

impl View<'_> {
    /// 呼んだスレッドのウィンドウ `hwnd` なら `None`、無いウィンドウ (NULL も) なら失敗の答え。
    fn absent_window(&self, hwnd: Hwnd) -> Result<Option<Answer>, Halt> {
        if !self.windows.contains_key(&hwnd) {
            return missing(&self.strays, hwnd, FALSE).map(Some);
        }
        self.own(hwnd)?;
        Ok(None)
    }

    /// ウィンドウ `hwnd` のクライアントの全体を `change` のとおりに変える矩形。
    fn whole(&self, hwnd: Hwnd) -> Result<Vec<Area>, Halt> {
        Ok(vec![client_area(self.windows, hwnd).map_err(Halt::Broken)?])
    }

    /// ウィンドウ `hwnd` の更新の領域を `areas` で変える。
    fn apply_areas(&mut self, hwnd: Hwnd, areas: &[Area], how: Change) -> Result<(), Halt> {
        change(self.windows, self.paints, hwnd, areas, how).map_err(Halt::Broken)
    }
}

/// 領域のオブジェクトの矩形を尋ねる (領域でなければ `None`)。
#[derive(Clone, Copy, Debug)]
pub struct RegionAreas(pub u32);

impl Ask for RegionAreas {
    type Reply = Option<Vec<Area>>;
}

/// 変える領域を尋ねる呼び出し。
#[derive(Clone, Copy, Debug, Save)]
pub struct Changing {
    hwnd: Hwnd,
    erase: bool,
}

/// `InvalidateRgn`。
///
/// # 契約
/// - 拒む: 別のスレッドのウィンドウは止まる
/// - 後: 領域 (NULL はクライアントの全体) を更新の領域に足して TRUE。領域でなければ何も足さずに TRUE。動画を映すウィンドウは何も変えない。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE @test(a_whole_client_is_invalidated) @test(sake::guests validate::the_default_host_matches_windows) @test(sake::guests validatemore::the_default_host_matches_windows)
pub struct InvalidateRgn;

impl Operation for InvalidateRgn {
    type Args = (Hwnd, Hrgn, Bool32);
    type State<'a> = View<'a>;
    type Ask = RegionAreas;
    type Next = Changing;

    fn start(mut view: View<'_>, (hwnd, region, erase): (Hwnd, Hrgn, Bool32)) -> Result<Step<RegionAreas, Changing>, Halt> {
        if let Some(answer) = view.absent_window(hwnd)? {
            return Ok(Step::Done(answer));
        }
        let changing = Changing { hwnd, erase: erase.0 != 0 };
        if view.screens.is_screen(hwnd) {
            return Ok(Step::Done(Answer::new(TRUE)));
        }
        if region.0 != 0 {
            return Ok(Step::Ask(RegionAreas(region.0), changing));
        }
        let areas = view.whole(hwnd)?;
        view.apply_areas(hwnd, &areas, Change::Add { erase: changing.erase })?;
        Ok(Step::Done(Answer::new(TRUE)))
    }

    fn resume(mut view: View<'_>, Changing { hwnd, erase }: Changing, areas: Option<Vec<Area>>) -> Result<Step<RegionAreas, Changing>, Halt> {
        if let Some(areas) = areas {
            view.apply_areas(hwnd, &areas, Change::Add { erase })?;
        }
        Ok(Step::Done(Answer::new(TRUE)))
    }
}

/// `ValidateRgn`。
///
/// # 契約
/// - 拒む: 別のスレッドのウィンドウは止まる
/// - 後: 領域 (NULL はクライアントの全体) を更新の領域から減らして TRUE。領域でなければ何も減らさず ERROR_INVALID_HANDLE で TRUE。無いウィンドウと NULL は ERROR_INVALID_WINDOW_HANDLE で FALSE @test(a_whole_client_is_invalidated) @test(sake::guests validate::the_default_host_matches_windows)
pub struct ValidateRgn;

impl Operation for ValidateRgn {
    type Args = (Hwnd, Hrgn);
    type State<'a> = View<'a>;
    type Ask = RegionAreas;
    type Next = Hwnd;

    fn start(mut view: View<'_>, (hwnd, region): (Hwnd, Hrgn)) -> Result<Step<RegionAreas, Hwnd>, Halt> {
        if let Some(answer) = view.absent_window(hwnd)? {
            return Ok(Step::Done(answer));
        }
        if region.0 != 0 {
            return Ok(Step::Ask(RegionAreas(region.0), hwnd));
        }
        let areas = view.whole(hwnd)?;
        view.apply_areas(hwnd, &areas, Change::Cut)?;
        Ok(Step::Done(Answer::new(TRUE)))
    }

    fn resume(mut view: View<'_>, hwnd: Hwnd, areas: Option<Vec<Area>>) -> Result<Step<RegionAreas, Hwnd>, Halt> {
        let Some(areas) = areas else { return Ok(Step::Done(Answer::fail(WinError::INVALID_HANDLE, TRUE))) };
        view.apply_areas(hwnd, &areas, Change::Cut)?;
        Ok(Step::Done(Answer::new(TRUE)))
    }
}

/// `GetUpdateRgn` が DLL へ頼むこと。
#[derive(Debug)]
pub enum UpdateAsk {
    /// 領域 `region` のオブジェクトを `update` にする。
    Store {
        /// 領域のハンドル。
        region: u32,
        /// 更新の領域。
        update: Region,
    },
    /// ウィンドウに `WM_ERASEBKGND` を送り、戻れば `kind` を返す。
    Erase {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 領域の種類。
        kind: u32,
    },
}

impl Ask for UpdateAsk {
    /// [`UpdateAsk::Store`] は領域のオブジェクトだったか。
    type Reply = bool;
}

/// 領域を書いた後に消去を送るか決める呼び出し。
#[derive(Clone, Copy, Debug, Save)]
pub struct Storing {
    hwnd: Hwnd,
    kind: u32,
    empty: bool,
    erase: bool,
}

/// `GetUpdateRgn`。
///
/// # 契約
/// - 拒む: 別のスレッドのウィンドウ、枠をまだ描いていない子の消去は止まる
/// - 後: 領域のオブジェクトを更新の領域 (見えないウィンドウは空) にして、その種類を返す。`erase` で消去の印があれば、先に `WM_ERASEBKGND` を送る。領域でなければ NULLREGION、NULL は ERROR_INVALID_HANDLE で 0、無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(an_erase_is_sent_after_storing) @test(sake::guests validate::the_default_host_matches_windows) @test(sake::guests validatemore::the_default_host_matches_windows)
pub struct GetUpdateRgn;

impl Operation for GetUpdateRgn {
    type Args = (Hwnd, Hrgn, Bool32);
    type State<'a> = View<'a>;
    type Ask = UpdateAsk;
    type Next = Storing;

    fn start(view: View<'_>, (hwnd, region, erase): (Hwnd, Hrgn, Bool32)) -> Result<Step<UpdateAsk, Storing>, Halt> {
        if let Some(answer) = view.absent_window(hwnd)? {
            return Ok(Step::Done(answer));
        }
        if region.0 == 0 {
            return Ok(Step::Done(Answer::fail(WinError::INVALID_HANDLE, 0)));
        }
        let update = if view.windows.shown(hwnd) {
            let paint = view.paints.get(hwnd).ok_or(Halt::Broken(Broken::State("ウィンドウが無い")))?;
            // WS_CLIPCHILDREN のウィンドウは子の下を領域に含めない (GetUpdateRect は含める。guest/listscroll.golden)。
            match view.windows.visible_part(hwnd) {
                Some(part) => combine_scanline(paint.update.areas(), part.areas(), Mode::And),
                None => combine_scanline(paint.update.areas(), &[], Mode::Or),
            }
        } else {
            Region::default()
        };
        let storing = Storing { hwnd, kind: complexity(&update), empty: update.is_empty(), erase: erase.0 != 0 };
        Ok(Step::Ask(UpdateAsk::Store { region: region.0, update }, storing))
    }

    fn resume(view: View<'_>, Storing { hwnd, kind, empty, erase }: Storing, stored: bool) -> Result<Step<UpdateAsk, Storing>, Halt> {
        if !stored {
            return Ok(Step::Done(Answer::new(complexity(&Region::default()))));
        }
        let paint = view.paints.get(hwnd).ok_or(Halt::Broken(Broken::State("ウィンドウが無い")))?;
        if !erase || empty || !paint.erase {
            return Ok(Step::Done(Answer::new(kind)));
        }
        if paint.border == Border::Unpainted {
            return Err(refused(User32Case::EraseBeforeFrame));
        }
        // 消去を送る頼みは戻らずに呼び出しを終えるので、続きは無い。
        Ok(Step::Ask(UpdateAsk::Erase { hwnd, kind }, Storing { hwnd, kind, empty, erase: false }))
    }
}
