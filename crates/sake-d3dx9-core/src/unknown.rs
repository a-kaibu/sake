//! d3dx9 のオブジェクトの QueryInterface。

use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

/// E_NOINTERFACE。
pub(crate) const E_NOINTERFACE: u32 = 0x8000_4002;
/// IID_IUnknown。
const IID_UNKNOWN: [u32; 4] = [0, 0, 0x0000_00C0, 0x4600_0000];

/// `iid` の番地の IID が IUnknown か `own` か。
///
/// # Errors
///
/// IID を読めなければ [`Halt::Fault`]。
pub(crate) fn wants(guest: &mut Guest<'_>, iid: Va, own: [u32; 4]) -> Result<bool, Halt> {
    let bytes: [u8; 16] = guest.read(iid)?;
    let mut wanted = [0; 4];
    for (to, from) in wanted.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *to = u32::from_le_bytes(*from);
    }
    Ok(wanted == IID_UNKNOWN || wanted == own)
}
