//! bcryptprimitives の `ProcessPrng`。Rust の実行時がハッシュの種を取る (rg.exe)。
//!
//! 乱数の源は `CryptGenRandom` と同じ番号の SHA-1 で、番号の範囲を分けて、二つが同じ並びにならないようにする。

#[cfg(test)]
mod tests;

use sake_num::host_len;
use sake_save::Save;
use sake_winapi::guest::{Guest, Ptr};
use sake_winapi::portable::SizeT;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use crate::cases::Advapi32Case;
use crate::random::{Drawn, Stream};

/// 今までに渡した乱数の塊の数 (プロセスごと)。
#[derive(Debug, Default, Save)]
pub struct Handed(u64);

/// `ProcessPrng` が借りるもの。
pub struct Prng<'a> {
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
    /// 渡した数。
    pub handed: &'a mut Handed,
}

/// `ProcessPrng(入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: 書けない入れ物は `Refused` で、渡した数は進めない
/// - 後: 大きさのバイトの乱数を書いて TRUE (大きさ 0 は番地を見ない。最後のエラーは変えない) @test(each_call_continues_the_stream)
///   @test(sake::guests prng::the_default_host_matches_windows) @test(sake::guests x64prng::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn process_prng(Prng { mut guest, handed }: Prng<'_>, (buffer, SizeT(length)): (Ptr, SizeT)) -> Result<Answer, Halt> {
    let unwritable = || Halt::Refused(Advapi32Case::UnwritableRandom.into());
    // 4 GiB 以上の大きさを書ける入れ物は、この番地の空間に無い。
    let length = u32::try_from(length).map_err(|_| unwritable())?;
    if length != 0 {
        let at = buffer.near().ok_or_else(unwritable)?;
        let Drawn { bytes, used } = Stream::Primitives.draw(handed.0, host_len(length));
        refuse_fault(guest.write(at, &bytes), Advapi32Case::UnwritableRandom)?;
        handed.0 = used;
    }
    Ok(Answer::new(1))
}
