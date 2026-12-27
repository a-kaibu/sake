//! GDI+ がゲストにポインタで渡す物 (行列・道・筆・線の端・ペン・領域・文字の並べ方・絵・描く先・書体の族とその集まり・フォント・`ImageAttributes`) の表と、その受け渡し。
//!
//! 渡した物は種類ごとの表に持ち、ポインタの番号は種類をまたいで一つの数えから作る。だから、種類の違うポインタを渡しても別の物とは
//! 取り違えず、[`GdiplusCase::UnknownObject`] で止まる。消した物の番号は二度と渡さない。

use sake_save::Save;
use sake_ordered::BTreeMap;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::cases::GdiplusCase;
use sake::win::ctx::Ctx;
use sake::win::env::abi;
use crate::Gdiplus;
use crate::attributes::Attributes;
use crate::brush::Brush;
use crate::cap::Cap;
use crate::font::Font;
use crate::font::family::{Collection, Family};
use crate::format::{Format, Generic};
use crate::graphics::Graphics;
use crate::image::Image;
use crate::matrix::Matrix;
use crate::path::Path;
use crate::pen::Pen;
use sake_vector::real::Real;
use crate::region::Region;
use crate::status::{Answer, Status};

/// 平面の点。
pub(super) use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::numbering::next_handle;

mod loans;

pub(super) use loans::{adopt, give_object, held_generic, is_generic, adopt_generic, give_nothing, held_mut, tell_pair, tell, discard_object, read_rows, read_points};

/// 写しを作る関数が一度に受け取る点の数の上限 (256 MiB)。これより多い点の写しを GDI+ が確保できるかは、そのときの空きで決まる。
const MOST_POINTS: usize = 0x0200_0000;

/// ゲストの INT を最も近い REAL に直す。
pub(super) fn whole(value: u32) -> Real {
    Real::from_int(value.cast_signed())
}

/// 渡した物の表。
#[derive(Debug, Default, Save)]
pub(super) struct Objects {
    /// 行列。
    #[save(1)]
    matrices: BTreeMap<u32, Matrix>,
    /// 道。
    #[save(2)]
    paths: BTreeMap<u32, Path>,
    /// 筆。
    #[save(3)]
    brushes: BTreeMap<u32, Brush>,
    /// 線の端。
    #[save(4)]
    caps: BTreeMap<u32, Cap>,
    /// 線を引くペン。
    #[save(5)]
    pens: BTreeMap<u32, Pen>,
    /// 領域。
    #[save(6)]
    regions: BTreeMap<u32, Region>,
    /// 文字の並べ方。
    #[save(7)]
    formats: BTreeMap<u32, Format>,
    /// 絵。
    #[save(8)]
    images: BTreeMap<u32, Image>,
    /// 描く先。
    #[save(9)]
    graphics: BTreeMap<u32, Graphics>,
    /// 書体の族。
    #[save(10)]
    families: BTreeMap<u32, Family>,
    /// 族の集まり。
    #[save(11)]
    collections: BTreeMap<u32, Collection>,
    /// フォント。
    #[save(12)]
    fonts: BTreeMap<u32, Font>,
    /// 渡した機械の族のポインタ (一覧の番号ごと)。
    #[save(13)]
    pub(super) lent: BTreeMap<usize, u32>,
    /// 渡した機械の書体の集まりのポインタ。
    #[save(14)]
    pub(super) installed: Option<u32>,
    /// 渡した共有の並べ方のポインタ。
    #[save(15)]
    generics: BTreeMap<Generic, u32>,
    /// これまでに渡した物の数。
    #[save(16)]
    made: u32,
    /// これまでに配った、保存と入れ物の番号の数。
    #[save(17, absent = 0)]
    states: u32,
    /// `ImageAttributes`。
    #[save(18, absent = BTreeMap::new())]
    attributes: BTreeMap<u32, Attributes>,
}

impl Objects {
    /// 次の保存か入れ物の番号。2^32 回で一回りする。
    pub(super) const fn state_id(&mut self) -> u32 {
        self.states = self.states.wrapping_add(1);
        self.states
    }

    /// 渡した物を全て消す (GDI+ が終わると、残ったポインタは使えない)。
    pub(super) fn clear(&mut self) {
        *self = Objects { made: self.made, states: self.states, ..Objects::default() };
    }

    /// ポインタ `handle` の族。
    pub(super) fn family(&self, handle: u32) -> Option<&Family> {
        self.families.get(&handle)
    }
}

/// ゲストにポインタで渡す物の種類。
pub(super) trait Object: Clone {
    /// この種類の表。
    fn table(objects: &Objects) -> &BTreeMap<u32, Self>;
    /// この種類の表 (書き換える)。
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
    Attributes => attributes,
}

/// GDI+ が起きていなければ、その状態。
///
/// # 契約
/// - 後: 起動の数が 0 なら GdiplusNotInitialized、他は `None` @test(sake::guests gdipmat::the_default_host_matches_windows)
pub(super) fn stopped(ctx: &Ctx<'_, '_, Gdiplus>) -> Option<Status> {
    if ctx.dll().running == 0 { Some(Status::NotInitialized) } else { None }
}

/// 新しい物を `out` へ渡す関数の始めの確かめ。
///
/// # 契約
/// - 後: 起きていなければ GdiplusNotInitialized、起きていて `out` が NULL なら InvalidParameter、他は `None` @test(sake::guests gdipbrush::the_default_host_matches_windows)
pub(super) fn refused_output(ctx: &Ctx<'_, '_, Gdiplus>, out: Va) -> Option<Status> {
    refused_pointers(ctx, &[out])
}

/// NULL を受け取らないポインタ `pointers` の確かめ。
///
/// # 契約
/// - 後: 起きていなければ GdiplusNotInitialized、起きていてどれかが NULL なら InvalidParameter、他は `None` @test(sake::guests gdipmat::the_default_host_matches_windows)
pub(super) fn refused_pointers(ctx: &Ctx<'_, '_, Gdiplus>, pointers: &[Va]) -> Option<Status> {
    stopped(ctx).or(if pointers.iter().any(|pointer| pointer.get() == 0) { Some(Status::InvalidParameter) } else { None })
}

/// ポインタ `handle` の物。
///
/// # 契約
/// - 拒む: この種類として渡していないか、もう消したポインタなら `UnknownObject` の `End`
/// - 後: NULL なら InvalidParameter、他はその物の写し @test(sake::guests gdipmat::the_default_host_matches_windows)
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
pub(super) fn held_for_output<T: Object>(ctx: &Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32, out: Va) -> Result<Result<T, Status>, End> {
    if out.get() == 0 { Ok(Err(Status::InvalidParameter)) } else { held_object(ctx, api, handle) }
}

/// 次に渡すポインタと、それを渡した後の数。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut` の `End`
/// - 後: まだ渡していないポインタ @kani(gdiplus_matrix_handles_differ)
fn upcoming(ctx: &Ctx<'_, '_, Gdiplus>, api: &'static str) -> Result<(u32, u32), End> {
    let made = ctx.dll().objects.made;
    match (next_handle(made), made.checked_add(1)) {
        (Some(handle), Some(next)) => Ok((handle, next)),
        (None, _) | (_, None) => Err(unsupported(api, GdiplusCase::ObjectsRunOut)),
    }
}

