//! dinput の関数の表 (`DirectInputCreateA`・`DirectInputCreateEx`)。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::args::{ComObject, Hinstance, Revision};
use crate::win::cases::Dinput8Case;
use crate::win::ctx::Ctx;
use crate::win::dinput8::Dinput8;
use crate::win::dinput8::api::{E_NOINTERFACE, E_POINTER, new_input, refused, requested_input};
use crate::win::dinput8::create::version_failure;
use crate::win::dinput8::device::DIERR_INVALIDPARAM;
use crate::win::dinput8::object::{Edition, Face, Kind};
use crate::win::dinput8::ids::wanted_face;

/// 実装している dinput の関数。
pub static APIS: [Api; 2] = [
    api!(Dinput, "DirectInputCreateA", typed direct_input_create_a),
    api!(Dinput, "DirectInputCreateEx", typed direct_input_create_ex),
];

/// DirectInputCreateA — IDirectInputA を作る。
///
/// # 契約
/// - 拒む: 集約と NULL のモジュールか作れない版の組、読み込んだイメージの基底でないモジュールなら `End`。出力先に書けなければ access violation
/// - 後: 出力先が NULL なら E_POINTER、集約は E_INVALIDARG (どちらも最後のエラーは変えない)。他は [`new_input`] の A のポインタの答え @test(sake::guests dinput5::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (Hinstance, Revision, Va, ComObject)) -> Result<Reply, End>)]
fn direct_input_create_a(ctx: &mut Ctx<'_, '_, Dinput8>, (instance, version, out, outer): (Hinstance, Revision, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "DirectInputCreateA";
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    if outer.0 != 0 {
        if instance.0 == 0 || version_failure(Edition::Classic, version.0).is_some() {
            return Err(unsupported(API, Dinput8Case::Aggregated));
        }
        return refused(ctx, out, DIERR_INVALIDPARAM);
    }
    new_input(ctx, API, (instance.0, version.0, out), (Edition::Classic, Face::Ansi))
}

/// DirectInputCreateEx — `iid` の IDirectInput を作る。
///
/// # 契約
/// - 拒む: 集約、読み込んだイメージの基底でないモジュールなら `End`。IID を読めないか出力先に書けなければ access violation
/// - 後: 出力先が NULL なら E_POINTER。三つの版の IDirectInput の A・W の他の IID (IUnknown も) は、出力先に書かずに E_NOINTERFACE (どちらも最後のエラーは変えない)。他は [`new_input`] の IID の面のポインタの答え @test(sake::guests dinput7::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (Hinstance, Revision, Va, Va, ComObject)) -> Result<Reply, End>)]
fn direct_input_create_ex(ctx: &mut Ctx<'_, '_, Dinput8>, (instance, version, iid, out, outer): (Hinstance, Revision, Va, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "DirectInputCreateEx";
    let wanted = match requested_input(ctx, API, (iid, out, outer.0))? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    match wanted_face(Kind::Input(Edition::Classic), wanted) {
        Some(face @ (Face::Ansi | Face::Wide)) => new_input(ctx, API, (instance.0, version.0, out), (Edition::Classic, face)),
        Some(Face::Unknown) | None => Ok(Reply::Return(E_NOINTERFACE)),
    }
}
