//! GDI+ がゲストにポインタで渡す物 (行列・道・筆・線の端・ペン・領域・文字の並べ方・絵・描く先・書体の族とその集まり・フォント) の表と、その受け渡し。
//!
//! 渡した物は種類ごとの表に持ち、ポインタの番号は種類をまたいで一つの数えから作る。だから、種類の違うポインタを渡しても別の物とは
//! 取り違えず、[`GdiplusCase::UnknownObject`] で止まる。消した物の番号は二度と渡さない。

#[cfg(kani)]
mod proofs;

use std::collections::BTreeMap;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::GdiplusCase;
use crate::win::ctx::Ctx;
use crate::win::env::abi;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::brush::Brush;
use crate::win::gdiplus::cap::Cap;
use crate::win::gdiplus::font::Font;
use crate::win::gdiplus::font::family::{Collection, Family};
use crate::win::gdiplus::format::{Format, Generic};
use crate::win::gdiplus::graphics::Graphics;
use crate::win::gdiplus::image::Image;
use crate::win::gdiplus::matrix::Matrix;
use crate::win::gdiplus::path::Path;
use crate::win::gdiplus::pen::Pen;
use crate::win::real::Real;
use crate::win::gdiplus::region::Region;
use crate::win::gdiplus::status::Status;
use crate::win::geom;

/// 平面の点。
pub(super) type Point = geom::Point<Real>;

/// 最初に渡すポインタの番号 (GDI+ のポインタは 8 の倍数)。
const FIRST: u32 = 0x0200_0000;
/// 番号の間隔。
const STRIDE: u32 = 8;
/// 写しを作る関数が一度に受け取る点の数の上限 (256 MiB)。これより多い点の写しを GDI+ が確保できるかは、そのときの空きで決まる。
const MOST_POINTS: usize = 0x0200_0000;

/// ゲストの INT を最も近い REAL に直す。
///
/// # 契約
/// - 後: `value` を符号つきの整数とみなした [`Real::from_int`] の答え
///
/// 篩型で絞らない: 整数はどの値でも (変換するだけ)
#[flux_rs::spec(fn(u32) -> Real)]
pub(super) fn whole(value: u32) -> Real {
    Real::from_int(value.cast_signed())
}

/// 渡した物の表。
#[derive(Debug, Default)]
pub(super) struct Objects {
    /// 行列。
    matrices: BTreeMap<u32, Matrix>,
    /// 道。
    paths: BTreeMap<u32, Path>,
    /// 筆。
    brushes: BTreeMap<u32, Brush>,
    /// 線の端。
    caps: BTreeMap<u32, Cap>,
    /// 線を引くペン。
    pens: BTreeMap<u32, Pen>,
    /// 領域。
    regions: BTreeMap<u32, Region>,
    /// 文字の並べ方。
    formats: BTreeMap<u32, Format>,
    /// 絵。
    images: BTreeMap<u32, Image>,
    /// 描く先。
    graphics: BTreeMap<u32, Graphics>,
    /// 書体の族。
    families: BTreeMap<u32, Family>,
    /// 族の集まり。
    collections: BTreeMap<u32, Collection>,
    /// フォント。
    fonts: BTreeMap<u32, Font>,
    /// 渡した機械の族のポインタ (一覧の番号ごと)。
    pub(super) lent: BTreeMap<usize, u32>,
    /// 渡した機械の書体の集まりのポインタ。
    pub(super) installed: Option<u32>,
    /// 渡した共有の並べ方のポインタ。
    generics: BTreeMap<Generic, u32>,
    /// これまでに渡した物の数。
    made: u32,
}

impl Objects {
    /// 渡した物を全て消す (GDI+ が終わると、残ったポインタは使えない)。
    ///
    /// # 契約
    /// - 後: 表は全て空で、これまでに渡した数はそのまま
    /// - 変える: self
    pub(super) fn clear(&mut self) {
        *self = Objects { made: self.made, ..Objects::default() };
    }

    /// ポインタ `handle` の族。
    ///
    /// # 契約
    /// - 拒む: 族として渡していないか、もう消したポインタなら `None`
    /// - 後: その族
    ///
    /// 篩型で絞らない: ポインタはゲストの値でどの値でも
    #[flux_rs::spec(fn(&Self, u32) -> Option<&Family>)]
    pub(super) fn family(&self, handle: u32) -> Option<&Family> {
        self.families.get(&handle)
    }
}

/// ゲストにポインタで渡す物の種類。
pub(super) trait Object: Clone {
    /// この種類の表。
    ///
    /// # 契約
    /// - 後: この種類だけの表
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Objects) -> &BTreeMap<u32, Self>)]
    fn table(objects: &Objects) -> &BTreeMap<u32, Self>;
    /// この種類の表 (書き換える)。
    ///
    /// # 契約
    /// - 後: [`Object::table`] と同じ表
    /// - 変える: objects
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&mut Objects) -> &mut BTreeMap<u32, Self>)]
    fn table_mut(objects: &mut Objects) -> &mut BTreeMap<u32, Self>;
}

/// 種類とその表の欄。
macro_rules! objects {
    ($($kind:ty => $table:ident),+ $(,)?) => {
        $(impl Object for $kind {
            fn table(objects: &Objects) -> &BTreeMap<u32, Self> {
                &objects.$table
            }

            fn table_mut(objects: &mut Objects) -> &mut BTreeMap<u32, Self> {
                &mut objects.$table
            }
        })+
    };
}

objects! {
    Matrix => matrices,
    Path => paths,
    Brush => brushes,
    Cap => caps,
    Pen => pens,
    Region => regions,
    Format => formats,
    Image => images,
    Graphics => graphics,
    Family => families,
    Collection => collections,
    Font => fonts,
}

/// `made` 個の物を渡した後で、次に渡すポインタ。
///
/// # 契約
/// - 拒む: 番号が 32 ビットを超えれば `None`
/// - 後: 0 でない 8 の倍数で、`made` ごとに違う @kani(gdiplus_matrix_handles_differ)
///
/// 篩型で絞らない: 数はどの値でも (掛けて足すだけ)
#[flux_rs::spec(fn(u32) -> Option<u32>)]
const fn next_handle(made: u32) -> Option<u32> {
    match made.checked_mul(STRIDE) {
        Some(offset) => FIRST.checked_add(offset),
        None => None,
    }
}

/// GDI+ が起きていなければ、その状態。
///
/// # 契約
/// - 拒む: なし
/// - 後: 起動の数が 0 なら GdiplusNotInitialized、他は `None` @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: なし
pub(super) fn stopped(ctx: &Ctx<'_, '_, Gdiplus>) -> Option<Status> {
    if ctx.dll().running == 0 { Some(Status::NotInitialized) } else { None }
}

/// 新しい物を `out` へ渡す関数の始めの確かめ。
///
/// # 契約
/// - 拒む: なし
/// - 後: 起きていなければ GdiplusNotInitialized、起きていて `out` が NULL なら InvalidParameter、他は `None` @test(sake::guests gdipbrush::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&Ctx<Gdiplus>, Va) -> Option<Status>)]
pub(super) fn refused_output(ctx: &Ctx<'_, '_, Gdiplus>, out: Va) -> Option<Status> {
    refused_pointers(ctx, &[out])
}

/// NULL を受け取らないポインタ `pointers` の確かめ。
///
/// # 契約
/// - 拒む: なし
/// - 後: 起きていなければ GdiplusNotInitialized、起きていてどれかが NULL なら InvalidParameter、他は `None` @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&Ctx<Gdiplus>, &[Va]) -> Option<Status>)]
pub(super) fn refused_pointers(ctx: &Ctx<'_, '_, Gdiplus>, pointers: &[Va]) -> Option<Status> {
    stopped(ctx).or(if pointers.iter().any(|pointer| pointer.get() == 0) { Some(Status::InvalidParameter) } else { None })
}

/// ポインタ `handle` の物。
///
/// # 契約
/// - 拒む: この種類として渡していないか、もう消したポインタなら `UnknownObject` の `End`
/// - 後: NULL なら InvalidParameter、他はその物の写し @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn<T>(&Ctx<Gdiplus>, &str, u32) -> Result<Result<T, Status>, End>)]
pub(super) fn held_object<T: Object>(ctx: &Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Result<T, Status>, End> {
    if handle == 0 {
        return Ok(Err(Status::InvalidParameter));
    }
    match T::table(&ctx.dll().objects).get(&handle) {
        Some(object) => Ok(Ok(object.clone())),
        None => Err(unsupported(api, GdiplusCase::UnknownObject)),
    }
}

/// 出力先 `out` へ書く関数の、ポインタ `handle` の物。
///
/// # 契約
/// - 拒む: [`held_object`] の拒むもの
/// - 後: 出力先が NULL なら InvalidParameter、他は [`held_object`] の答え @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn<T>(&Ctx<Gdiplus>, &str, u32, Va) -> Result<Result<T, Status>, End>)]
pub(super) fn held_for_output<T: Object>(ctx: &Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32, out: Va) -> Result<Result<T, Status>, End> {
    if out.get() == 0 { Ok(Err(Status::InvalidParameter)) } else { held_object(ctx, api, handle) }
}

/// 次に渡すポインタと、それを渡した後の数。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut` の `End`
/// - 後: まだ渡していないポインタ @kani(gdiplus_matrix_handles_differ)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号の作り方は [`next_handle`] が決める
#[flux_rs::spec(fn(&Ctx<Gdiplus>, &str) -> Result<(u32, u32), End>)]
fn upcoming(ctx: &Ctx<'_, '_, Gdiplus>, api: &'static str) -> Result<(u32, u32), End> {
    let made = ctx.dll().objects.made;
    match (next_handle(made), made.checked_add(1)) {
        (Some(handle), Some(next)) => Ok((handle, next)),
        (None, _) | (_, None) => Err(unsupported(api, GdiplusCase::ObjectsRunOut)),
    }
}

/// 新しい物 `object` を表に加える。
///
/// # 契約
/// - 拒む: [`upcoming`] の拒むもの
/// - 後: 新しい物のポインタ @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号の作り方は [`next_handle`] が決める
#[flux_rs::spec(fn<T>(&mut Ctx<Gdiplus>, &str, T) -> Result<u32, End>)]
pub(super) fn adopt<T: Object>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, object: T) -> Result<u32, End> {
    let (handle, next) = upcoming(ctx, api)?;
    let objects = &mut ctx.dll_mut().objects;
    objects.made = next;
    T::table_mut(objects).insert(handle, object);
    Ok(handle)
}

/// 新しい物 `object` を表に加え、ポインタを `out` へ書く。
///
/// # 契約
/// - 拒む: [`upcoming`] の拒むもの
/// - 後: ポインタを書いて Ok。書けなければ access violation で、物は作らない @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ポインタを書く途中で止まる
pub(super) fn give_object<T: Object>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, object: T, out: Va) -> Result<Reply, End> {
    let (handle, next) = upcoming(ctx, api)?;
    if let Err(reply) = ctx.write_or_raise(out, &handle.to_le_bytes())? {
        return Ok(reply);
    }
    let objects = &mut ctx.dll_mut().objects;
    objects.made = next;
    T::table_mut(objects).insert(handle, object);
    Ok(Status::Ok.reply())
}

/// 渡した共有の並べ方のポインタ。
///
/// # 契約
/// - 拒む: まだ渡していなければ `None`
/// - 後: 前に渡したポインタ @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 番号の作り方は [`next_handle`] が決める
#[flux_rs::spec(fn(&Ctx<Gdiplus>, Generic) -> Option<u32>)]
pub(super) fn held_generic(ctx: &Ctx<'_, '_, Gdiplus>, which: Generic) -> Option<u32> {
    ctx.dll().objects.generics.get(&which).copied()
}

/// ポインタ `handle` は共有の並べ方か。
///
/// # 契約
/// - 後: 渡した共有の並べ方のポインタなら真 @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&Ctx<Gdiplus>, u32) -> bool)]
pub(super) fn is_generic(ctx: &Ctx<'_, '_, Gdiplus>, handle: u32) -> bool {
    ctx.dll().objects.generics.values().any(|generic| *generic == handle)
}

/// 共有の並べ方を表に加える。
///
/// # 契約
/// - 拒む: [`adopt`] の拒むもの
/// - 後: 作ったときの値の共有の並べ方のポインタ @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号の作り方は [`next_handle`] が決める
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, Generic) -> Result<u32, End>)]
pub(super) fn adopt_generic(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, which: Generic) -> Result<u32, End> {
    let handle = adopt(ctx, api, Format::shared(which))?;
    ctx.dll_mut().objects.generics.insert(which, handle);
    Ok(handle)
}

/// 物を作れなかった関数の答え: NULL を `out` へ書いて `status`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: NULL を書いて `status`。書けなければ access violation @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — NULL を書く途中で止まる
pub(super) fn give_nothing(ctx: &mut Ctx<'_, '_, Gdiplus>, status: Status, out: Va) -> Result<Reply, End> {
    Ok(ctx.write_or_raise(out, &[0; 4])?.err().unwrap_or(status.reply()))
}

/// ポインタ `handle` の物を書き換えるために借りる。
///
/// # 契約
/// - 拒む: [`held_object`] の拒むもの
/// - 後: NULL なら InvalidParameter、他はその物 @test(sake::guests gdipcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn<T>(&mut Ctx<Gdiplus>, &str, u32) -> Result<Result<&mut T, Status>, End>)]
pub(super) fn held_mut<'ctx, T: Object>(ctx: &'ctx mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Result<&'ctx mut T, Status>, End> {
    if handle == 0 {
        return Ok(Err(Status::InvalidParameter));
    }
    match T::table_mut(&mut ctx.dll_mut().objects).get_mut(&handle) {
        Some(object) => Ok(Ok(object)),
        None => Err(unsupported(api, GdiplusCase::UnknownObject)),
    }
}

/// ポインタ `handle` の物についての 32 ビットの答え `ask` を `out` へ書く。
///
/// # 契約
/// - 拒む: [`held_object`] の拒むもの、`ask` の `End`
/// - 後: 物か `out` が NULL なら InvalidParameter、他は答えを書いて Ok。書けなければ access violation @test(sake::guests gdipcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn<T, F>(&mut Ctx<Gdiplus>, &str, u32, Va, F) -> Result<Reply, End>)]
pub(super) fn tell<T: Object, F: FnOnce(&T) -> Result<u32, End>>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32, out: Va, ask: F) -> Result<Reply, End> {
    if handle == 0 || out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let Some(object) = T::table(&ctx.dll().objects).get(&handle) else { return Err(unsupported(api, GdiplusCase::UnknownObject)) };
    let word = ask(object)?;
    Ok(ctx.write_or_raise(out, &word.to_le_bytes())?.err().unwrap_or(Status::Ok.reply()))
}

/// ポインタ `handle` の物を消す。
///
/// # 契約
/// - 拒む: [`held_object`] の拒むもの
/// - 後: NULL なら InvalidParameter、他は消して Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn<T>(&mut Ctx<Gdiplus>, &str, u32) -> Result<Reply, End>)]
pub(super) fn discard_object<T: Object>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Reply, End> {
    if let Err(status) = held_mut::<T>(ctx, api, handle)? {
        return Ok(status.reply());
    }
    T::table_mut(&mut ctx.dll_mut().objects).remove(&handle);
    Ok(Status::Ok.reply())
}

/// ゲストの `rows` から `count` 個の、32 ビットの値 `N` 個の組を読む。
///
/// # 契約
/// - 拒む: 組が [`MOST_POINTS`] より多ければ `ManyPoints`、kome の失敗なら `End`
/// - 後: 触れられない値があれば access violation の答え、他は組の並び @test(sake::guests gdippath::the_default_host_matches_windows) @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地と数はゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (Va, usize)) -> Result<Result<Vec<[u32; _]>, Reply>, End>)]
pub(super) fn read_rows<const N: usize>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (rows, count): (Va, usize)) -> Result<Result<Vec<[u32; N]>, Reply>, End> {
    if count > MOST_POINTS {
        return Err(unsupported(api, GdiplusCase::ManyPoints));
    }
    let read = abi::batch(ctx.process(), ctx.env(), |memory| {
        let mut copy = Vec::new();
        let mut at = rows;
        for _ in 0..count {
            let mut row = [0; N];
            for word in &mut row {
                *word = memory.read_u32(at)?;
                at = at.wrapping_add(4);
            }
            copy.push(row);
        }
        Ok(copy)
    })?;
    Ok(ctx.or_raise(read))
}

/// ゲストの `points` から `count` 個の点を読む。数は `real` で REAL に直す。
///
/// # 契約
/// - 拒む: [`read_rows`] の拒むもの
/// - 後: 触れられない点があれば access violation の答え、他は点の並び @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地と数はゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (Va, usize), fn(u32) -> Real) -> Result<Result<Vec<Point>, Reply>, End>)]
pub(super) fn read_points(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, points: (Va, usize), real: fn(u32) -> Real) -> Result<Result<Vec<Point>, Reply>, End> {
    let rows = read_rows(ctx, api, points)?;
    Ok(rows.map(|rows| rows.into_iter().map(|[x, y]| Point { x: real(x), y: real(y) }).collect()))
}
