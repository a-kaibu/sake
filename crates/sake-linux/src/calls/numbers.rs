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
