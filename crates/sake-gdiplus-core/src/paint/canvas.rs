//! 描く先の画素の置き場所。

use super::*;

use sake_gdi32_core::lending::Lent;
use sake_gdiplus_rules::clip;
use sake_gdiplus_rules::graphics::{Graphics, Settings, Target};
use core::ops::Range;

use sake_gdiplus_rules::paint::area::Frame;
use sake_gdiplus_rules::paint::lent::Copy32;
use sake_gdiplus_rules::paint::row::Slot;
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::palette::Palette;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::{Access, Cause, MemFault};

use crate::cases::GdiplusCase;
use crate::image::calls::keyed;


/// 描く先の絵。
#[derive(Debug)]
pub(super) struct Canvas {
    /// 描く先。
    pub(super) held: Settings,
    /// 画素の持ち主。
    pub(super) onto: Onto,
    /// 絵の幅と高さ。
    pub(super) size: Size<u32>,
    /// 描く画素の [列, 行] の範囲。
    pub(super) clip: Clip,
    /// 借りた面の塗ってよい矩形。絵なら無い。
    pub(super) within: Option<Vec<clip::Block>>,
    /// 不透明な一色の、縁を滑らかにしない長方形の塗り。Windows は装置の面ではこれを GDI で塗り、画素の上位のバイトは 0 になる。
    pub(super) gdi_fill: bool,
}

/// 描く画素の持ち主。
#[derive(Clone, Copy, Debug)]
pub(super) enum Onto {
    /// 絵のポインタ。
    Image(u32),
    /// GDI の DC かウィンドウのクライアント域。
    Lent(Sheet),
}

/// 開いた画素の置き場所。
#[derive(Debug)]
pub(super) enum Store {
    /// ゲストのメモリ。
    Guest,
    /// 借りた面の行の写し。画素の番地は、写しの先頭からのバイトの位置。
    Lent {
        /// 借りた面。
        sheet: Sheet,
        /// 写した行。
        rows: Range<u32>,
        /// 写し。
        bytes: Vec<u8>,
        /// 塗った画素の上位のバイトを 0 にする。
        bare: bool,
    },
}

impl Store {
    /// 塗った画素の上位のバイトを 0 にするか。
    pub(super) const fn bare(&self) -> bool {
        matches!(self, Store::Lent { bare: true, .. })
    }

    /// 番地 `at` からの画素を `into` に読む。
    ///
    /// # 契約
    /// - 拒む: 読めなければ `MemFault`
    /// - 後: 置き場所のその番地のバイト @test(sake::guests gdipddb::the_default_host_matches_windows) @test(sake::guests gdipfill::the_default_host_matches_windows)
    /// - 失敗: 変えうる memory、into — 読むために借りる。ゲストの状態は変えない
    pub(super) fn read(&self, memory: &mut Guest<'_>, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        match self {
            Store::Guest => memory.read_into(at, into),
            Store::Lent { bytes, .. } => {
                let cells = Slot { at: at.get(), len: into.len() }.range().and_then(|range| bytes.get(range));
                into.copy_from_slice(cells.ok_or(Halt::Fault(MemFault { addr: at.get(), access: Access::Read, cause: Cause::NotPresent }))?);
                Ok(())
            }
        }
    }

    /// 番地 `at` からの画素を `from` にする。
    ///
    /// # 契約
    /// - 拒む: 書けなければ `MemFault`
    /// - 後: 置き場所のその番地のバイトが `from` @test(sake::guests gdipddb::the_default_host_matches_windows) @test(sake::guests gdipfill::the_default_host_matches_windows)
    pub(super) fn write(&mut self, memory: &mut Guest<'_>, at: Va, from: &[u8]) -> Result<(), Halt> {
        match self {
            Store::Guest => memory.write(at, from),
            Store::Lent { bytes, .. } => {
                let cells = Slot { at: at.get(), len: from.len() }.range().and_then(|range| bytes.get_mut(range));
                let cells = cells.ok_or(Halt::Fault(MemFault { addr: at.get(), access: Access::Write, cause: Cause::NotPresent }))?;
                cells.copy_from_slice(from);
                Ok(())
            }
        }
    }
}

impl Canvas {
    /// 描いてよい画素の、重ならない [列, 行] の範囲の並び。
    pub(super) fn areas(&self) -> Vec<[Range<u32>; 2]> {
        let Size { width, height } = self.size;
        let frame = Frame { size: Size { width, height }, limits: self.clip, lent: self.within.as_deref() };
        frame.paintable(self.held.seen().blocks())
    }
}

/// gdi32 の長方形の並びを合わせた領域。
fn covering(lent: &Lent) -> clip::Area {
    clip::covering(&lent.clip().iter().map(|rect| [rect.left, rect.top, rect.right, rect.bottom]).collect::<Vec<_>>())
}

/// GDI+ の描く先 `sheet` を借りる。向きか原点を変えた DC、gdi32 が描けない DC、32 ビットの色でない面は拒む。
fn lent(state: &State<'_>, sheet: Sheet) -> Result<Lent, Halt> {
    let refused = || Halt::Refused(GdiplusCase::PaintedDevice.into());
    if let Sheet::Dc(dc) = sheet {
        let turned = state.gdi.dc(dc).is_some_and(|held| held.attributes.layout() != 0 || held.place().map().shift() != Some(Point { x: 0, y: 0 }));
        if turned {
            return Err(refused());
        }
    }
    let lent = lending::lend_unclipped(state.gdi, sheet)?;
    if lent.colored() { Ok(lent) } else { Err(refused()) }
}

/// 描く先 `held` の絵。
///
/// # 契約
/// - 拒む: NULL のウィンドウ、向きか原点を変えた DC、gdi32 が描けない DC、32 ビットの色でない面は `PaintedDevice`
/// - 後: 絵なら絵の大きさ、DC かウィンドウなら借りる面の大きさと、描く先を作ったときの DC の切り抜きに重ねた塗ってよい所。絵が無ければその状態 @test(sake::guests gdipvis::the_default_host_matches_windows) @test(sake_gdiplus_core::paint::tests::a_surface_is_what_the_target_shows)
pub(super) fn canvas_of(state: &State<'_>, held: &Graphics) -> Result<Result<Canvas, Status>, Halt> {
    let canvas = |onto, size: Size<u32>, within| Canvas { held: held.settings(), onto, size, clip: [None; 2], within, gdi_fill: false };
    let sheet = match held.target {
        Target::Image(image) => return Ok(keyed(state.image.images, state.image.sheets, image)?.map(|(_, sheet)| canvas(Onto::Image(image), Size { width: sheet.plane.width, height: sheet.plane.height }, None))),
        Target::Dc(dc) => Sheet::Dc(Hgdi(dc)),
        Target::Window(0) => return Err(Halt::Refused(GdiplusCase::PaintedDevice.into())),
        Target::Window(window) => Sheet::Client(Hwnd(window)),
    };
    let lent = lent(state, sheet)?;
    Ok(Ok(canvas(Onto::Lent(sheet), lent.size(), Some(covering(&lent).met(&held.device).blocks().to_vec()))))
}

/// 描く先 `held` の、描いてよい面の画素の領域。
///
/// # 契約
/// - 後: 面の全体と、描く先を作ったときの DC の切り抜きの重なり。ウィンドウはクライアント域で、隠れた所も入る @test(sake::guests gdipvis::the_default_host_matches_windows) @test(sake_gdiplus_core::paint::tests::a_surface_is_what_the_target_shows)
pub(super) fn surface_of(state: &State<'_>, held: &Graphics) -> Result<Result<clip::Area, Status>, Halt> {
    let canvas = match canvas_of(state, held)? {
        Ok(canvas) => canvas,
        Err(status) => return Ok(Err(status)),
    };
    let window = match canvas.onto {
        Onto::Lent(sheet) => lending::client_extent(state.gdi, sheet),
        Onto::Image(_) => None,
    };
    Ok(Ok(clip::surface(window.absent(Absent::NotFound, canvas.size)).met(&held.device)))
}

/// 開いた描く先。
pub(super) enum Opened {
    /// 画素と色表と置き場所。
    Ready(Plane, Palette, Store),
    /// 描かずに終わる。
    Stopped(Drawn),
}

/// 描く先 `canvas` の画素と色表と置き場所を開く。借りた面なら描く行を写す。写しと分け合う絵は、分けてから描き直す。
pub(super) fn open(state: &mut State<'_>, canvas: &Canvas) -> Result<Opened, Halt> {
    match canvas.onto {
        Onto::Image(image) => Ok(match keyed(state.image.images, state.image.sheets, image)? {
            Ok((_, sheet)) if sheet.users != 1 => Opened::Stopped(Drawn::Split(image)),
            Ok((_, sheet)) if sheet.loan.is_some() => Opened::Stopped(Drawn::Done(Status::GenericError)),
            Ok((_, sheet)) => Opened::Ready(sheet.plane, sheet.palette.clone(), Store::Guest),
            Err(status) => Opened::Stopped(Drawn::Done(status)),
        }),
        Onto::Lent(sheet) => {
            let areas = canvas.areas();
            let top = areas.iter().map(|[_, lines]| lines.start).min().absent(Absent::Empty, 0);
            let bottom = areas.iter().map(|[_, lines]| lines.end).max().absent(Absent::Empty, 0);
            let Size { width, height } = canvas.size;
            let rows = top..bottom;
            let lent = lent(state, sheet)?;
            let values = lent.read(state.gdi, &mut state.image.guest, rows.clone())?;
            let bytes = values.into_iter().flat_map(u32::to_le_bytes).collect();
            let copy = Copy32 { width, top };
            let plane = Plane { format: PixelFormat::Rgb32, width, height, stride: copy.stride(), scan0: copy.origin() };
            Ok(Opened::Ready(plane, Palette::default(), Store::Lent { sheet, rows, bytes, bare: canvas.gdi_fill && lent.on_device() }))
        }
    }
}

/// 開いた置き場所 `store` を閉じる。借りた面なら写しを書き戻す。
pub(super) fn close(state: &mut State<'_>, store: Store) -> Result<(), Halt> {
    match store {
        Store::Guest => Ok(()),
        Store::Lent { sheet, rows, bytes, .. } => {
            let (cells, _) = bytes.as_chunks::<4>();
            let values: Vec<u32> = cells.iter().map(|cell| u32::from_le_bytes(*cell)).collect();
            lent(state, sheet)?.write(state.gdi, &mut state.image.guest, rows, &values)
        }
    }
}
