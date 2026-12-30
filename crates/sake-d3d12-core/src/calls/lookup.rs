//! 検査の層などを作る入口と、実験の機能の切り替え。

use core::marker::PhantomData;

use sake_save::Save;
use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{E_NOINTERFACE, Made, NewObject, S_FALSE, S_OK, State, Wanted, publish, unmakeable};
use crate::device::enableable;
use crate::object::{Body, Kind, Plain, class_kind, debug_kind};

/// 区画を作った後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Making {
    /// 作るもの。
    plain: Plain,
    /// 渡すポインタ。
    wanted: Wanted,
}

/// IID を読み、それで選んだ種類のオブジェクトを頼む。NULL の出力先は IID を見ずに S_FALSE。
fn make(guest: &mut Guest<'_>, iid: Va, out: Va, choose: impl FnOnce(&[u8; 16]) -> Plain) -> Result<Step<NewObject, Making>, Halt> {
    if out.get() == 0 {
        return Ok(Step::Done(Answer::new(S_FALSE)));
    }
    let wanted = Wanted { iid: guest.read(iid)?, out };
    let plain = choose(&wanted.iid);
    let kind = Kind::Plain(plain);
    Ok(match unmakeable(guest, kind, wanted)? {
        Some(refused) => Step::Done(Answer::new(refused)),
        None => Step::Ask(NewObject { kind, block: 0 }, Making { plain, wanted }),
    })
}

/// オブジェクトを一つ作って渡す入口。
pub trait Entrance {
    /// 引数の組。
    type Args: PortableArgs;

    /// 引数から、作る種類を決めて頼む。
    ///
    /// # Errors
    /// クラスか IID を読めない。出力先に書けない。
    fn begin(guest: &mut Guest<'_>, args: Self::Args) -> Result<Step<NewObject, Making>, Halt>;
}

/// [`Entrance`] の表の行。
pub struct Entering<E>(PhantomData<E>);

impl<E: Entrance> Operation for Entering<E> {
    type Args = E::Args;
    type State<'a> = State<'a>;
    type Ask = NewObject;
    type Next = Making;

    fn start(mut state: State<'_>, args: E::Args) -> Result<Step<NewObject, Making>, Halt> {
        E::begin(&mut state.guest, args)
    }

    fn resume(mut state: State<'_>, Making { plain, wanted }: Making, made: Made) -> Result<Step<NewObject, Making>, Halt> {
        publish(&mut state, made.faces, Body::Plain(plain), wanted).map(Step::Done)
    }
}

/// D3D12GetInterface。
pub struct GetInterface;

impl Entrance for GetInterface {
    type Args = (Va, Va, Va);

    /// # 契約
    /// - 後: 知らないクラスは出力先に触れず E_NOINTERFACE。他は呼ぶ度に新しいオブジェクト。最後のエラーは変えない @test(sake::guests d3d12dev::the_default_host_matches_windows)
    fn begin(guest: &mut Guest<'_>, (class, iid, out): (Va, Va, Va)) -> Result<Step<NewObject, Making>, Halt> {
        match class_kind(&guest.read(class)?) {
            Some(plain) => make(guest, iid, out, |_| plain),
            None => Ok(Step::Done(Answer::new(E_NOINTERFACE))),
        }
    }
}

/// D3D12GetDebugInterface。
pub struct GetDebugInterface;

impl Entrance for GetDebugInterface {
    type Args = (Va, Va);

    /// # 契約
    /// - 後: 検査の層・道具・外れたときの記録の設定のうち、IID を答える始めの種類の新しいオブジェクト。無ければ NULL と E_NOINTERFACE @test(sake::guests d3d12dev::the_default_host_matches_windows)
    fn begin(guest: &mut Guest<'_>, (iid, out): (Va, Va)) -> Result<Step<NewObject, Making>, Halt> {
        make(guest, iid, out, debug_kind)
    }
}

/// D3D12EnableExperimentalFeatures — 実験の機能を、頼まれた列のものだけにする。
///
/// # 契約
/// - 後: 無い列か、WARP で入れられる機能だけの列なら S_OK で、入れてある機能が変われば生きている装置は全て外れる。他を含めば何も変えず E_NOINTERFACE @test(sake::guests d3d12dev::the_default_host_matches_windows) @test(sake::guests d3d12rest::the_default_host_matches_windows)
///
/// # Errors
/// IID を読めない。
pub fn enable_experimental_features(mut state: State<'_>, (count, iids, _configurations, _sizes): (DataLength, Va, Va, Va)) -> Result<Answer, Halt> {
    let mut at = iids;
    for _ in 0..count.0 {
        if !enableable(&state.guest.read(at)?) {
            return Ok(Answer::new(E_NOINTERFACE));
        }
        at = at.wrapping_add(16);
    }
    state.runtime.switch(count.0 != 0);
    Ok(Answer::new(S_OK))
}
