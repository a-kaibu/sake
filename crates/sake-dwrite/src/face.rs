//! 書体の実体 (IDWriteFontFace) の方法に貸すものと、頼み ([`Needed`]) を運ぶ所。方法は [`sake_dwrite_core::faces::calls`]。

use sake_dwrite_core::faces::calls::{self, Glyphs, Needed, known_glyph};
use sake_dwrite_core::color::{Colors, Table as Colored};
use super::api::works;
use super::cases::DwriteCase;
use super::held::kind_at;
use super::object::{Kind, Lent};
use super::text::{measured, read_items};
use super::{Dwrite, needs};
use core::fmt::Debug;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_save::Save;

/// 表の区画を頼む方法の名前。
const TABLE_API: &str = "IDWriteFontFace::TryGetFontTable";

impl calls::Table for Dwrite {}

impl Colored for Dwrite {}

/// 色の字の方法に貸すオブジェクトの表と機械の書体のファイルと呼び出し元のメモリ。
pub(super) fn colors<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>) -> Colors<'a> {
    let process = ctx.process();
    let (dwrite, under, _, env) = ctx.layers();
    Colors { table: dwrite, files: &under.system, guest: Guest::new(env, process) }
}

/// 方法に貸すオブジェクトの表と機械の書体のファイルと呼び出し元のメモリ。
pub(super) fn glyphs<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>) -> Glyphs<'a> {
    let process = ctx.process();
    let (dwrite, under, _, env) = ctx.layers();
    Glyphs { table: dwrite, files: &under.system, guest: Guest::new(env, process) }
}

impl Carry<Dwrite> for Needed {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dwrite>, keep: Keep<N>) -> Result<Carried<Option<(u32, u32)>, N>, End> {
        let reply = match self {
            Self::Works(work) => {
                works(ctx, work)?;
                None
            }
            Self::Table { face, tag } => shared_table(ctx, TABLE_API, face, tag)?.map(|table| (table.base, table.size)),
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Option<(u32, u32)>, End> {
        Err(state("書体の実体の頼みは後から届かない"))
    }
}

/// ゲストの `at` から `count` 個のグリフの番号を読む。実体に無い番号は 0 にする。
///
/// # 契約
/// - 拒む: 数が大きすぎれば `End`
/// - 後: 番号の並び。`glyphs` 以上の番号は [`known_glyph`] の 0。読めなければ access violation の答え @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwoutline::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (Va, u32), u32) -> Result<Result<Vec<u16>, Reply>, End>)]
pub(super) fn read_glyphs(ctx: &mut Ctx<'_, '_, Dwrite>, (at, count): (Va, u32), glyphs: u32) -> Result<Result<Vec<u16>, Reply>, End> {
    Ok(read_items(ctx, at, (count, 2))?.map(|bytes| {
        bytes.as_chunks().0.iter().map(|pair| known_glyph(u16::from_le_bytes(*pair), glyphs)).collect()
    }))
}

/// 渡した表 `tables` の中の、名前が `tag` の表。
///
/// # 契約
/// - 拒む: まだ渡していなければ `None`
/// - 後: 名前の同じ表 @kani(dwrite_lent_tables)
pub(super) fn lent_table(tables: &[Lent], tag: u32) -> Option<Lent> {
    tables.iter().find(|known| known.tag == tag).copied()
}

/// 書体の実体 `this` の表 `tag` の、ゲストのメモリの区画。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタか、機械に無い書体のファイルか、メモリが尽きれば `End`
/// - 後: 書体に無い表なら `None`。初めて渡す表なら中身を写した新しい区画、二度目からは同じ区画 @test(sake::guests dwedge::the_default_host_matches_windows) @test(sake::guests dwface::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32, u32) -> Result<Option<Lent>, End>)]
fn shared_table(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, this: u32, tag: u32) -> Result<Option<Lent>, End> {
    let Kind::FontFace { face, tables } = kind_at(ctx, api, this)? else { return Err(unsupported(api, DwriteCase::NotObject)) };
    if let Some(known) = lent_table(tables, tag) {
        return Ok(Some(known));
    }
    let (file, index) = needs::font_file(ctx, api, face.look)?;
    let Some(bytes) = file.table(index, tag.to_le_bytes()).map(<[u8]>::to_vec) else { return Ok(None) };
    let size = measured(bytes.len())?;
    let base = ctx.surface_memory(size)?;
    if ctx.write_or_raise(base, &bytes)?.is_err() {
        return Err(state("書体の表の区画"));
    }
    let table = Lent { tag, base: base.get(), size };
    let Some(Kind::FontFace { tables, .. }) = ctx.dll_mut().objects.kind_mut(this) else { return Err(unsupported(api, DwriteCase::NotObject)) };
    tables.push(table);
    Ok(Some(table))
}
