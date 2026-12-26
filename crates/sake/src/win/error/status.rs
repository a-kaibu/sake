//! NTSTATUS と Win32 のエラーの対応。ntdll の関数は最後のエラーでなく NTSTATUS を返す。
//! エラーの定数のうち外へ出さないもの (NOACCESS など) を対にするので、[`WinError`] の子モジュール。

use super::WinError;

/// 成功。
pub(in crate::win) const SUCCESS: u32 = 0;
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
    (0xC000_0094, WinError::ARITHMETIC_OVERFLOW),
];

/// エラー `error` の NTSTATUS。
///
/// # 契約
/// - 拒む: 対応の無いエラーは `None`
/// - 後: [`dos_error`] で元のエラーに戻る NTSTATUS @test(every_listed_status_goes_back)
#[must_use]
pub(in crate::win) fn status_of(error: WinError) -> Option<u32> {
    TABLE.iter().find(|(_, known)| *known == error).map(|(status, _)| *status)
}

/// NTSTATUS の利用者の番号の印。
const CUSTOMER: u32 = 1 << 29;

/// NTSTATUS `status` の Win32 のエラー (`RtlNtStatusToDosError`)。
///
/// # 契約
/// - 拒む: 表に無い NTSTATUS は `None`
/// - 後: 成功は 0、利用者の番号はそのまま、他は表のエラー @test(every_listed_status_goes_back) @test(sake::guests ntio::the_default_host_matches_windows)
#[must_use]
pub fn dos_error(status: u32) -> Option<WinError> {
    if status == SUCCESS {
        return Some(WinError::SUCCESS);
    }
    // 利用者の番号 (ビット 29) の NTSTATUS は、番号のまま返る (guest/enumres.golden の raising-proc)。
    if status & CUSTOMER != 0 {
        return Some(WinError(status));
    }
    TABLE.iter().find(|(known, _)| *known == status).map(|(_, error)| *error)
}

#[cfg(test)]
mod tests {
    use super::{TABLE, dos_error, status_of};

    #[test]
    fn every_listed_status_goes_back() {
        for (status, error) in TABLE {
            assert_eq!(dos_error(status), Some(error));
            assert_eq!(status_of(error).and_then(dos_error), Some(error));
        }
    }
}
