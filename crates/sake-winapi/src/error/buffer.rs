//! 触れられなかったバッファのエラーと、同じ番号の別の場面のエラー。

use super::{Side, WinError};

impl WinError {
    /// ERROR_NOACCESS。ゲストのバッファに触れられなかった関数は見張りのページで別の値になるので、この値を
    /// 直に使えるのはこの模様だけ (触れられなかったバッファは [`WinError::of_buffer`]、それ以外の場面は
    /// 名前の付いた値)
    pub(super) const NOACCESS: WinError = WinError(998);
    /// 負の大きさを渡した GetClipboardFormatNameW の ERROR_NOACCESS (guest/appask.golden の count)。
    pub const NEGATIVE_NAME_ROOM: WinError = WinError::NOACCESS;
    /// 奇数の番地の理由の文字列を断る SetWaitableTimerEx の ERROR_NOACCESS (guest/timerapc.golden の reason simple odd)。
    /// 番地に触れる前に揃えで断る。
    pub const MISALIGNED_REASON: WinError = WinError::NOACCESS;
    /// 閉じた検索のハンドルをもう一度 FindClose したときの ERROR_NOACCESS (guest/findfile.golden)。
    /// バッファに触れられなかったのではない。
    pub const CLOSED_FIND: WinError = WinError::NOACCESS;
    /// 読めない番地を渡した CredFree の ERROR_NOACCESS (guest/rawptr.golden の CredFree.buffer)。
    pub const FREED_UNREADABLE: WinError = WinError::NOACCESS;
    /// 書けないページから始まる WriteProcessMemory の ERROR_NOACCESS (guest/othermem.golden の first protection)。
    /// 触れずに権限を見て断るので、見張りのページでも別の値にならない。
    pub const UNWRITABLE_PAGE: WinError = WinError::NOACCESS;
    /// NULL の出力先に書けなかった SystemParametersInfoA の ERROR_NOACCESS (guest/spi.golden の null)。番地 0 は
    /// 見張りのページにならない。
    pub const NULL_OUTPUT: WinError = WinError::NOACCESS;
    /// 負の大きさの GetKeyNameText と、数が 0 で入れ物のある GetKeyboardLayoutList の ERROR_NOACCESS (guest/keynames.golden)。
    /// 番地に触れる前に大きさで断るので、見張りのページにならない。
    pub const KEYBOARD_ROOM: WinError = WinError::NOACCESS;
    /// 負の数の CopyAcceleratorTableA・W の ERROR_NOACCESS (guest/accelmake.golden の copy.minus)。番地に触れる前に数で断る。
    pub const NEGATIVE_ACCEL_COUNT: WinError = WinError::NOACCESS;
    /// 大きさ 0 の出力先を持つペンの GetObjectA・W の ERROR_NOACCESS (guest/objectw.golden の pen)。番地に触れる前に
    /// 大きさで断るので、見張りのページにならない。
    pub const EMPTY_PEN_ROOM: WinError = WinError::NOACCESS;
    /// 始まった読み込みの STATUS_ACCESS_VIOLATION を最後のエラーにした ERROR_NOACCESS。始める前に確かめた受け取り先が、
    /// 読んでいる間に書けなくなったとき。
    pub const BUFFER_LOST: WinError = WinError::NOACCESS;
    /// STATUS_GUARD_PAGE_VIOLATION をそのまま最後のエラーにした値 (カーネルが受け取り先を確かめて見張りに
    /// 触れた関数。guest/guard.golden の api_out.error)
    pub(super) const GUARD_PAGE_VIOLATION: WinError = WinError(0x8000_0001);

    /// ERROR_INVALID_USER_BUFFER (カーネルが中身を読めなかったバッファ)
    pub(super) const INVALID_USER_BUFFER: WinError = WinError(1784);
    /// wtsapi32 が NULL の出力先を拒む値 (guest/wtsquery.golden。メモリに触れて失敗したのではない)
    pub const WTS_NULL_OUT: WinError = WinError::INVALID_USER_BUFFER;
    /// CryptStringToBinaryW が CRYPT_STRING_ANY の文字列をバイトのまま写すのを断る値 (メモリに触れて失敗したのではない。
    /// guest/cryptdec.golden)。番地に触れられなかった関数は [`WinError::of_buffer`] を使う
    pub const RAW_WIDE_REFUSED: WinError = WinError::INVALID_USER_BUFFER;

    /// ゲストのバッファに触れられなかった関数の最後のエラー。向き `side` で値が違う (guest/lfile.golden の lread.untouchable と
    /// writefile) ので、呼び手は必ず向きを言う。
    ///
    /// # 契約
    /// - 後: カーネルが読む渡し元なら INVALID_USER_BUFFER。書く受け取り先と、例外を自分で受ける関数の番地なら、見張りに触れたら GUARD_PAGE_VIOLATION、他は NOACCESS @test(sake::guests guard::the_default_host_matches_windows) @test(sake::guests vquery::the_default_host_matches_windows) @test(sake::guests lfile::the_default_host_matches_windows) @test(sake::guests filelock::the_default_host_matches_windows)
    #[must_use]
    pub const fn of_buffer(fault: sake_isa::MemFault, side: Side) -> WinError {
        match (fault.cause, side) {
            (sake_isa::Cause::Guard, Side::Out | Side::Caught) => WinError::GUARD_PAGE_VIOLATION,
            (sake_isa::Cause::NotPresent | sake_isa::Cause::Protection, Side::Out | Side::Caught) => WinError::NOACCESS,
            (sake_isa::Cause::Guard | sake_isa::Cause::NotPresent | sake_isa::Cause::Protection, Side::In) => WinError::INVALID_USER_BUFFER,
        }
    }
}
