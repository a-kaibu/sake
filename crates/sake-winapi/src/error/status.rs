//! NTSTATUS と Win32 のエラーの対応。ntdll の関数は最後のエラーでなく NTSTATUS を返す。
//! エラーの定数のうち外へ出さないもの (NOACCESS など) を対にするので、[`WinError`] の子モジュール。

use super::WinError;

/// 成功。
pub const SUCCESS: u32 = 0;
/// 失敗と、その NTSTATUS を RtlNtStatusToDosError が写すエラー。行の一つ目の NTSTATUS が、そのエラーの NTSTATUS (guest/ntio.golden)。
const TABLE: [(u32, WinError); 9] = [
    (0xC000_0008, WinError::INVALID_HANDLE),
    (0xC000_0022, WinError::ACCESS_DENIED),
    (0xC000_0005, WinError::NOACCESS),
    (0xC000_00E8, WinError::INVALID_USER_BUFFER),
    (0xC000_000D, WinError::INVALID_PARAMETER),
    (0xC000_0054, WinError::LOCK_VIOLATION),
    (0xC000_009A, WinError::NO_SYSTEM_RESOURCES),
    (0xC000_0011, WinError::HANDLE_EOF),
    (0xC000_0094, WinError::INTEGER_DIVIDE),
];

/// `RtlNtStatusToDosError` だけが写す NTSTATUS と、そのエラーの番号 (guest/lsaname.golden の LsaNtStatusToWinError)。同じエラーを
/// 複数の NTSTATUS が指すので、[`status_of`] の表とは分ける。
const MAPPED: [(u32, u32); 10] = [
    (0x0000_0103, 997),
    (0x0000_0105, 234),
    (0x8000_0005, 234),
    (0xC000_0001, 31),
    (0xC000_0023, 122),
    (0xC000_0034, 2),
    (0xC000_005F, 1312),
    (0xC000_0060, 1313),
    (0xC000_0061, 1314),
    (0xC000_0073, 1332),
];

/// エラー `error` の NTSTATUS。
///
/// # 契約
/// - 拒む: 対応の無いエラーは `None`
/// - 後: [`dos_error`] で元のエラーに戻る NTSTATUS @test(every_listed_status_goes_back)
#[must_use]
pub fn status_of(error: WinError) -> Option<u32> {
    TABLE.iter().find(|(_, known)| *known == error).map(|(status, _)| *status)
}

/// NTSTATUS の利用者の番号の印。
const CUSTOMER: u32 = 1 << 29;

/// NTSTATUS `status` の Win32 のエラー (`RtlNtStatusToDosError`)。
///
/// # 契約
/// - 拒む: 表に無い NTSTATUS は `None`
/// - 後: 成功は 0、利用者の番号はそのまま、他は表のエラー @test(every_listed_status_goes_back) @test(sake::guests lsaname::the_default_host_matches_windows) @test(sake::guests ntio::the_default_host_matches_windows)
#[must_use]
pub fn dos_error(status: u32) -> Option<WinError> {
    if status == SUCCESS {
        return Some(WinError::SUCCESS);
    }
    // 利用者の番号 (ビット 29) の NTSTATUS は、番号のまま返る (guest/enumres.golden の raising-proc)。
    if status & CUSTOMER != 0 {
        return Some(WinError(status));
    }
    let listed = TABLE.iter().find(|(known, _)| *known == status).map(|(_, error)| *error);
    listed.or_else(|| MAPPED.iter().find(|(known, _)| *known == status).map(|&(_, error)| WinError(error)))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{CUSTOMER, TABLE, dos_error, status_of};

    #[test]
    fn every_listed_status_goes_back() {
        for (status, error) in TABLE {
            assert_eq!(dos_error(status), Some(error));
            assert_eq!(status_of(error).and_then(dos_error), Some(error));
        }
    }

    proptest! {
        /// 利用者の決めた状態の値はそのまま最後のエラーになり、測っていない値は答えない。
        #[test]
        fn a_customer_status_is_its_own_error(status in any::<u32>()) {
            prop_assert_eq!(dos_error(status | CUSTOMER).map(super::WinError::number), Some(status | CUSTOMER));
            let plain = status & !CUSTOMER;
            prop_assert_eq!(dos_error(plain).is_some(), plain == 0 || TABLE.iter().any(|(known, _)| *known == plain));
            prop_assert!(dos_error(plain).is_none_or(|error| plain == 0 || status_of(error).and_then(dos_error) == Some(error)));
        }
    }
}
