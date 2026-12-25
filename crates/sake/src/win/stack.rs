//! 新しいスレッドのスタックの予約の大きさ。CreateThread の大きさの引数と、実行ファイルのヘッダの SizeOfStackReserve・SizeOfStackCommit で決まる。
//! スレッドを作る所は、ここで決めた [`PageLen`] だけを受け取る。

use crate::guest::{PageLen, align_up};
use crate::pe::StackSizes;
use crate::win::error::WinError;

#[cfg(kani)]
mod proofs;

/// ヘッダの SizeOfStackReserve が 0 のときの予約の大きさ。確定の大きさが予約に届くときの切り上げの単位でもある。
const MEBIBYTE: u32 = 0x10_0000;

/// 利用者の範囲で場所を探す最も大きい予約。これを超えると、範囲の終わり (0x7FFF_0000) までは ERROR_INVALID_ADDRESS、その先は ERROR_INVALID_PARAMETER。
const LARGEST: u32 = 0x7FFE_0000;
/// 利用者の範囲の終わり。
const USER_END: u32 = 0x7FFF_0000;

/// CreateThread の STACK_SIZE_PARAM_IS_A_RESERVATION。
const RESERVATION: u32 = 0x1_0000;

/// 頼まれたスタックの大きさ。0 は実行ファイルのヘッダの値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Asked {
    /// 初めに確定する大きさ。
    Commit(u32),
    /// 予約の大きさ。
    Reserve(u32),
}

impl Asked {
    /// CreateThread の大きさの引数 `size` を、作成のフラグ `flags` で読む。
    ///
    /// # 契約
    /// - 後: STACK_SIZE_PARAM_IS_A_RESERVATION があれば予約の大きさ、無ければ確定の大きさ @kani(stack_asked) @test(sake::guests threadflags::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 引数はどの値でも (ビットを見るだけ)
    #[flux_rs::spec(fn(u32, u32) -> Self)]
    pub(in crate::win) const fn of(size: u32, flags: u32) -> Asked {
        if flags & RESERVATION == 0 { Asked::Commit(size) } else { Asked::Reserve(size) }
    }
}

/// ヘッダの大きさ `image` の実行ファイルで `asked` を頼んだスレッドの、スタックの予約の大きさ。
///
/// Windows 実機 (808、guest/threadflags.golden・guest/threadstack.golden): 確定の大きさが予約の大きさに届けば、確定の大きさを 1 MiB の倍数へ
/// 切り上げたもの、届かなければ予約の大きさを確保の粒度 (64 KiB) へ切り上げたもの。
///
/// # 契約
/// - 拒む: 大きさが 0x7FFE_0000 を超えて 0x7FFF_0000 までなら ERROR_INVALID_ADDRESS、それも超えるか 32 ビットで表せなければ ERROR_INVALID_PARAMETER
/// - 後: 上の大きさ @kani(stack_reservation) @test(sake::guests threadflags::the_default_host_matches_windows) @test(sake::guests threadstack::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (入らないものは断る)
#[flux_rs::spec(fn(StackSizes, Asked) -> Result<PageLen, WinError>)]
pub(in crate::win) const fn reservation(image: StackSizes, asked: Asked) -> Result<PageLen, WinError> {
    let (reserve, commit) = match asked {
        Asked::Commit(0) | Asked::Reserve(0) => (image.reserve, image.commit),
        Asked::Commit(size) => (image.reserve, size),
        Asked::Reserve(size) => (size, image.commit),
    };
    let reserve = if reserve == 0 { MEBIBYTE } else { reserve };
    let whole = if commit < reserve { Some(reserve) } else { align_up(commit, MEBIBYTE) };
    let Some(whole) = whole else { return Err(WinError::INVALID_PARAMETER) };
    match PageLen::granules(whole) {
        Some(len) if len.get() <= LARGEST => Ok(len),
        Some(len) if len.get() <= USER_END => Err(WinError::INVALID_ADDRESS),
        Some(_) | None => Err(WinError::INVALID_PARAMETER),
    }
}
