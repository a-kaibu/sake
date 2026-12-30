//! 描く先の画素の置き場所。

use super::*;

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
pub(crate) enum Store {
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
    pub(super) fn read(&self, memory: &mut Batch<'_, '_>, at: Va, into: &mut [u8]) -> Result<(), MemFault> {
        match self {
            Store::Guest => memory.read(at, into),
            Store::Lent { bytes, .. } => {
                let cells = Slot { at: at.get(), len: into.len() }.range().and_then(|range| bytes.get(range));
                into.copy_from_slice(cells.ok_or(MemFault { addr: at.get(), access: Access::Read, cause: Cause::NotPresent })?);
                Ok(())
            }
        }
    }

    /// 番地 `at` からの画素を `from` にする。
    ///
    /// # 契約
    /// - 拒む: 書けなければ `MemFault`
    /// - 後: 置き場所のその番地のバイトが `from` @test(sake::guests gdipddb::the_default_host_matches_windows) @test(sake::guests gdipfill::the_default_host_matches_windows)
    pub(super) fn write(&mut self, memory: &mut Batch<'_, '_>, at: Va, from: &[u8]) -> Result<(), MemFault> {
        match self {
            Store::Guest => memory.write(at, from),
            Store::Lent { bytes, .. } => {
                let cells = Slot { at: at.get(), len: from.len() }.range().and_then(|range| bytes.get_mut(range));
                let cells = cells.ok_or(MemFault { addr: at.get(), access: Access::Write, cause: Cause::NotPresent })?;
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

/// 描く先 `held` の絵。
pub(super) fn canvas_of(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, held: &Graphics) -> Result<Result<Canvas, Status>, End> {
    let canvas = |onto, (width, height), within| Canvas { held: held.settings(), onto, size: Size { width, height }, clip: [None; 2], within, gdi_fill: false };
    let sheet = match held.target {
        Target::Image(image) => return Ok(sheet::held_sheet(ctx, api, image)?.map(|sheet| canvas(Onto::Image(image), (sheet.plane.width, sheet.plane.height), None))),
        Target::Dc(dc) => Sheet::Dc(Hgdi(dc)),
        Target::Window(0) => return Err(unsupported(api, GdiplusCase::PaintedDevice)),
        Target::Window(window) => Sheet::Client(Hwnd(window)),
    };
    let lent = needs::lent(ctx, api, sheet)?;
    let size = lent.size();
    Ok(Ok(canvas(Onto::Lent(sheet), (size.width, size.height), Some(needs::covering(lent.clip()).met(&held.device).blocks().to_vec()))))
}

/// 描く先 `held` の、描いてよい面の画素の領域。
///
/// # 契約
/// - 拒む: [`canvas_of`] の拒むもの
/// - 後: 面の全体と、描く先を作ったときの DC の切り抜きの重なり。ウィンドウはクライアント域で、隠れた所も入る @test(sake::guests gdipvis::the_default_host_matches_windows) @test(sake::guests gdipclip::the_default_host_matches_windows)
pub(crate) fn surface_of(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, held: &Graphics) -> Result<Result<clip::Area, Status>, End> {
    let canvas = match canvas_of(ctx, api, held)? {
        Ok(canvas) => canvas,
        Err(status) => return Ok(Err(status)),
    };
    let Size { width, height } = canvas.size;
    let window = match canvas.onto {
        Onto::Lent(sheet) => sake_gdi32_core::lending::client_extent(&ctx.under().gdi, sheet),
        Onto::Image(_) => None,
    };
    Ok(Ok(clip::surface(window.absent(Absent::NotFound, Size { width, height })).met(&held.device)))
}

/// ポインタ `graphics` の描く先の絵。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`canvas_of`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter、他は [`canvas_of`] の答え @test(sake::guests gdipmodeb::the_default_host_matches_windows)
pub(super) fn cleared(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, graphics: u32) -> Result<Result<Canvas, Status>, End> {
    match objects::held_object::<Graphics>(ctx, api, graphics)? {
        Ok(held) => canvas_of(ctx, api, &held),
        Err(status) => Ok(Err(status)),
    }
}

/// 描く先 `canvas` の画素と色表と置き場所を開く。
///
/// # 契約
/// - 拒む: [`sheet::open_sheet`] と [`needs::read_lent`] の拒むもの
/// - 後: 絵なら [`sheet::open_sheet`] の答え、DC かウィンドウならその描く行の写しと空の色表 @test(sake::guests gdipdc::the_default_host_matches_windows) @test(sake::guests gdipddb::the_default_host_matches_windows)
pub(super) fn open(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, canvas: &Canvas) -> Result<Result<(Plane, Palette, Store), Reply>, End> {
    match canvas.onto {
        Onto::Image(image) => Ok(sheet::open_sheet(ctx, api, image)?.map(|(plane, palette)| (plane, palette, Store::Guest))),
        Onto::Lent(sheet) => {
            let areas = canvas.areas();
            let top = areas.iter().map(|[_, lines]| lines.start).min().absent(Absent::Empty, 0);
            let bottom = areas.iter().map(|[_, lines]| lines.end).max().absent(Absent::Empty, 0);
            let Size { width, height } = canvas.size;
            let rows = top..bottom;
            let (values, on_device) = needs::read_lent(ctx, api, sheet, rows.clone())?;
            let bytes = values.into_iter().flat_map(u32::to_le_bytes).collect();
            let copy = Copy32 { width, top };
            let plane = Plane { format: PixelFormat::Rgb32, width, height, stride: copy.stride(), scan0: copy.origin() };
            Ok(Ok((plane, Palette::default(), Store::Lent { sheet, rows, bytes, bare: canvas.gdi_fill && on_device })))
        }
    }
}

/// 開いた置き場所 `store` を閉じる。
///
/// # 契約
/// - 拒む: [`needs::write_lent`] の拒むもの
/// - 後: 借りた面なら写しを書き戻す @test(sake::guests gdipddb::the_default_host_matches_windows)
pub(super) fn close(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, store: Store) -> Result<(), End> {
    match store {
        Store::Guest => Ok(()),
        Store::Lent { sheet, rows, bytes, .. } => {
            let (cells, _) = bytes.as_chunks::<4>();
            let values: Vec<u32> = cells.iter().map(|cell| u32::from_le_bytes(*cell)).collect();
            needs::write_lent(ctx, api, sheet, rows, &values)
        }
    }
}
