//! 保存と復元と、入れ物。

use crate::status::Answer;
use crate::Gdiplus;
use crate::cases::GdiplusCase;
use crate::objects;
use crate::status::Status;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::EnumNumber;
use sake::win::args::GpGraphics;
use sake::win::args::Number;
use sake::win::ctx::Ctx;
use sake_gdiplus_rules::matrix::Matrix;
use sake_gdiplus_rules::page::Page;
use sake_gdiplus_rules::page::Unit;
use sake_gdiplus_rules::states::Kind;
use sake_vector::real::Real;
use super::Graphics;
use super::Settings;
use super::adjust;

impl Graphics {
    /// 今の設定を番号 `id` で保存する。
    pub(crate) fn save(&mut self, id: u32) {
        let held = self.settings();
        self.states.push(id, Kind::Saved, held);
    }

    /// 番号 `id` の入れ物を開ける。中は描き方を始めの設定にする。描く先と原点は外のまま。中の切り抜きは限り無しで、外の切り抜きと重ねて描く。
    /// 外の変換は中の描画に掛かり続ける。
    ///
    /// # 契約
    /// - 後: 単位と倍率と描き方は [`Graphics::on`] のもので、原点は変わらない @test(sake::guests gdipstate::the_default_host_matches_windows)
    pub(crate) fn open(&mut self, id: u32) {
        let base = self.world.contained(&self.base, self.page.dots());
        self.open_under(id, base);
    }

    /// 番号 `id` の入れ物を、外の変換 (移動は画素) を `base` にして開ける。
    fn open_under(&mut self, id: u32, base: Matrix) {
        let held = self.settings();
        let (outer, origin) = (held.seen(), held.origin);
        self.states.push(id, Kind::Contained, held);
        let fresh = Graphics::on(self.target).settings();
        self.take(Settings { origin, outer, ..fresh });
        self.base = base;
    }

    /// 番号 `id` の `kind` の積みを戻す。無ければ何も起きない。
    pub(crate) fn close(&mut self, id: u32, kind: Kind) {
        if let Some(held) = self.states.pop(id, kind) {
            self.take(held);
        }
    }
}

/// 描く先 `graphics` の状態を新しい番号で `put` して、番号を `out` へ書く。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、kome の失敗なら `End`
/// - 後: 描く先か出力先が NULL なら InvalidParameter で何も変えない。他は番号を書いて Ok @test(sake::guests gdipstate::the_default_host_matches_windows)
fn stack<F: FnOnce(&mut Graphics, u32)>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (graphics, out): (u32, Va), put: F) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    if let Err(status) = objects::held_object::<Graphics>(ctx, api, graphics)? {
        return Ok(status.reply());
    }
    let id = ctx.dll_mut().objects.state_id();
    if let Err(reply) = ctx.write_or_raise(out, &id.to_le_bytes())? {
        return Ok(reply);
    }
    adjust(ctx, api, graphics, |held| {
        put(held, id);
        Ok(())
    })
}

/// `GdipSaveGraphics(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`stack`] の拒むもの
/// - 後: [`Graphics::save`] した [`stack`] の答え @test(sake::guests gdipstate::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
pub(super) fn save_graphics(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    stack(ctx, "GdipSaveGraphics", (graphics.0, out), Graphics::save)
}

/// `GdipBeginContainer2(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`stack`] の拒むもの
/// - 後: [`Graphics::open`] した [`stack`] の答え @test(sake::guests gdipstate::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
pub(super) fn begin_container(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    stack(ctx, "GdipBeginContainer2", (graphics.0, out), Graphics::open)
}

/// 長方形 `src` (単位 `unit`) を `dst` へ移す入れ物を開ける。引数の長方形は四つの 32 ビットの値で、`real` で数にする。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`stack`] の拒むものと、潰れた `dst` は `End`
/// - 後: 単位が画素、ポイント、インチ、ドキュメント、ミリメートルの外か、どれかが NULL なら InvalidParameter。他は [`Matrix::mapping`] の入れ物を開ける [`stack`] の答え @test(sake::guests gdiprectc::the_default_host_matches_windows)
fn open_mapped(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (graphics, dst, src, unit, out): (u32, Va, Va, u32, Va), real: fn(u32) -> Real) -> Result<Reply, End> {
    if let Some(status) = objects::refused_pointers(ctx, &[out, dst, src]) {
        return Ok(status.reply());
    }
    let Some(unit) = Unit::of(unit).filter(|&unit| unit != Unit::Display) else { return Ok(Status::InvalidParameter.reply()) };
    let held = match objects::held_object::<Graphics>(ctx, api, graphics)? {
        Ok(held) => held.settings(),
        Err(status) => return Ok(status.reply()),
    };
    let dst = match ctx.read_or_raise::<[u32; 4]>(dst)? {
        Ok(words) => words.map(real),
        Err(reply) => return Ok(reply),
    };
    let src = match ctx.read_or_raise::<[u32; 4]>(src)? {
        Ok(words) => words.map(real),
        Err(reply) => return Ok(reply),
    };
    let mapping = Matrix::mapping(dst, src, Page { unit, scale: Real::ONE }.dots()).ok_or_else(|| unsupported(api, GdiplusCase::TransformedDrawing))?;
    let base = mapping.mapped(&held.world, &held.base, held.page.dots());
    stack(ctx, api, (graphics, out), |held, id| held.open_under(id, base))
}

/// `GdipBeginContainer(描く先, 移す先の長方形, 移す元の長方形, 単位, 出力先)`。
///
/// # 契約
/// - 拒む: [`open_mapped`] の拒むもの
/// - 後: [`open_mapped`] の答え @test(sake::guests gdiprectc::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va, Va, EnumNumber, Va)) -> Result<Reply, End>)]
pub(super) fn begin_rect_container(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, dst, src, unit, out): (GpGraphics, Va, Va, EnumNumber, Va)) -> Result<Reply, End> {
    open_mapped(ctx, "GdipBeginContainer", (graphics.0, dst, src, unit.0, out), Real::from_bits)
}

/// `GdipBeginContainerI(描く先, 移す先の長方形, 移す元の長方形, 単位, 出力先)`。
///
/// # 契約
/// - 拒む: [`open_mapped`] の拒むもの
/// - 後: 整数の長方形の [`open_mapped`] の答え @test(sake::guests gdiprectc::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va, Va, EnumNumber, Va)) -> Result<Reply, End>)]
pub(super) fn begin_rect_container_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, dst, src, unit, out): (GpGraphics, Va, Va, EnumNumber, Va)) -> Result<Reply, End> {
    open_mapped(ctx, "GdipBeginContainerI", (graphics.0, dst, src, unit.0, out), |word| Real::from_int(word.cast_signed()))
}

/// `GdipRestoreGraphics(描く先, 番号)`。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 保存の番号なら戻し、他は何もせず、描く先が NULL でなければ Ok @test(sake::guests gdipstate::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Number)) -> Result<Reply, End>)]
pub(super) fn restore_graphics(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, id): (GpGraphics, Number)) -> Result<Reply, End> {
    adjust(ctx, "GdipRestoreGraphics", graphics.0, |held| {
        held.close(id.0, Kind::Saved);
        Ok(())
    })
}

/// `GdipEndContainer(描く先, 番号)`。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 入れ物の番号なら閉じて外の設定に戻し、他は何もせず、描く先が NULL でなければ Ok @test(sake::guests gdipstate::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Number)) -> Result<Reply, End>)]
pub(super) fn end_container(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, id): (GpGraphics, Number)) -> Result<Reply, End> {
    adjust(ctx, "GdipEndContainer", graphics.0, |held| {
        held.close(id.0, Kind::Contained);
        Ok(())
    })
}
