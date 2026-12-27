//! rpcrt4 の UUID (`Uuid*`) と、その文字列 (`RpcStringFree*`)。
//!
//! 全て Windows 実機 (guest/uuid.golden・guest/uuidfirst.golden と、guest/uuidstart.h の五つのゲスト) で測った。
//! - 文字列は波括弧の無い小文字の `8-4-4-4-12` で、プロセスのヒープの丁度の大きさのブロックに置く。読むときは大文字も良く、前後に
//!   一字でも余れば RPC_S_INVALID_STRING_UUID で何も書かない。NULL の文字列は 0 の UUID。
//! - UuidEqual と UuidIsNil は、NULL を 0 の UUID とみなし、状態に RPC_S_OK を書く。
//! - rpcrt4 は、UuidToString・NULL でない文字列の UuidFromStringA・UuidCreateSequential が初めて呼ばれたときに自分を初期化し、最後の
//!   エラーを ERROR_ACCESS_DENIED にする。他の関数 (UuidFromStringW と UuidCreate も) は初期化せず、最後のエラーは他のどの呼び出しでも
//!   変わらない。
//! - UuidCreate は版 4 (乱数)、UuidCreateSequential は版 1 (時刻と網の番地)。続けて呼んだ UuidCreateSequential は時刻だけが一つ
//!   (100 ナノ秒) 増える。sake の仮想の機械は網の番地を持たないので、Windows の網の装置の無い機械と同じに、乱数の番地 (RFC 4122 の
//!   組の印を立てる) を使い、答えは RPC_S_UUID_LOCAL_ONLY。

mod ask;
mod create;
mod text;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_save::Save;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

pub use ask::{Begin, Block, Fresh, Release};
pub use create::{Clocked, CreateSequential, UuidCreate, uuid_create_nil, uuid_equal, uuid_is_nil};
pub use text::{FromStringA, Narrow, Printing, StringFree, ToStringA, ToStringW, uuid_from_string_w};

/// RPC_S_OK。
pub const RPC_S_OK: u32 = 0;
/// RPC_S_INVALID_STRING_UUID。
pub const RPC_S_INVALID_STRING_UUID: u32 = 1705;
/// RPC_S_UUID_LOCAL_ONLY。
pub const RPC_S_UUID_LOCAL_ONLY: u32 = 1824;

/// UUID の 16 バイト (メモリの並び)。
type Uuid = [u8; 16];
/// 0 の UUID。
const NIL: Uuid = [0; 16];

/// UUID の関数の状態 (プロセスごと)。
#[derive(Debug, Default, Save)]
pub struct Uuids {
    /// 自分を初期化したか。
    #[save(1)]
    started: bool,
    /// UuidCreateSequential の、時刻の残り。
    #[save(2)]
    ticks: sake_ole32_core::sequential::Ticks,
    /// UuidCreateSequential の、時計の列と番地の元。
    #[save(3)]
    node: Option<Uuid>,
}

impl Uuids {
    /// 初期化したと覚え、この呼び出しが最初だったかを返す。
    const fn begin(&mut self) -> bool {
        !core::mem::replace(&mut self.started, true)
    }
}

/// 番地 `out` へ `bytes` を書いて `value` を返す。
fn write_answer(guest: &mut Guest<'_>, out: Va, bytes: &[u8], value: u32) -> Result<Answer, Halt> {
    guest.write(out, bytes)?;
    Ok(Answer::new(value))
}

/// 番地 `at` の UUID。NULL は 0 の UUID。
fn uuid_at(guest: &mut Guest<'_>, at: Va) -> Result<Uuid, Halt> {
    if at.get() == 0 { Ok(NIL) } else { guest.read::<16>(at) }
}
