//! dinput の関数の表 (`DirectInputCreateA`)。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Dinput8Case;
use crate::win::ctx::Ctx;
use crate::win::dinput8::Dinput8;
use crate::win::dinput8::api::{E_POINTER, new_input, refused};
use crate::win::dinput8::create::version_failure;
use crate::win::dinput8::device::DIERR_INVALIDPARAM;
use crate::win::dinput8::object::{Edition, Face};

/// 実装している dinput の関数。
pub static APIS: [Api; 1] = [
    api!(Dinput, "DirectInputCreateA", direct_input_create_a),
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
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (u32, u32, Va, u32)) -> Result<Reply, End>)]
fn direct_input_create_a(ctx: &mut Ctx<'_, '_, Dinput8>, (instance, version, out, outer): (u32, u32, Va, u32)) -> Result<Reply, End> {
    const API: &str = "DirectInputCreateA";
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    if outer != 0 {
        if instance == 0 || version_failure(Edition::Classic, version).is_some() {
            return Err(unsupported(API, Dinput8Case::Aggregated));
        }
        return refused(ctx, out, DIERR_INVALIDPARAM);
    }
    new_input(ctx, API, (instance, version, out), (Edition::Classic, Face::Ansi))
}
