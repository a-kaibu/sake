//! IUnknown の三つの方法。d3d12.dll のどのオブジェクトも同じ処理で、台帳の名前は ID3D12Object を使う。

use sake_winapi::args::ComObject;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Discard, State, Wanted, hand};
use crate::object::{Released, Runtime};

/// ID3D12Object::QueryInterface。
///
/// # 契約
/// - 後: NULL の出力先は IID を見ずに断る (工場だけは確かめずに進む)。答える IID なら参照を一つ増やしてポインタを書き S_OK @test(sake::guests d3d12dev::the_default_host_matches_windows) @test(sake::guests d3d12back::the_default_host_matches_windows)
///
/// # Errors
/// 生きているオブジェクトのポインタでない。IID を読めないか、出力先に書けない。
pub fn query_interface(mut state: State<'_>, (this, iid, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let object = state.runtime.object(this.0)?;
    if out.get() == 0
        && let Some(refused) = object.body().kind().refuses_null_out()
    {
        return Ok(Answer::new(refused));
    }
    let iid = state.guest.read(iid)?;
    hand(object, &mut state.guest, Wanted { iid, out }).map(Answer::new)
}

/// ID3D12Object::AddRef。
///
/// # 契約
/// - 後: 参照を一つ増やした後の数。最後のエラーは変えない @test(sake::guests d3d12dev::the_default_host_matches_windows)
///
/// # Errors
/// 生きているオブジェクトのポインタでない。数があふれる。
pub fn add_ref(runtime: &mut Runtime, (this,): (ComObject,)) -> Result<Answer, Halt> {
    runtime.object(this.0)?.retain().map(Answer::new)
}

/// ID3D12Object::Release。
pub struct Release;

impl Operation for Release {
    type Args = (ComObject,);
    type State<'a> = &'a mut Runtime;
    type Ask = Discard;
    type Next = Option<WinError>;

    /// # 契約
    /// - 後: 残りの数。0 なら区画とブロックを返し、最後の装置なら最後のエラーは ERROR_NOT_LOCKED @test(sake::guests d3d12dev::the_default_host_matches_windows) @test(sake::guests d3d12back::the_default_host_matches_windows)
    fn start(runtime: &mut Runtime, (this,): (ComObject,)) -> Result<Step<Discard, Option<WinError>>, Halt> {
        Ok(match runtime.release(this.0)? {
            Released::Left(left) => Step::Done(Answer::new(left)),
            Released::Gone { remains, last_device } => Step::Ask(Discard(remains), last_device.then_some(WinError::NOT_LOCKED)),
        })
    }

    fn resume(_: &mut Runtime, error: Option<WinError>, (): ()) -> Result<Step<Discard, Option<WinError>>, Halt> {
        Ok(Step::Done(Answer { error, ..Answer::new(0) }))
    }
}
