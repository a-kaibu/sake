//! 引数の幅を変えるだけで 32 ビットの関数に渡せる API。

use super::gate::{Api16, Arg, AfterFlat, Call, Flat, Returned};
use sake_win16::layout::{self, Field};

use super::layout::{bytes16, widened_at, narrowed_to};
use crate::end::End;
use crate::win::{Env, Windows, state};

/// 引数の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Param {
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
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    pub(super) const fn len(self) -> usize {
        match self {
            Param::Byte | Param::Word | Param::Int | Param::Handle | Param::Instance => 2,
            Param::Long | Param::Far | Param::Resource | Param::In(_) | Param::Out(_) | Param::InOut(_) | Param::Point => 4,
        }
    }
}

/// 答えの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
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
pub(super) enum Dc {
    /// この位置の引数。
    Argument(usize),
    /// この位置の引数の指す PAINTSTRUCT の最初の語。
    Painted(usize),
}

/// ウィンドウのクラスに DC を持たせる形 (CS_OWNDC と CS_CLASSDC)。ReleaseDC と EndPaint の後も DC は残る。
const KEPT_DC: u32 = 0x0060;
/// クラスの形を尋ねる番号 (GCL_STYLE)。
const CLASS_STYLE: u32 = (-26_i32).cast_unsigned();

/// 表の関数 `api` を引数 `args` で呼ぶ前に尋ねる、返す DC のウィンドウのクラスの形。画面の DC (ウィンドウが NULL) と DC を返さない
/// 関数なら `None`。
///
/// # 契約
/// - 後: 尋ねる GetClassLongA の呼び出し @test(sake::win16gui released_dc_numbers_are_reused)
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
pub(super) fn styled(win: &Windows, api: &'static Api16, args: &[u32]) -> Option<Flat> {
    let Call::Thunk { answer: Outcome::Releases(_), .. } = api.call else { return None };
    let window = *args.first()?;
    if window == 0 { return None }
    let asked = vec![Arg::Value(win.wide_handle(window)), Arg::Value(CLASS_STYLE)];
    Some(Flat { dll: crate::win::api::Dll::User32, name: "GetClassLongA", args: asked, back: AfterFlat::ClassStyle(api), keep: args.to_vec() })
}

/// クラスの形が `style` と分かった後の、表の関数 `api` の呼び出し。
///
/// # 契約
/// - 拒む: 表の関数でないか、[`call`] の拒むものなら `End`
/// - 後: [`call`] の呼び出し。DC の残るクラスなら、戻った値をそのまま返す @test(sake::win16gui released_dc_numbers_are_reused)
/// - 変える: env
/// - 失敗: 変えうる env — 読む途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
pub(super) fn release(win: &Windows, env: &mut Env<'_>, api: &'static Api16, style: u32, args: &[u32]) -> Result<Flat, End> {
    let Call::Thunk { dll, name, .. } = api.call else { return Err(state("表に無い呼び方")) };
    let mut flat = call(win, env, api, dll, name, args)?;
    if style & KEPT_DC != 0 { flat.back = AfterFlat::Plain; }
    Ok(flat)
}

/// 広げて積まれた引数の下位 16 ビットの、符号つきの値。
///
/// # 契約
/// - 後: 下位 16 ビットの符号を広げた値 @test(sake::win16gui a_window_procedure_sees_narrow_messages)
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
pub(super) fn signed(value: u32) -> u32 {
    let [low, high, _, _] = value.to_le_bytes();
    layout::signed(u16::from_le_bytes([low, high]))
}

/// 表の関数 `api` の、32 ビットの関数の呼び出し。
///
/// # 契約
/// - 拒む: 指す所の無い far ポインター、読めない構造体なら `End`
/// - 後: 引数の種類の通りに広げた、32 ビットの関数の呼び出し @test(sake::win16gui a_window_procedure_sees_narrow_messages)
/// - 変える: env
/// - 失敗: 変えうる env — 読む途中で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&Windows, &mut Env, &Api16, crate::win::api::Dll, &str, &[u32]) -> Result<Flat, End>)]
pub(super) fn call(win: &Windows, env: &mut Env<'_>, api: &'static Api16, dll: crate::win::api::Dll, name: &'static str, pushed: &[u32]) -> Result<Flat, End> {
    let mut args = Vec::new();
    for (param, &value) in api.params.iter().zip(pushed) {
        if *param == Param::Point {
            args.extend([Arg::Value(signed(value)), Arg::Value(signed(value >> 16))]);
            continue;
        }
        args.push(match param {
            Param::Word | Param::Long => Arg::Value(value),
            Param::Byte => Arg::Value(value & 0xFF),
            Param::Int => Arg::Value(signed(value)),
            Param::Far => Arg::Value(win.far(value)?),
            Param::Handle => Arg::Value(win.wide_handle(value)),
            Param::Instance => Arg::Value(if value == 0 { 0 } else { win.core.image_base }),
            Param::Resource => Arg::Value(win.resource_name(value)?),
            Param::In(_) | Param::InOut(_) if value == 0 => Arg::Value(0),
            Param::In(fields) | Param::InOut(fields) => Arg::Bytes(widened_at(win, env, value, fields)?),
            Param::Point => return Err(state("値で積む POINT")),
            Param::Out(fields) => Arg::Bytes(vec![0; layout::wide_len(fields)]),
        });
    }
    Ok(Flat { dll, name, args, back: AfterFlat::Thunk(api), keep: pushed.to_vec() })
}

/// 戻った後の、構造体の書き戻しと答えの変換。
///
/// # 契約
/// - 拒む: 写しを読めないか、書き戻せなければ `End`
/// - 後: 書くだけの構造体を写し、答えの種類の通りに変えた値 @test(sake::win16gui a_window_procedure_sees_narrow_messages)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 写す途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Api16, Outcome, &Returned) -> Result<u32, End>)]
pub(super) fn back(win: &mut Windows, env: &mut Env<'_>, api: &'static Api16, answer: Outcome, returned: &Returned) -> Result<u32, End> {
    let mut scratch = returned.scratch.iter();
    for (param, &far) in api.params.iter().zip(&returned.keep) {
        match param {
            Param::In(_) | Param::InOut(_) if far == 0 => {}
            Param::In(_) => { scratch.next(); }
            Param::Out(fields) | Param::InOut(fields) => {
                let at = scratch.next().ok_or(state("写しの番地"))?;
                let wide = bytes16(win, env, *at, layout::wide_len(fields))?;
                narrowed_to(win, env, far, fields, &wide)?;
            }
            Param::Byte | Param::Word | Param::Int | Param::Long | Param::Far | Param::Handle | Param::Instance | Param::Resource | Param::Point => {}
        }
    }
    match answer {
        Outcome::Plain => Ok(returned.value),
        Outcome::Handle => win.narrow_handle(returned.value).map(u32::from),
        Outcome::Frees(at) => {
            if returned.value != 0 { win.forget_handle(*returned.keep.get(at).ok_or(state("消したハンドルの引数"))?)?; }
            Ok(returned.value)
        }
        Outcome::Releases(dc) => {
            if returned.value != 0 {
                let number = match dc {
                    Dc::Argument(at) => *returned.keep.get(at).ok_or(state("返す DC の引数"))?,
                    Dc::Painted(at) => {
                        let far = *returned.keep.get(at).ok_or(state("PAINTSTRUCT の引数"))?;
                        let at = win.linear(far).ok_or(state("PAINTSTRUCT の番地"))?;
                        let [low, high] = bytes16(win, env, at, 2)?.try_into().map_err(|_| state("PAINTSTRUCT の DC"))?;
                        u32::from(u16::from_le_bytes([low, high]))
                    }
                };
                win.retire_handle(number)?;
            }
            Ok(returned.value)
        }
    }
}
