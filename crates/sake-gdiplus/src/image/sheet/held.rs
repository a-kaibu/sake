//! 絵の貸し出しと画素の置き場所の操作。

use super::*;

/// 無くなった画素の後始末をする。
///
/// # 契約
/// - 拒む: ole32 の流れでなければ `End`、返せないブロックなら `End`
/// - 後: 流れの参照を放し、ファイルを閉じ、ブロックを返す @test(sake::guests gdipshare::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, Discard) -> Result<(), End>)]
pub(crate) fn discard(ctx: &mut Ctx<'_, '_, Gdiplus>, Discard { block, source }: Discard) -> Result<(), End> {
    if let Some(source) = source {
        for _ in 0..source.holds {
            needs::count_stream(ctx, "GdipDisposeImage", source.stream, false)?;
        }
        if let Some(file) = source.file {
            needs::close_file(ctx, file, 0);
        }
    }
    match block {
        Some(block) => ctx.heap_return(block, "GdipAlloc のブロック"),
        None => Ok(()),
    }
}

impl Carry<Gdiplus> for Discard {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Gdiplus>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        discard(ctx, self)?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(End::Broken(Broken::State("その場で済む画素の後始末の頼みに、後からの知らせが届いた")))
    }
}

impl Carry<Gdiplus> for Need {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Gdiplus>, keep: Keep<N>) -> Result<Carried<Option<Vec<u32>>, N>, End> {
        match self {
            Need::Pixels(allocate) => allocate.carry(ctx, keep),
            Need::Discard(left) => {
                discard(ctx, left)?;
                Ok(Carried::Now(None, keep))
            }
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<Option<Vec<u32>>, End> {
        <Allocate as Carry<Gdiplus>>::received(arrived)
    }
}
