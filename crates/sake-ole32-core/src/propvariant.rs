//! PROPVARIANT (ole32 の `PropVariantClear`)。
//!
//! Windows 実機 (guest/propclear.golden) で測った決まり: 型の持つ CoTaskMemAlloc のブロックを返し、16 バイト (予約の語と値の全て) を
//! 0 にして S_OK。NULL の PROPVARIANT は何もせずに S_OK。最後のエラーは変えない。

use sake_save::Save;
use sake_winapi::alloc::Release;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::cases::Ole32Case;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 型 `kind` の、値の二語が `low`・`high` の PROPVARIANT が持つ CoTaskMemAlloc のブロックの番地。
///
/// # 契約
/// - 拒む: 測っていない型なら `None`
/// - 後: VT_EMPTY・VT_NULL・VT_I2・VT_I4・VT_R8・VT_DATE・VT_ERROR・VT_BOOL・VT_UI4・VT_I8・VT_UI8・VT_FILETIME は持たないので 0、VT_LPSTR・VT_LPWSTR・VT_CLSID は初めの語、VT_BLOB は二番目の語 @kani(prop_variant_owned) @test(sake::guests propclear::the_default_host_matches_windows)
const fn owned(kind: u16, low: u32, high: u32) -> Option<u32> {
    match kind {
        0..=3 | 5 | 7 | 10 | 11 | 19..=21 | 64 => Some(0),
        30 | 31 | 72 => Some(low),
        65 => Some(high),
        _ => None,
    }
}

/// 持つブロックを返した後に 0 にする PROPVARIANT。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Clearing {
    /// PROPVARIANT の番地。
    value: Va,
}

/// `PropVariantClear(PROPVARIANT)`。
///
/// # 契約
/// - 拒む: [`owned`] の拒む型か、CoTaskMemAlloc のブロックでない番地は `Unsupported`。読み書きできなければ access violation
/// - 後: [`owned`] のブロックを返し、16 バイトを全て 0 にして S_OK。NULL の PROPVARIANT は何もせずに S_OK。最後のエラーは変えない @test(sake::guests propclear::the_default_host_matches_windows)
pub struct PropVariantClear;

/// S_OK を返して、PROPVARIANT を 0 にする。
fn cleared(mut guest: Guest<'_>, value: Va) -> Result<Step<Release, Clearing>, Halt> {
    guest.write(value, &[0; 16])?;
    Ok(Step::Done(Answer::new(0)))
}

impl Operation for PropVariantClear {
    type Args = (Va,);
    type State<'a> = Guest<'a>;
    type Ask = Release;
    type Next = Clearing;

    fn start(mut guest: Self::State<'_>, (value,): Self::Args) -> Result<Step<Release, Clearing>, Halt> {
        if value.get() == 0 {
            return Ok(Step::Done(Answer::new(0)));
        }
        let [k0, k1, _, _, _, _, _, _, a0, a1, a2, a3, b0, b1, b2, b3] = guest.read::<16>(value)?;
        let block = owned(u16::from_le_bytes([k0, k1]), u32::from_le_bytes([a0, a1, a2, a3]), u32::from_le_bytes([b0, b1, b2, b3]))
            .ok_or(Halt::Refused(Ole32Case::PropertyType.into()))?;
        if block == 0 { cleared(guest, value) } else { Ok(Step::Ask(Release { block }, Clearing { value })) }
    }

    fn resume(guest: Self::State<'_>, Clearing { value }: Clearing, freed: bool) -> Result<Step<Release, Clearing>, Halt> {
        if !freed {
            return Err(Halt::Refused(Ole32Case::NotHeapBlock.into()));
        }
        cleared(guest, value)
    }
}
