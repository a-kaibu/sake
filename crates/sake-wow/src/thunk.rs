//! 引数の幅を変えるだけで 32 ビットの関数に渡せる API。

use sake::end::End;
use sake::guest::Va;
use sake::win::api::Dll::User32;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::win16::Win16;
use sake_win16::layout::{self, Field};
use sake_win16_core::records::{int, point};
use sake_win16_core::stack::Arg;
use sake_win16_core::system::AfterFlat;

use crate::gate::{Flat, Returned, Thunked};
use crate::guest;

/// 引数の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Param {
    /// 下位 8 ビット (上位は積んだプログラムの残り)。
    Byte,
    /// 符号の無い 16 ビット。
    Word,
    /// 符号のある 16 ビット。
    Int,
    /// 32 ビット。
    Long,
    /// 中身が 32 ビットと同じ所を指す far ポインター。
    Far,
    /// ハンドル。
    Handle,
    /// モジュールの実体。
    Instance,
    /// 資源の名前の far ポインターか、番号。
    Resource,
    /// 読むだけの構造体。
    In(&'static [Field]),
    /// 書くだけの構造体。
    Out(&'static [Field]),
    /// 読んで書き戻す構造体。
    InOut(&'static [Field]),
    /// 値で積む POINT (下位が横、上位が縦)。32 ビットでは二つの引数。
    Point,
}

impl Param {
    /// 16 ビットのスタックでのバイト数。
    ///
    /// # 契約
    /// - 後: 積まれるバイト数 @test(sake::win16gui a_window_procedure_sees_narrow_messages)
    pub(crate) const fn len(self) -> usize {
        match self {
            Param::Byte | Param::Word | Param::Int | Param::Handle | Param::Instance => 2,
            Param::Long | Param::Far | Param::Resource | Param::In(_) | Param::Out(_) | Param::InOut(_) | Param::Point => 4,
        }
    }
}

/// 答えの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// 値のまま。
    Plain,
    /// ハンドル。
    Handle,
    /// 成り立てば、この位置の引数のハンドルは無くなる。
    Frees(usize),
    /// 最初の引数のウィンドウの DC を返す。DC を持ち続けるクラス ([`KEPT_DC`]) でなければ、成り立てば DC は無くなる。
    Releases(Dc),
}

/// 返す DC のある所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dc {
    /// この位置の引数。
    Argument(usize),
    /// この位置の引数の指す PAINTSTRUCT の最初の語。
    Painted(usize),
}

/// ウィンドウのクラスに DC を持たせる形 (CS_OWNDC と CS_CLASSDC)。ReleaseDC と EndPaint の後も DC は残る。
const KEPT_DC: u32 = 0x0060;
/// クラスの形を尋ねる番号 (GCL_STYLE)。
const CLASS_STYLE: u32 = (-26_i32).cast_unsigned();

/// 表の関数 `api` を引数 `args` で呼び始める。DC を返す関数は、先に DC のウィンドウのクラスの形を尋ねる。画面の DC (ウィンドウが
/// NULL) は尋ねない。
///
/// # 契約
/// - 拒む: [`call`] の拒むもの
/// - 後: 尋ねる GetClassLongA か、表の関数の呼び出し @test(sake::win16gui released_dc_numbers_are_reused)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Thunked, &[u32]) -> Result<Flat, End>)]
pub(crate) fn begin(ctx: &mut Ctx<'_, '_, Win16>, api: &Thunked, args: &[u32]) -> Result<Flat, End> {
    if let (Outcome::Releases(_), Some(&window)) = (api.answer, args.first())
        && window != 0
    {
        let asked = vec![Arg::Value(guest::wide(ctx, window)?), Arg::Value(CLASS_STYLE)];
        return Ok(Flat { dll: User32, name: "GetClassLongA", args: asked, back: AfterFlat::ClassStyle(api.row), keep: args.to_vec() });
    }
    call(ctx, api, args)
}

/// クラスの形が `style` と分かった後の、表の関数 `api` の呼び出し。
///
/// # 契約
/// - 拒む: [`call`] の拒むもの
/// - 後: [`call`] の呼び出し。DC の残るクラスなら、戻った値をそのまま返す @test(sake::win16gui released_dc_numbers_are_reused)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Thunked, u32, &[u32]) -> Result<Flat, End>)]
pub(crate) fn release(ctx: &mut Ctx<'_, '_, Win16>, api: &Thunked, style: u32, args: &[u32]) -> Result<Flat, End> {
    let mut flat = call(ctx, api, args)?;
    if style & KEPT_DC != 0 {
        flat.back = AfterFlat::Plain;
    }
    Ok(flat)
}

/// 表の関数 `api` の、32 ビットの関数の呼び出し。
///
/// # 契約
/// - 拒む: 指す所の無い far ポインター、読めない構造体なら `End`
/// - 後: 引数の種類の通りに広げた、32 ビットの関数の呼び出し @test(sake::win16gui a_window_procedure_sees_narrow_messages)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Thunked, &[u32]) -> Result<Flat, End>)]
fn call(ctx: &mut Ctx<'_, '_, Win16>, api: &Thunked, pushed: &[u32]) -> Result<Flat, End> {
    let mut args = Vec::new();
    for (param, &value) in api.params.iter().zip(pushed) {
        let arg = match param {
            Param::Point => {
                args.extend(point(value).map(Arg::Value));
                continue;
            }
            Param::Word | Param::Long => Arg::Value(value),
            Param::Byte => Arg::Value(u32::from(value.to_le_bytes()[0])),
            Param::Int => Arg::Value(int(value)),
            Param::Far => Arg::Value(guest::far(ctx, value)?),
            Param::Handle => Arg::Value(guest::wide(ctx, value)?),
            Param::Instance => Arg::Value(guest::instance_of(ctx, value)),
            Param::Resource => Arg::Value(guest::resource_name(ctx, value)?),
            Param::In(_) | Param::InOut(_) if value == 0 => Arg::Value(0),
            Param::In(fields) | Param::InOut(fields) => Arg::Bytes(guest::widened_at(ctx, value, fields)?),
            Param::Out(fields) => Arg::Bytes(vec![0; layout::wide_len(fields)]),
        };
        args.push(arg);
    }
    Ok(Flat { dll: api.dll, name: api.name, args, back: AfterFlat::Thunk(api.row), keep: pushed.to_vec() })
}

/// 引数 `at` の、取っておいた値。
fn kept(returned: &Returned, at: usize) -> Result<u32, End> {
    returned.keep.get(at).copied().ok_or(state("取っておいた引数"))
}

/// 戻った後の、構造体の書き戻しと答えの変換。
///
/// # 契約
/// - 拒む: 写しを読めないか、書き戻せなければ `End`
/// - 後: 書くだけの構造体を写し、答えの種類の通りに変えた値 @test(sake::win16gui a_window_procedure_sees_narrow_messages)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Thunked, &Returned) -> Result<u32, End>)]
pub(crate) fn back(ctx: &mut Ctx<'_, '_, Win16>, api: &Thunked, returned: &Returned) -> Result<u32, End> {
    let mut scratch = returned.scratch.iter();
    for (param, &to) in api.params.iter().zip(&returned.keep) {
        match param {
            Param::In(_) | Param::InOut(_) if to == 0 => {}
            Param::In(_) => {
                scratch.next();
            }
            Param::Out(fields) | Param::InOut(fields) => {
                let at: Va = *scratch.next().ok_or(state("写しの番地"))?;
                let wide = guest::bytes(ctx, at, layout::wide_len(fields))?;
                guest::narrowed_to(ctx, to, fields, &wide)?;
            }
            Param::Byte | Param::Word | Param::Int | Param::Long | Param::Far | Param::Handle | Param::Instance | Param::Resource | Param::Point => {}
        }
    }
    match api.answer {
        Outcome::Handle => return guest::narrow(ctx, returned.value).map(u32::from),
        Outcome::Frees(at) if returned.value != 0 => {
            let number = handle(kept(returned, at)?)?;
            ctx.dll_mut().running()?.handles.forget(number);
        }
        Outcome::Releases(dc) if returned.value != 0 => {
            let number = match dc {
                Dc::Argument(at) => handle(kept(returned, at)?)?,
                Dc::Painted(at) => {
                    let at = guest::linear(ctx, kept(returned, at)?)?;
                    u16::from_le_bytes(guest::array(ctx, at)?)
                }
            };
            ctx.dll_mut().running()?.handles.retire(number);
        }
        Outcome::Plain | Outcome::Frees(_) | Outcome::Releases(_) => {}
    }
    Ok(returned.value)
}

/// 語で積んだ 16 ビットのハンドル。
fn handle(value: u32) -> Result<u16, End> {
    u16::try_from(value).map_err(|_| state("16 ビットのハンドル"))
}
