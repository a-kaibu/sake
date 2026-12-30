//! msdmo の DMO_MEDIA_TYPE の作り方・写し方・放し方 (`Mo*MediaType`)。
//!
//! 全て Windows 実機 (guest/mediatype.golden) で測った。型は 18 語で、後ろの三つが持ち主 `pUnk`・書式の大きさ・書式のブロック。
//! - 初期化は後ろの三語だけを書き、他の語には触れない。取れなければ E_OUTOFMEMORY と ERROR_NOT_ENOUGH_MEMORY で、`pUnk` と書式の番地を
//!   NULL にし、書式の大きさは変えない。
//! - 写しは初期化と同じに書式のブロックを取り、前の 15 語と書式の中身を写す。書式の大きさか番地が 0 なら書式は無し。`pUnk` は写さず NULL にし、
//!   AddRef も Release も呼ばない。取れなければ前の 15 語も変えない。
//! - 放すと、書式のブロックを返して `pUnk` と書式の番地を NULL にし、書式の大きさは残す。


use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::alloc::Allocate;
use sake_winapi::args::DataLength;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

pub use self::copying::{CopyMediaType, CreateMediaType, DuplicateMediaType};
pub use self::freeing::{DeleteMediaType, FreeMediaType, Releasing};

mod copying;
mod freeing;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

sake_core::cases! {
    /// msdmo の、扱わない使い方。
    MsdmoCase {
        FormatNotAllocated = "CoTaskMemAlloc のブロックでない書式か型を放す",
    }
}

/// S_OK。
const S_OK: u32 = 0;
/// E_POINTER。
const E_POINTER: u32 = 0x8000_4003;
/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000E;

/// 型のバイト数。
const TYPE_SIZE: u32 = 72;
/// `pUnk` の位置。その後に書式の大きさと番地が続く。
const OWNER: u32 = 60;
/// 書式の大きさの位置。
const FORMAT_SIZE: u32 = 64;
/// 書式の番地の位置。
const FORMAT: u32 = 68;

/// 型の中の欄の番地。
const fn field(at: u32, offset: u32) -> Va {
    Va::new(at.wrapping_add(offset))
}

/// `pUnk` と書式の番地を NULL にする。
fn disown(guest: &mut Guest<'_>, at: u32) -> Result<(), Halt> {
    guest.write(field(at, OWNER), &[0; 4])?;
    guest.write(field(at, FORMAT), &[0; 4])
}

/// 書式の大きさと番地を書く。
fn point(guest: &mut Guest<'_>, at: u32, size: u32, format: u32) -> Result<(), Halt> {
    guest.write(field(at, FORMAT_SIZE), &size.to_le_bytes())?;
    guest.write(field(at, FORMAT), &format.to_le_bytes())
}

/// ブロックが取れないときの答え: E_OUTOFMEMORY と ERROR_NOT_ENOUGH_MEMORY。
const fn no_memory() -> Answer {
    Answer::fail(WinError::NOT_ENOUGH_MEMORY, E_OUTOFMEMORY)
}

/// 取ったブロックが頼んだ数あるか。
fn blocks<const N: usize>(reply: Vec<u32>) -> Result<[u32; N], Halt> {
    <[u32; N]>::try_from(reply).map_err(|_| Halt::Broken(Broken::State("頼んだ数と違うブロック")))
}

/// [`InitMediaType`] の続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Initializing {
    /// 型。
    at: u32,
    /// 書式の大きさ。
    size: u32,
}

/// `MoInitMediaType(型, 書式の大きさ)`。
///
/// # 契約
/// - 後: NULL の型は E_POINTER。他は `pUnk` を NULL、書式の大きさを `size`、書式を新しいブロック (0 バイトなら NULL) にして S_OK。取れなければ `pUnk` と書式の番地を NULL にして E_OUTOFMEMORY と ERROR_NOT_ENOUGH_MEMORY @test(prop_init_points_at_a_new_format) @test(sake::guests mediatype::the_default_host_matches_windows)
pub struct InitMediaType;

impl Operation for InitMediaType {
    type Args = (Va, DataLength);
    type State<'a> = Guest<'a>;
    type Ask = Allocate;
    type Next = Initializing;

    fn start(mut guest: Guest<'_>, (at, size): (Va, DataLength)) -> Result<Step<Allocate, Initializing>, Halt> {
        let (at, size) = (at.get(), size.0);
        if at == 0 {
            return Ok(Step::Done(Answer::new(E_POINTER)));
        }
        disown(&mut guest, at)?;
        if size == 0 {
            point(&mut guest, at, 0, 0)?;
            return Ok(Step::Done(Answer::new(S_OK)));
        }
        Ok(Step::Ask(Allocate(vec![size]), Initializing { at, size }))
    }

    fn resume(mut guest: Guest<'_>, next: Initializing, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Initializing>, Halt> {
        let Some(reply) = reply else { return Ok(Step::Done(no_memory())) };
        let [format] = blocks(reply)?;
        point(&mut guest, next.at, next.size, format)?;
        Ok(Step::Done(Answer::new(S_OK)))
    }
}
