//! DXGI の面から作るビットマップ (ID2D1DeviceContext::CreateBitmapFromDxgiSurface) と、その GetOptions・GetSurface。
//!
//! このビットマップは画素を持たず、面の資源を指す。面の参照を二つ持ち、消えるときに返す (guest/d2dsurface.golden の
//! surface.refs と surface.left)。大きさ・形式・点の数の答えは、他のビットマップと同じ方法 ([`super::bitmap`]) が返す。

use sake_save::Save;
use super::D2d1;
use super::cases::D2d1Case;
use super::device::device;
use super::factory::{DPI, E_INVALIDARG, reals, refuse};
use super::form::Format;
use super::needs;
use super::object::{Object, Thing, given, stranger, thing};
use super::target::{keep, target};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use crate::d3d11::resource::{BIND_SHADER, BIND_TARGET};
use crate::dxgi::object::Id;
use sake::win::ole32::com::S_OK;
use sake_vector::real::Real;

/// WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT。
const UNSUPPORTED_FORMAT: u32 = 0x8898_2F80;
/// D2D1_BITMAP_OPTIONS_TARGET。
const TARGET: u32 = 1;
/// D2D1_BITMAP_OPTIONS_CANNOT_DRAW。
const CANNOT_DRAW: u32 = 2;
/// D2D1_BITMAP_OPTIONS_CPU_READ。
const CPU_READ: u32 = 4;
/// D2D1_ALPHA_MODE_PREMULTIPLIED。
const PREMULTIPLIED: u32 = 1;
/// D2D1_ALPHA_MODE_IGNORE。
const IGNORE: u32 = 3;
/// DXGI_FORMAT_R32G32B32A32_FLOAT・R10G10B10A2_UNORM・R8G8B8A8_UNORM・B8G8R8A8_UNORM・B8G8R8A8_UNORM_SRGB: 透けを持っても
/// 無いことにしてもよい形式。
const EITHER: [u32; 5] = [2, 10, 28, 87, 91];
/// DXGI_FORMAT_R8_UNORM と B8G8R8X8_UNORM: 透けを無いことにして、描く先にしないときだけ作れる形式。
const OPAQUE: [u32; 2] = [61, 88];
/// DXGI_FORMAT_A8_UNORM: 透けを掛けた値としてだけ作れる形式。
const COVERAGE: u32 = 65;

/// 面のビットマップ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Shared {
    /// 面の資源 (dxgi のオブジェクトの表の番号)。
    #[save(1)]
    pub(super) surface: Id,
    /// 画素の幅と高さ。
    #[save(2)]
    pub(super) pixels: [u32; 2],
    /// 形式と透けの扱い。
    #[save(3)]
    pub(super) format: Format,
    /// 横と縦の一インチの点の数 (渡された値のまま)。
    #[save(4)]
    pub(super) dots: [Real; 2],
    /// D2D1_BITMAP_OPTIONS。
    #[save(5)]
    pub(super) options: u32,
}

/// 面のビットマップが持つ、面の参照の数。
pub(super) const SURFACE_REFS: u32 = 2;

/// 記述 (D2D1_BITMAP_PROPERTIES1) の、形式と透けの扱いと選択肢。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) struct Asked {
    /// DXGI_FORMAT (0 は面の形式)。
    pub(super) format: u32,
    /// D2D1_ALPHA_MODE。
    pub(super) alpha: u32,
    /// D2D1_BITMAP_OPTIONS。
    pub(super) options: u32,
}

/// 形式 `format`・結び付け `bind` の面から、記述 `asked` (NULL なら `None`) のビットマップを作る答え。
///
/// # 契約
/// - 拒む: 測っていない結び付け・形式・透けの扱い・選択肢は `Err`
/// - 後: 記述が無ければ、透けを掛けた値で、選択肢は面の結び付けで決まる。CPU で読む選択肢と、面の結び付けに合わない選択肢は E_INVALIDARG、その後で調べる形式に合わない透けの扱いは WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT。作れれば面の形式と透けの扱いと選択肢 @kani(d2d_surface_bitmaps) @test(sake::guests d2dsurface::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
pub(super) fn judge(format: u32, bind: u32, asked: Option<Asked>) -> Result<Result<(Format, u32), u32>, D2d1Case> {
    if !matches!(bind, BIND_SHADER | BIND_TARGET) && bind != BIND_SHADER | BIND_TARGET {
        return Err(D2d1Case::UnmeasuredSurface);
    }
    let (opaque, coverage) = (OPAQUE.contains(&format), format == COVERAGE);
    if !(opaque || coverage || EITHER.contains(&format)) {
        return Err(D2d1Case::UnmeasuredFormat);
    }
    let (draws, targets) = (bind & BIND_SHADER != 0, bind & BIND_TARGET != 0);
    let (alpha, options) = match asked {
        None => (PREMULTIPLIED, match (targets, draws) {
            (false, _) => 0,
            (true, true) => TARGET,
            (true, false) => TARGET | CANNOT_DRAW,
        }),
        Some(Asked { format: named, alpha, options }) => {
            if (named != 0 && named != format) || !matches!(alpha, PREMULTIPLIED | IGNORE) {
                return Err(D2d1Case::UnmeasuredFormat);
            }
            if options > CPU_READ {
                return Err(D2d1Case::UnmeasuredOptions);
            }
            (alpha, options)
        }
    };
    if options == CPU_READ || (options & TARGET != 0 && !targets) || (options & CANNOT_DRAW == 0 && !draws) {
        return Ok(Err(E_INVALIDARG));
    }
    let fits = if opaque {
        alpha == IGNORE && options & TARGET == 0
    } else {
        !coverage || alpha == PREMULTIPLIED
    };
    Ok(if fits { Ok((Format { code: format, alpha }, options)) } else { Err(UNSUPPORTED_FORMAT) })
}

/// ID2D1DeviceContext::CreateBitmapFromDxgiSurface。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の面か出力先か、装置の元の Direct3D 11 の装置の面でないか、測っていない面か記述なら `End`
/// - 後: 面を指すビットマップを作り、面の参照を二つ持って S_OK。点の数は記述のまま、記述が無ければ 96。作れない組は [`judge`] の答えで NULL を書く @test(sake::guests d2dsurface::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_from_surface(ctx: &mut Ctx<'_, '_, D2d1>, (this, surface, properties, out): (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1DeviceContext::CreateBitmapFromDxgiSurface";
    target(ctx.dll(), API, this.0)?;
    given(API, &[Va::new(surface.0), out])?;
    let owner = thing(ctx.dll(), API, this.0)?.0;
    let source = device(ctx.dll_mut(), API, owner)?.source;
    let found = needs::surface(ctx, API, surface, source)?;
    let (asked, dots) = if properties.get() == 0 {
        (None, [DPI; 2])
    } else {
        let [format, alpha, across, down, options, colors] = match ctx.read_or_raise::<[u32; 6]>(properties)? {
            Ok(words) => words,
            Err(raised) => return Ok(raised),
        };
        if colors != 0 {
            return Err(unsupported(API, D2d1Case::ColorContext));
        }
        (Some(Asked { format, alpha, options }), reals([across, down]))
    };
    let (format, options) = match judge(found.format, found.bind, asked).map_err(|case| unsupported(API, case))? {
        Ok(made) => made,
        Err(failure) => return refuse(ctx, API, out, failure),
    };
    for _ in 0..SURFACE_REFS {
        needs::keep_reference(ctx, found.id)?;
    }
    let made = Shared { surface: found.id, pixels: found.pixels, format, dots, options };
    keep(ctx, API, this.0, Thing::Shared(made), out)
}

/// 方法 `api` を呼んだ面のビットマップ `this`。
fn shared(dll: &D2d1, api: &'static str, this: u32) -> Result<Shared, End> {
    match dll.objects.kind_ref(this) {
        Some(Object::Owned(_, Thing::Shared(held))) => Ok(*held),
        Some(Object::Owned(_, Thing::Bitmap(_))) => Err(unsupported(api, D2d1Case::PlainBitmapSurface)),
        _ => Err(stranger(api)),
    }
}

/// ID2D1Bitmap1::GetOptions。
///
/// # 契約
/// - 拒む: 面から作ったビットマップのポインタでなければ `End`
/// - 後: D2D1_BITMAP_OPTIONS @test(sake::guests d2dsurface::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_options(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(shared(ctx.dll(), "ID2D1Bitmap::GetOptions", this.0)?.options))
}

/// ID2D1Bitmap1::GetSurface。
///
/// # 契約
/// - 拒む: 面から作ったビットマップのポインタでないか、NULL の出力先なら `End`
/// - 後: 面の参照を一つ増やして、面のポインタを書いて S_OK @test(sake::guests d2dsurface::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_surface(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Bitmap::GetSurface";
    given(API, &[out])?;
    let surface = shared(ctx.dll(), API, this.0)?.surface;
    let pointer = needs::hand_surface(ctx, surface)?;
    Ok(ctx.write_or_raise(out, &pointer.to_le_bytes())?.err().unwrap_or(Reply::Return(S_OK)))
}
