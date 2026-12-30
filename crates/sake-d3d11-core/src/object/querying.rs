//! 問い合わせ (ID3D11Query・ID3D11Predicate) と数え上げを作る。
//!
//! 実機 (guest/d3d11make.golden・d3d11later.golden・d3d11slots.golden・d3d10objects.golden・d3d11tags.golden)。

use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::Kind;
use super::child::Child;
use super::creating::{Created, Creating, Placed, declined, placed, placing, words};
use super::describing::Described;
use super::lookup::device;
use super::making::{Making, Which};
use crate::cases::D3d11CoreCase;
use crate::describe::Refused;
use crate::faces::Face;
use crate::lives::Id;
use crate::query::{Asked, Query, creatable, creatable10, known_counter10, predicable10, size, size10};

#[cfg(test)]
mod tests;

/// S_FALSE。
const S_FALSE: u32 = 1;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// DXGI_ERROR_UNSUPPORTED。
const UNSUPPORTED: u32 = 0x887A_0004;
/// D3D11_QUERY_OCCLUSION_PREDICATE。
const OCCLUSION_PREDICATE: u32 = 5;
/// D3D11_QUERY_SO_OVERFLOW_PREDICATE。
const OVERFLOW_PREDICATE: u32 = 7;

/// 装置 `device` の問い合わせを、主な面を作ってから `then` の面で返す頼み。
fn making(device: Id, query: Query, (face, then): (Face, Option<Face>), out: Va) -> Created {
    let which = Which::New { kind: Box::new(Kind::Child(Child::Query(query))), parents: vec![device], held: Vec::new() };
    Ok(Step::Ask(Making { which, face, then }, placing(out)))
}

/// 参照 1 の問い合わせを `face` の面で作る。出力先が NULL なら作らない。
fn asked(device: Id, [kind, misc]: [u32; 2], (face, out): (Face, Va)) -> Created {
    if out.get() == 0 {
        return Ok(Step::Done(Answer::new(S_FALSE)));
    }
    making(device, Query::new(Asked { kind, misc }), (face, None), out)
}

fn create_query(mut creating: Creating<'_>, (this, desc, out): (ComObject, Va, Va)) -> Created {
    let (device, _) = device(creating.objects, this.0)?;
    let Some([kind, misc]) = words::<2>(&mut creating.guest, desc)?.filter(|[kind, _]| size(*kind).is_some()) else {
        return declined(creating.guest, out, Refused::Bad);
    };
    if misc != 0 {
        return Err(Halt::Refused(D3d11CoreCase::QueryFlags.into()));
    }
    asked(device, [kind, misc], (Face::Main, out))
}

fn create_query1(mut creating: Creating<'_>, (this, desc, out): (ComObject, Va, Va)) -> Created {
    let (device, _) = device(creating.objects, this.0)?;
    let described = words::<3>(&mut creating.guest, desc)?.filter(|[kind, misc, context]| creatable(Asked { kind: *kind, misc: *misc }, *context));
    let Some([kind, misc, context]) = described.filter(|_| out.get() != 0) else {
        return declined(creating.guest, out, Refused::Bad);
    };
    let query = Query::new(Asked { kind, misc }).on(context);
    let then = query.predicate().then_some(Face::Query1);
    making(device, query, (Face::Main, then), out)
}

fn create_predicate(mut creating: Creating<'_>, (this, desc, out): (ComObject, Va, Va)) -> Created {
    let (device, _) = device(creating.objects, this.0)?;
    let Some([kind, misc]) = words::<2>(&mut creating.guest, desc)? else {
        return Err(Halt::Refused(D3d11CoreCase::BadPointer.into()));
    };
    let most = match kind {
        OCCLUSION_PREDICATE => 1,
        OVERFLOW_PREDICATE => 0,
        _ => return Ok(Step::Done(Answer::new(E_INVALIDARG))),
    };
    if misc > most {
        return declined(creating.guest, out, Refused::Bad);
    }
    asked(device, [kind, misc], (Face::Main, out))
}

/// ID3D10 の装置の問い合わせと条件: `accepts` の受ける説明を D3D10 の面で作る。
fn create_ten(mut creating: Creating<'_>, accepts: fn(Asked) -> bool, (this, desc, out): (ComObject, Va, Va)) -> Created {
    let (device, _) = device(creating.objects, this.0)?;
    let Some([kind, misc]) = words::<2>(&mut creating.guest, desc)?.filter(|[kind, misc]| accepts(Asked { kind: *kind, misc: *misc })) else {
        return declined(creating.guest, out, Refused::Bad);
    };
    asked(device, [kind, misc], (Face::D3d10Query, out))
}

fn create_query10(creating: Creating<'_>, args: (ComObject, Va, Va)) -> Created {
    create_ten(creating, creatable10, args)
}

fn create_predicate10(creating: Creating<'_>, args: (ComObject, Va, Va)) -> Created {
    create_ten(creating, predicable10, args)
}

/// 問い合わせを作る方法の操作。
macro_rules! querying {
    ($(#[$doc:meta])* $name:ident => $start:ident) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = (ComObject, Va, Va);
            type State<'a> = Creating<'a>;
            type Ask = Making;
            type Next = Placed;

            fn start(creating: Creating<'_>, args: Self::Args) -> Created {
                $start(creating, args)
            }

            fn resume(creating: Creating<'_>, next: Placed, address: u32) -> Created {
                placed(creating, next, address)
            }
        }
    };
}

querying! {
    /// ID3D11Device::CreateQuery。
    ///
    /// # 契約
    /// - 拒む: 装置でない、測っていない旗、読み書きできない番地
    /// - 後: 受ける種類なら参照 1 の問い合わせで S_OK、他は E_INVALIDARG で NULL。出力先が NULL なら作らず S_FALSE @test(sake_d3d11_core::object::querying::tests::a_query_is_made_only_for_known_kinds) @test(sake::guests d3d11make::the_default_host_matches_windows)
    CreateQuery => create_query
}

querying! {
    /// ID3D11Device3::CreateQuery1。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、読み書きできない番地
    /// - 後: 作れる説明なら参照 1 の問い合わせ (条件にも使える種類は ID3D11Query1 の面) で S_OK、他と出力先が NULL の説明は E_INVALIDARG @test(sake::guests d3d11later::the_default_host_matches_windows) @test(sake_d3d11_core::object::querying::tests::a_query_is_made_only_for_known_kinds)
    CreateQuery1 => create_query1
}

querying! {
    /// ID3D11Device::CreatePredicate。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、読み書きできない番地
    /// - 後: 隠れの条件 (旗は 0 か D3D11_QUERY_MISC_PREDICATEHINT) と流しのあふれの条件 (旗は 0) なら参照 1 の条件で S_OK、出力先が NULL なら作らず S_FALSE。旗が違えば NULL を書いて、種類が違えば書かずに E_INVALIDARG @test(sake::guests d3d11slots::the_default_host_matches_windows) @test(sake_d3d11_core::object::querying::tests::a_query_is_made_only_for_known_kinds)
    CreatePredicate => create_predicate
}

querying! {
    /// ID3D10Device1::CreateQuery。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、読み書きできない番地
    /// - 後: [`creatable10`] の受ける説明なら D3D10 の面で S_OK、出力先が NULL なら S_FALSE、他は E_INVALIDARG で NULL @test(sake::guests d3d10objects::the_default_host_matches_windows)
    CreateQuery10 => create_query10
}

querying! {
    /// ID3D10Device1::CreatePredicate。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、読み書きできない番地
    /// - 後: [`predicable10`] の受ける説明なら D3D10 の面で S_OK、出力先が NULL なら S_FALSE、他は E_INVALIDARG で NULL @test(sake::guests d3d10objects::the_default_host_matches_windows)
    CreatePredicate10 => create_predicate10
}

/// ID3D11Device::CreateCounter — ソフトウェアの描画器は、装置ごとの数え上げを持たない。
///
/// # 契約
/// - 拒む: 装置でない
/// - 後: どの種類でも出力先に触らず E_INVALIDARG @test(sake::guests d3d11tags::the_default_host_matches_windows)
pub fn create_counter(view: Described<'_>, (this, _desc, _out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    device(view.objects, this.0)?;
    Ok(Answer::new(E_INVALIDARG))
}

/// ID3D10Device1::CreateCounter。
///
/// # 契約
/// - 拒む: 装置でないか、読めない番地
/// - 後: どれも出力先に触らず、D3D10_COUNTER の番号は DXGI_ERROR_UNSUPPORTED、他と説明が NULL なら E_INVALIDARG @test(sake::guests d3d10objects::the_default_host_matches_windows)
pub fn create_counter10(mut view: Described<'_>, (this, desc, _out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    device(view.objects, this.0)?;
    let known = words::<2>(&mut view.guest, desc)?.is_some_and(|[counter, _]| known_counter10(counter));
    Ok(Answer::new(if known { UNSUPPORTED } else { E_INVALIDARG }))
}

/// ID3D11Device::CheckCounter の引数: 装置と、触らない九つの番地。
type Checked = (ComObject, Va, Va, Va, Va, Va, Va, Va, Va, Va);

/// ID3D11Device::CheckCounter。
///
/// # 契約
/// - 拒む: 装置でない
/// - 後: どの説明でも何も書かず E_INVALIDARG @test(sake::guests d3d11tags::the_default_host_matches_windows)
pub fn check_counter(view: Described<'_>, (this, ..): Checked) -> Result<Answer, Halt> {
    device(view.objects, this.0)?;
    Ok(Answer::new(E_INVALIDARG))
}

/// ID3D10Asynchronous::GetDataSize。
///
/// # 契約
/// - 拒む: 問い合わせでない
/// - 後: D3D10 の答えの大きさ @test(sake::guests d3d10objects::the_default_host_matches_windows)
pub fn get_data_size10(view: Described<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let query = view.query(this)?;
    size10(query.kind).map(Answer::new).ok_or(Halt::Broken(sake_core::end::Broken::State("問い合わせの種類")))
}
