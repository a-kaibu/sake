//! システムコールの番号から種類を引く。命令の種類ごとの表は [`i386`]・[`arm64`]・[`x64`]。

use crate::abi::Abi;
use crate::calls::Call;

mod arm64;
mod file_call;
mod i386;
mod i386_files;
mod x64;
mod x64_files;

pub use self::file_call::FileCall;

/// `abi` の番号 `number` のシステムコール。
///
/// # 契約
/// - 拒む: 実装していない番号なら `None`
/// - 後: その番号のシステムコール @test(sort_orders_like_linux) @test(sake-linux::arm64 arm64::programs_end_like_linux)
#[must_use]
pub(crate) const fn numbered(abi: Abi, number: u32) -> Option<Call> {
    match abi {
        Abi::I386 => i386::call(number),
        Abi::Arm64 => arm64::call(number),
        Abi::X64 => x64::call(number),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// NUMA のメモリの方針と Landlock は、作りに無いカーネルと同じに ENOSYS を返す呼び出し。番号は Linux の表のもの。
    #[test]
    fn unbuilt_calls_keep_their_linux_numbers() {
        let tables: [(Abi, [u32; 6]); 3] = [
            (Abi::I386, [274, 275, 276, 444, 445, 446]),
            (Abi::X64, [237, 238, 239, 444, 445, 446]),
            (Abi::Arm64, [235, 236, 237, 444, 445, 446]),
        ];
        for (abi, numbers) in tables {
            assert!(numbers.into_iter().all(|number| matches!(numbered(abi, number), Some(Call::Unbuilt))));
        }
    }
}
