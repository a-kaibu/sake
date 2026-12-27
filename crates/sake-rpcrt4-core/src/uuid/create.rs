//! UUID を作る関数と、比べる関数。

use sake_num::{Absent, OrAbsent as _};
use sake_ole32_core::guid::equality;
use sake_ole32_core::sequential::sequential;
use sake_save::Save;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Fresh, NIL, RPC_S_OK, RPC_S_UUID_LOCAL_ONLY, Uuids, uuid_at, write_answer};

/// `UuidCreateNil(UUID の出力先)`: 0 の UUID を書く。
///
/// # Errors
///
/// 書けない番地。
///
/// # 契約
/// - 後: 上の通り @test(nil_is_written_and_recognised)
pub fn uuid_create_nil(mut guest: Guest<'_>, (out,): (Va,)) -> Result<Answer, Halt> {
    write_answer(&mut guest, out, &NIL, RPC_S_OK)
}

/// 番地 `left` と `right` の UUID が同じなら 1、他は 0。番地 `status` へ RPC_S_OK を書く。
fn same(guest: &mut Guest<'_>, left: Va, right: Va, status: Va) -> Result<Answer, Halt> {
    let left = uuid_at(guest, left)?;
    let right = uuid_at(guest, right)?;
    write_answer(guest, status, &RPC_S_OK.to_le_bytes(), equality(&left, &right))
}

/// `UuidEqual(UUID, UUID, 状態の出力先)`。NULL は 0 の UUID。
///
/// # Errors
///
/// 触れられない番地。
///
/// # 契約
/// - 後: 16 バイトの全てが同じなら 1 @test(equality_follows_the_bytes)
pub fn uuid_equal(mut guest: Guest<'_>, (left, right, status): (Va, Va, Va)) -> Result<Answer, Halt> {
    same(&mut guest, left, right, status)
}

/// `UuidIsNil(UUID, 状態の出力先)`。
///
/// # Errors
///
/// 触れられない番地。
///
/// # 契約
/// - 後: 0 の UUID か NULL なら 1 @test(nil_is_written_and_recognised)
pub fn uuid_is_nil(mut guest: Guest<'_>, (id, status): (Va, Va)) -> Result<Answer, Halt> {
    same(&mut guest, id, Va::new(0), status)
}

/// `UuidCreate(UUID の出力先)`。
#[derive(Debug)]
pub struct UuidCreate;

/// [`UuidCreate`] の続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Created {
    /// UUID の出力先。
    #[save(1)]
    out: Va,
}

impl Operation for UuidCreate {
    type Args = (Va,);
    type State<'a> = Guest<'a>;
    type Ask = Fresh;
    type Next = Created;

    fn start(_: Guest<'_>, (out,): (Va,)) -> Result<Step<Fresh, Created>, Halt> {
        Ok(Step::Ask(Fresh { first: false }, Created { out }))
    }

    fn resume(mut guest: Guest<'_>, next: Created, id: [u8; 16]) -> Result<Step<Fresh, Created>, Halt> {
        write_answer(&mut guest, next.out, &id, RPC_S_OK).map(Step::Done)
    }
}

/// [`CreateSequential`] が借りる状態。
pub struct Clocked<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// rpcrt4 の状態。
    pub uuids: &'a mut Uuids,
    /// 今 (FILETIME)。
    pub now: u64,
}

/// `UuidCreateSequential(UUID の出力先)`。初めての呼び出しは自分を初期化し、ノードを一つ決めて使い続ける。
#[derive(Debug)]
pub struct CreateSequential;

/// [`CreateSequential`] の続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Sequenced {
    /// UUID の出力先。
    #[save(1)]
    out: Va,
}

/// 版 1 の UUID を書いて RPC_S_UUID_LOCAL_ONLY。
fn write_sequential(state: Clocked<'_>, out: Va, node: [u8; 16]) -> Result<Step<Fresh, Sequenced>, Halt> {
    let Clocked { mut guest, uuids, now } = state;
    uuids.node = Some(node);
    let ticks = uuids.ticks.take(now);
    write_answer(&mut guest, out, &sequential(ticks, node), RPC_S_UUID_LOCAL_ONLY).map(Step::Done)
}

impl Operation for CreateSequential {
    type Args = (Va,);
    type State<'a> = Clocked<'a>;
    type Ask = Fresh;
    type Next = Sequenced;

    fn start(state: Clocked<'_>, (out,): (Va,)) -> Result<Step<Fresh, Sequenced>, Halt> {
        let first = state.uuids.begin();
        // 初めての呼び出しは、最後のエラーを置くのも運ぶ側に頼む
        let known = state.uuids.node;
        let Some(node) = known else { return Ok(Step::Ask(Fresh { first }, Sequenced { out })) };
        if first {
            return Ok(Step::Ask(Fresh { first }, Sequenced { out }));
        }
        write_sequential(state, out, node)
    }

    fn resume(state: Clocked<'_>, next: Sequenced, id: [u8; 16]) -> Result<Step<Fresh, Sequenced>, Halt> {
        let node = state.uuids.node.absent(Absent::Unset, id);
        write_sequential(state, next.out, node)
    }
}
