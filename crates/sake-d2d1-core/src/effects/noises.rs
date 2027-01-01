//! Turbulence の SetValue の値。

use sake_vector::effect::noise::Turbulence;
use sake_vector::real::Real;
use sake_winapi::args::Capacity;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::values::{sized, switch, unmeasured};

/// 番地の二つの 0 以上の整数の値。
fn whole(guest: &mut Guest<'_>, value: (Va, Capacity)) -> Result<[u32; 2], Halt> {
    let [across, down] = sized::<2>(guest, value)?.map(|bits| {
        let held = Real::from_bits(bits);
        let down = held.floored();
        (Real::from_int(down).equals(held) && held.abs().below(Real::of(65536.0))).then(|| u32::try_from(down).ok()).flatten()
    });
    Ok([across.ok_or_else(unmeasured)?, down.ok_or_else(unmeasured)?])
}

/// ノイズ `noise` の `index` 番の値を番地の値にしたもの。
pub(super) fn changed(guest: &mut Guest<'_>, noise: Turbulence, index: u32, value: (Va, Capacity)) -> Result<Turbulence, Halt> {
    match index {
        0 => Ok(Turbulence { origin: whole(guest, value)?, ..noise }),
        1 => Ok(Turbulence { size: whole(guest, value)?, ..noise }),
        2 => Ok(Turbulence { frequency: sized::<2>(guest, value)?.map(Real::from_bits), ..noise }),
        3 => {
            let [octaves] = sized::<1>(guest, value)?;
            Ok(Turbulence { octaves, ..noise })
        }
        // 負の種は測っていない。
        4 => {
            let [seed] = sized::<1>(guest, value)?;
            i32::try_from(seed).map_err(|_| unmeasured())?;
            Ok(Turbulence { seed, ..noise })
        }
        5 => Ok(Turbulence { folded: switch(guest, value)?, ..noise }),
        6 => Ok(Turbulence { stitched: switch(guest, value)?, ..noise }),
        _ => Err(unmeasured()),
    }
}
