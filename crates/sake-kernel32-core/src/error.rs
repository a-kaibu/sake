//! Win32 のエラーコードと、例外・待機の番号。

pub mod status;

use sake_save::Save;

/// カーネルがゲストのバッファをどちらへ使ったか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// カーネルが書く受け取り先 (ReadFile・VirtualQuery)。
    Out,
    /// カーネルが読む渡し元 (WriteFile)。
    In,
    /// カーネルを呼ばずに自分で触れて、例外を最後のエラーに変える関数の番地 (AddAtomA の名前・GetAtomNameW の入れ物、
    /// guest/rawptr.golden)。
    Caught,
}

/// Win32 のエラーコード (`GetLastError` の値)。
///
/// 数から作るのは [`WinError::code`] だけで、ERROR_NOACCESS・ERROR_INVALID_USER_BUFFER・STATUS_GUARD_PAGE_VIOLATION は
/// コンパイルできない: 触れられなかったバッファの値は、向きと、見張りのページかどうかで変わる ([`WinError::of_buffer`]、guest/guard.golden の
/// api_out.error)。
///
/// ```
/// use sake_kernel32_core::error::WinError;
/// assert_eq!(WinError::code::<87>(), WinError::INVALID_PARAMETER);
/// ```
///
/// ```compile_fail,E0080
/// let _ = sake_kernel32_core::error::WinError::code::<998>();
/// ```
///
/// ```compile_fail,E0080
/// let _ = sake_kernel32_core::error::WinError::code::<1784>();
/// ```
///
/// ```compile_fail,E0080
/// let _ = sake_kernel32_core::error::WinError::code::<0x8000_0001>();
/// ```
///
/// ```compile_fail,E0423
/// let _ = sake_kernel32_core::error::WinError(998);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct WinError(u32);

impl WinError {
    /// 番号 `CODE` のエラー。
    ///
    /// # 契約
    /// - 後: 番号が `CODE`。ERROR_NOACCESS・ERROR_INVALID_USER_BUFFER・STATUS_GUARD_PAGE_VIOLATION はコンパイルできない @test(codes_keep_their_number)
    #[must_use]
    pub const fn code<const CODE: u32>() -> WinError {
        const { assert!(CODE != WinError::NOACCESS.0 && CODE != WinError::INVALID_USER_BUFFER.0 && CODE != WinError::GUARD_PAGE_VIOLATION.0) };
        WinError(CODE)
    }

    /// 任意の番号 (証明が全ての番号を渡すときだけ)。
    #[cfg(kani)]
    pub const fn any(code: u32) -> WinError {
        WinError(code)
    }

    /// 番号 (`GetLastError` がゲストへ返す値)。
    ///
    /// # 契約
    /// - 後: 作ったときの番号 @test(codes_keep_their_number)
    #[must_use]
    pub const fn number(self) -> u32 {
        self.0
    }

    /// ERROR_SUCCESS
    pub const SUCCESS: WinError = WinError(0);
    /// ERROR_INVALID_HOOK_HANDLE (guest/hookown.golden)。
    pub const INVALID_HOOK_HANDLE: WinError = WinError(1404);
    /// ERROR_INVALID_HOOK_FILTER (guest/hookown.golden)。
    pub const INVALID_HOOK_FILTER: WinError = WinError(1426);
    /// ERROR_INVALID_FILTER_PROC (guest/hookown.golden)。
    pub const INVALID_FILTER_PROC: WinError = WinError(1427);
    /// ERROR_HOOK_NEEDS_HMOD (guest/hookown.golden)。
    pub const HOOK_NEEDS_HMOD: WinError = WinError(1428);
    /// ERROR_SXS_KEY_NOT_FOUND (user32.dll を完全な名前で初めて読み込む、guest/loadfull.golden)
    pub const SXS_KEY_NOT_FOUND: WinError = WinError(14007);
    /// HRESULT_FROM_WIN32 (ERROR_NOT_FOUND) (テーマに無いクラスの OpenThemeData、guest/themebtn.ja-golden)
    pub const THEME_CLASS_NOT_FOUND: WinError = WinError(0x8007_0490);
    /// ERROR_SEM_NOT_FOUND (x64 の新しいスレッドの初めの最後のエラー、guest/x64locks.golden)
    pub const SEM_NOT_FOUND: WinError = WinError(187);
    /// ERROR_FILE_NOT_FOUND
    pub const FILE_NOT_FOUND: WinError = WinError(2);
    /// ERROR_PATH_NOT_FOUND
    pub const PATH_NOT_FOUND: WinError = WinError(3);
    /// ERROR_ACCESS_DENIED
    pub const ACCESS_DENIED: WinError = WinError(5);
    /// ERROR_INVALID_HANDLE
    pub const INVALID_HANDLE: WinError = WinError(6);
    /// ERROR_NO_SCROLLBARS (範囲の無いウィンドウの SetScrollInfo・GetScrollInfo、guest/scrollbars.golden)
    pub const NO_SCROLLBARS: WinError = WinError(1447);
    /// ERROR_INVALID_FUNCTION (標準のパレットを SelectObject で選ぶ)。
    pub const INVALID_FUNCTION: WinError = WinError(1);
    /// ERROR_NOT_ENOUGH_MEMORY
    pub const NOT_ENOUGH_MEMORY: WinError = WinError(8);
    /// ERROR_NO_MORE_FILES (FindNextFileA の終わり)
    pub const NO_MORE_FILES: WinError = WinError(18);
    /// ERROR_DIR_NOT_ROOT (根でないディレクトリの GetVolumeInformationA、guest/volinfo.golden)
    pub const DIR_NOT_ROOT: WinError = WinError(144);
    /// ERROR_BAD_LENGTH
    pub const BAD_LENGTH: WinError = WinError(24);
    /// ERROR_WRITE_PROTECT (読み取り専用などのファイルの BeginUpdateResource、guest/upres.golden)
    pub const WRITE_PROTECT: WinError = WinError(19);
    /// ERROR_OPEN_FAILED (書き直すときに開けないファイルの EndUpdateResource、guest/upres.golden)
    pub const OPEN_FAILED: WinError = WinError(110);
    /// ERROR_INTERNAL_ERROR (無い資源を消した後の EndUpdateResource、guest/upres.golden)
    pub const INTERNAL_ERROR: WinError = WinError(1359);
    /// ERROR_READ_FAULT (書き直すときに PE でなくなっていたファイルの EndUpdateResource、guest/upres.golden)
    pub const READ_FAULT: WinError = WinError(30);
    /// ERROR_SHARING_VIOLATION
    pub const SHARING_VIOLATION: WinError = WinError(32);
    /// ERROR_LOCK_VIOLATION (他が錠を掛けた範囲、guest/filelock.golden)
    pub const LOCK_VIOLATION: WinError = WinError(33);
    /// ERROR_REQUEST_ABORTED (進みの手続きか取り消しの印で止めた写し、guest/copyex.golden)
    pub const REQUEST_ABORTED: WinError = WinError(1235);
    /// ERROR_NOT_LOCKED (掛けていない範囲の錠を外す、guest/filelock.golden)
    pub const NOT_LOCKED: WinError = WinError(158);
    /// ERROR_INVALID_LOCK_RANGE (64 ビットをあふれる範囲、guest/filelock.golden)
    pub const INVALID_LOCK_RANGE: WinError = WinError(307);
    /// ERROR_FILE_EXISTS
    pub const FILE_EXISTS: WinError = WinError(80);
    /// ERROR_PROCESS_MODE_ALREADY_BACKGROUND (背景の処理の最中の始まり、guest/procthr.golden)
    pub const PROCESS_MODE_ALREADY_BACKGROUND: WinError = WinError(402);
    /// ERROR_PROCESS_MODE_NOT_BACKGROUND (背景の処理の最中でない終わり、guest/procthr.golden)
    pub const PROCESS_MODE_NOT_BACKGROUND: WinError = WinError(403);
    /// ERROR_INVALID_PARAMETER
    pub const INVALID_PARAMETER: WinError = WinError(87);
    /// ERROR_INVALID_SID
    pub const INVALID_SID: WinError = WinError(1337);
    /// ERROR_OLD_WIN_VERSION
    pub const OLD_WIN_VERSION: WinError = WinError(1150);
    /// ERROR_BAD_ARGUMENTS
    pub const BAD_ARGUMENTS: WinError = WinError(160);
    /// ERROR_CAN_NOT_COMPLETE (GetOutlineTextMetricsA の文字列が入らない)
    pub const CAN_NOT_COMPLETE: WinError = WinError(1003);
    /// ERROR_GEN_FAILURE
    pub const GEN_FAILURE: WinError = WinError(31);
    /// ERROR_SIGNAL_REFUSED
    pub const SIGNAL_REFUSED: WinError = WinError(156);
    /// ERROR_INSUFFICIENT_BUFFER
    pub const INSUFFICIENT_BUFFER: WinError = WinError(122);
    /// ERROR_CALL_NOT_IMPLEMENTED
    pub const CALL_NOT_IMPLEMENTED: WinError = WinError(120);
    /// ERROR_BAD_PATHNAME
    pub const BAD_PATHNAME: WinError = WinError(161);
    /// ERROR_PRIVILEGE_NOT_HELD
    pub const PRIVILEGE_NOT_HELD: WinError = WinError(1314);
    /// ERROR_INVALID_NAME
    pub const INVALID_NAME: WinError = WinError(123);
    /// ERROR_MOD_NOT_FOUND
    pub const MOD_NOT_FOUND: WinError = WinError(126);
    /// ERROR_BAD_EXE_FORMAT
    pub const BAD_EXE_FORMAT: WinError = WinError(193);
    /// ERROR_DLL_INIT_FAILED
    pub const DLL_INIT_FAILED: WinError = WinError(1114);
    /// ERROR_NEGATIVE_SEEK
    pub const NEGATIVE_SEEK: WinError = WinError(131);
    /// ERROR_DIR_NOT_EMPTY
    pub const DIR_NOT_EMPTY: WinError = WinError(145);
    /// ERROR_ALREADY_EXISTS
    pub const ALREADY_EXISTS: WinError = WinError(183);
    /// ERROR_BUFFER_OVERFLOW (GetComputerNameW の足りない入れ物、guest/wideenv.golden の computer.short)
    pub const BUFFER_OVERFLOW: WinError = WinError(111);
    /// ERROR_ENVVAR_NOT_FOUND
    pub const ENVVAR_NOT_FOUND: WinError = WinError(203);
    /// ERROR_FILENAME_EXCED_RANGE (畳む前の長さが MAX_PATH に収まらない名前、guest/fullname.golden。PathCanonicalize の収まらない道筋、guest/pathjoin.golden)
    pub const FILENAME_EXCED_RANGE: WinError = WinError(206);
    /// NTE_BAD_LEN (大きさ 0 の最後の塊の CryptDecrypt、guest/cryptrc4.golden)
    pub const BAD_LEN: WinError = WinError(0x8009_0004);
    /// NTE_BAD_ALGID (鍵のアルゴリズムでない番号、guest/cryptrc4.golden)
    pub const BAD_ALGID: WinError = WinError(0x8009_0008);
    /// NTE_BAD_TYPE (知らない鍵の項目、guest/cryptrc4.golden)
    pub const BAD_TYPE: WinError = WinError(0x8009_000A);
    /// NTE_BAD_KEY (AT_KEYEXCHANGE と AT_SIGNATURE でない鍵の番号の CryptGetUserKey、guest/cryptgen.golden)
    pub const BAD_KEY: WinError = WinError(0x8009_0003);
    /// NTE_NO_KEY (鍵の無い CryptGetUserKey、guest/cryptgen.golden)
    pub const NO_KEY: WinError = WinError(0x8009_000D);
    /// NTE_BAD_KEYSET (鍵の無い CryptSignHash、guest/cryptgen.golden)
    pub const BAD_KEYSET: WinError = WinError(0x8009_0016);
    /// NTE_SILENT_CONTEXT (確認の画面の無い提供者の CRYPT_USER_PROTECTED、guest/cryptgen.golden)
    pub const SILENT_CONTEXT: WinError = WinError(0x8009_0022);
    /// NTE_BAD_DATA (知らない ALG_ID の鍵の並び、guest/cryptrsa.golden)
    pub const BAD_DATA: WinError = WinError(0x8009_0005);
    /// NTE_BAD_SIGNATURE (合わない署名、guest/cryptrsa.golden)
    pub const BAD_SIGNATURE: WinError = WinError(0x8009_0006);
    /// CRYPT_E_NO_MATCH (guest/sigquery.golden)
    pub const CRYPT_NO_MATCH: WinError = WinError(0x8009_2009);
    /// CRYPT_E_INVALID_INDEX (guest/sigmsg.golden)
    /// CRYPT_E_NOT_FOUND (guest/sigcert.golden)
    pub const CRYPT_NOT_FOUND: WinError = WinError(0x8009_2004);
    /// CRYPT_E_FILE_ERROR (guest/wintrust.golden)
    pub const CRYPT_FILE_ERROR: WinError = WinError(0x8009_2003);
    /// TRUST_E_NOSIGNATURE (guest/wintrust.golden)
    pub const TRUST_NOSIGNATURE: WinError = WinError(0x800B_0100);
    /// TRUST_E_SUBJECT_FORM_UNKNOWN (guest/wintrust.golden)
    pub const TRUST_SUBJECT_FORM_UNKNOWN: WinError = WinError(0x800B_0003);
    /// TRUST_E_BAD_DIGEST (guest/wintrust.golden)
    pub const TRUST_BAD_DIGEST: WinError = WinError(0x8009_6010);
    /// TRUST_E_CERT_SIGNATURE (guest/wintrust.golden)
    pub const TRUST_CERT_SIGNATURE: WinError = WinError(0x8009_6004);
    /// CERT_E_UNTRUSTEDROOT (guest/wintrust.golden)
    pub const CERT_UNTRUSTEDROOT: WinError = WinError(0x800B_0109);
    /// CRYPT_E_INVALID_INDEX (guest/sigmsg.golden)
    pub const CRYPT_INVALID_INDEX: WinError = WinError(0x8009_1008);
    /// CRYPT_E_INVALID_MSG_TYPE (guest/sigmsg.golden)
    pub const CRYPT_INVALID_MSG_TYPE: WinError = WinError(0x8009_1004);
    /// NTE_BAD_VER (知らない版の鍵の並び、guest/cryptrsa.golden)
    pub const BAD_VER: WinError = WinError(0x8009_0007);
    /// NTE_BAD_KEY_STATE (公開鍵の秘密の並びの書き出し、guest/cryptrsa.golden)
    pub const BAD_KEY_STATE: WinError = WinError(0x8009_000B);
    /// NTE_NOT_FOUND (公開鍵の塩、guest/cryptrsa.golden)
    pub const NTE_NOT_FOUND: WinError = WinError(0x8009_0011);
    /// NTE_BAD_HASH_STATE (値を取り出したハッシュにデータを足す)
    pub const BAD_HASH_STATE: WinError = WinError(0x8009_000C);
    /// NTE_BAD_FLAGS (提供者を取る・解放する知らない旗、guest/cryptw.golden)
    pub const BAD_FLAGS: WinError = WinError(0x8009_0009);
    /// NTE_BAD_PROV_TYPE (範囲の外の提供者の種類、guest/cryptw.golden)
    pub const BAD_PROV_TYPE: WinError = WinError(0x8009_0014);
    /// NTE_PROV_TYPE_NOT_DEF (既定の提供者の無い種類、guest/cryptw.golden)
    pub const PROV_TYPE_NOT_DEF: WinError = WinError(0x8009_0017);
    /// NTE_KEYSET_NOT_DEF (機械に無い提供者の名前、guest/cryptw.golden)
    pub const KEYSET_NOT_DEF: WinError = WinError(0x8009_0019);
    /// ERROR_MORE_DATA
    pub const MORE_DATA: WinError = WinError(234);
    /// ERROR_NO_WORK_DONE (空になった文の FormatMessageW、guest/fmtinsert.golden の empty)
    pub const NO_WORK_DONE: WinError = WinError(235);
    /// ERROR_CANNOT_COPY (GetUserDefaultLocaleName の足りない入れ物、guest/lcdump.golden の user_name.short)
    pub const CANNOT_COPY: WinError = WinError(266);
    /// ERROR_DIRECTORY
    pub const DIRECTORY: WinError = WinError(267);
    /// ERROR_PARTIAL_COPY (途中までしか写せない ReadProcessMemory・WriteProcessMemory、guest/othermem.golden)
    pub const PARTIAL_COPY: WinError = WinError(299);
    /// ERROR_NOT_OWNER
    pub const NOT_OWNER: WinError = WinError(288);
    /// ERROR_MR_MID_NOT_FOUND
    pub const MR_MID_NOT_FOUND: WinError = WinError(317);
    /// ERROR_MUI_FILE_NOT_FOUND
    pub const MUI_FILE_NOT_FOUND: WinError = WinError(15100);
    /// ERROR_MUI_FILE_NOT_LOADED
    pub const MUI_FILE_NOT_LOADED: WinError = WinError(15105);
    /// ERROR_INVALID_ADDRESS
    pub const INVALID_ADDRESS: WinError = WinError(487);
    /// ERROR_HANDLE_EOF (位置を渡す読み込みがファイルの終わりから始まる、guest/asyncio.golden の read.end)
    pub const HANDLE_EOF: WinError = WinError(38);
    /// WAIT_TIMEOUT を最後のエラーにする関数の時間切れ (guest/iocp.golden の empty.zero)
    pub const TIMED_OUT: WinError = WinError(258);
    /// WAIT_IO_COMPLETION を最後のエラーにする関数が、積まれた手続きを呼んで解けた (guest/apcwait.golden の port)
    pub const IO_COMPLETION: WinError = WinError(192);
    /// ERROR_ABANDONED_WAIT_0 (待つ間に完了ポートが閉じた、guest/iocp.golden の closed)
    pub const ABANDONED_WAIT: WinError = WinError(735);
    /// ERROR_NOT_SUPPORTED
    pub const NOT_SUPPORTED: WinError = WinError(50);
    /// ERROR_IO_PENDING
    pub const IO_PENDING: WinError = WinError(997);
    /// ERROR_NOT_FOUND (取り消す読み書きが無い、guest/asyncio.golden の cancel.none)
    pub const NOT_FOUND: WinError = WinError(1168);
    /// ERROR_OPERATION_ABORTED
    pub const OPERATION_ABORTED: WinError = WinError(995);
    /// ERROR_NOACCESS。ゲストのバッファに触れられなかった関数は見張りのページで別の値になるので、この値を
    /// 直に使えるのはこの模様だけ (触れられなかったバッファは [`WinError::of_buffer`]、それ以外の場面は
    /// 名前の付いた値)
    const NOACCESS: WinError = WinError(998);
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
    const GUARD_PAGE_VIOLATION: WinError = WinError(0x8000_0001);

    /// ERROR_INVALID_USER_BUFFER (カーネルが中身を読めなかったバッファ)
    const INVALID_USER_BUFFER: WinError = WinError(1784);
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
    pub const fn of_buffer(fault: sake_cpu::exec::MemFault, side: Side) -> WinError {
        match (fault.cause, side) {
            (sake_cpu::exec::Cause::Guard, Side::Out | Side::Caught) => WinError::GUARD_PAGE_VIOLATION,
            (sake_cpu::exec::Cause::NotPresent | sake_cpu::exec::Cause::Protection, Side::Out | Side::Caught) => WinError::NOACCESS,
            (sake_cpu::exec::Cause::Guard | sake_cpu::exec::Cause::NotPresent | sake_cpu::exec::Cause::Protection, Side::In) => WinError::INVALID_USER_BUFFER,
        }
    }
    /// ERROR_NOT_A_REPARSE_POINT
    pub const NOT_A_REPARSE_POINT: WinError = WinError(4390);
    /// ERROR_INVALID_DATA
    pub const INVALID_DATA: WinError = WinError(13);
    /// ERROR_FILE_INVALID (空のファイルの LoadCursorFromFileA、guest/curfile.golden の empty)
    pub const FILE_INVALID: WinError = WinError(1006);
    /// ERROR_NO_IMPERSONATION_TOKEN
    pub const NO_IMPERSONATION_TOKEN: WinError = WinError(1309);
    /// ERROR_GENERIC_NOT_MAPPED
    pub const GENERIC_NOT_MAPPED: WinError = WinError(1360);
    /// ERROR_UNKNOWN_REVISION
    pub const UNKNOWN_REVISION: WinError = WinError(1305);
    /// ERROR_REVISION_MISMATCH
    pub const REVISION_MISMATCH: WinError = WinError(1306);
    /// ERROR_INVALID_ACL
    pub const INVALID_ACL: WinError = WinError(1336);
    /// ERROR_INVALID_SECURITY_DESCR
    pub const INVALID_SECURITY_DESCR: WinError = WinError(1338);
    /// ERROR_ALLOTTED_SPACE_EXCEEDED
    pub const ALLOTTED_SPACE_EXCEEDED: WinError = WinError(1344);
    /// ERROR_INVALID_FLAGS
    pub const INVALID_FLAGS: WinError = WinError(1004);
    /// ERROR_WORKING_SET_QUOTA (留められる数を超える VirtualLock、guest/othermem.golden の lock limit)
    pub const WORKING_SET_QUOTA: WinError = WinError(1453);
    /// ERROR_DC_NOT_FOUND (消した表示の装置の DC の ReleaseDC、guest/createdc.golden の lower.release_after_delete)
    pub const DC_NOT_FOUND: WinError = WinError(1425);
    /// ERROR_NO_UNICODE_TRANSLATION
    pub const NO_UNICODE_TRANSLATION: WinError = WinError(1113);
    /// ERROR_TOO_MANY_POSTS
    pub const TOO_MANY_POSTS: WinError = WinError(298);
    /// ERROR_INVALID_MESSAGE
    pub const INVALID_MESSAGE: WinError = WinError(1002);
    /// ERROR_MESSAGE_SYNC_ONLY
    pub const MESSAGE_SYNC_ONLY: WinError = WinError(1159);
    /// ERROR_INVALID_MONITOR_HANDLE
    pub const INVALID_MONITOR_HANDLE: WinError = WinError(1461);
    /// ERROR_HOTKEY_ALREADY_REGISTERED
    pub const HOTKEY_ALREADY_REGISTERED: WinError = WinError(1409);
    /// ERROR_HOTKEY_NOT_REGISTERED
    pub const HOTKEY_NOT_REGISTERED: WinError = WinError(1419);
    /// ERROR_INVALID_WINDOW_HANDLE
    pub const INVALID_WINDOW_HANDLE: WinError = WinError(1400);
    /// ERROR_INVALID_DWP_HANDLE
    pub const INVALID_DWP_HANDLE: WinError = WinError(1405);
    /// ERROR_HWNDS_HAVE_DIFF_PARENT
    pub const HWNDS_HAVE_DIFF_PARENT: WinError = WinError(1441);
    /// ERROR_INVALID_SCROLLBAR_RANGE
    pub const INVALID_SCROLLBAR_RANGE: WinError = WinError(1448);
    /// ERROR_INVALID_MENU_HANDLE
    pub const INVALID_MENU_HANDLE: WinError = WinError(1401);
    /// ERROR_CHILD_WINDOW_MENU
    pub const CHILD_WINDOW_MENU: WinError = WinError(1436);
    /// ERROR_MENU_ITEM_NOT_FOUND
    pub const MENU_ITEM_NOT_FOUND: WinError = WinError(1456);
    /// ERROR_INVALID_CURSOR_HANDLE
    pub const INVALID_CURSOR_HANDLE: WinError = WinError(1402);
    /// ERROR_ALREADY_FIBER
    pub const ALREADY_FIBER: WinError = WinError(1280);
    /// ERROR_ALREADY_THREAD
    pub const ALREADY_THREAD: WinError = WinError(1281);
    /// ERROR_INVALID_ACCEL_HANDLE
    pub const INVALID_ACCEL_HANDLE: WinError = WinError(1403);
    /// ERROR_CANNOT_FIND_WND_CLASS
    pub const CANNOT_FIND_WND_CLASS: WinError = WinError(1407);
    /// ERROR_CLASS_ALREADY_EXISTS
    pub const CLASS_ALREADY_EXISTS: WinError = WinError(1410);
    /// ERROR_INVALID_COMBOBOX_MESSAGE
    pub const INVALID_COMBOBOX_MESSAGE: WinError = WinError(1422);
    /// ERROR_CLASS_DOES_NOT_EXIST
    pub const CLASS_DOES_NOT_EXIST: WinError = WinError(1411);
    /// ERROR_CLASS_HAS_WINDOWS
    pub const CLASS_HAS_WINDOWS: WinError = WinError(1412);
    /// ERROR_CONTROL_ID_NOT_FOUND (その番号の子が無い。guest/dialog.golden の item.missing)。
    pub const CONTROL_ID_NOT_FOUND: WinError = WinError(1421);
    /// ERROR_INVALID_THREAD_ID (guest/queuestat.golden の thread.without)。
    pub const INVALID_THREAD_ID: WinError = WinError(1444);
    /// ERROR_INVALID_INDEX
    pub const INVALID_INDEX: WinError = WinError(1413);
    /// ERROR_INVALID_TASK_NAME: 登録の無い仕事の名前。
    pub const INVALID_TASK_NAME: WinError = WinError(1550);
    /// ERROR_INVALID_TASK_INDEX: 渡していない仕事の組の番号。
    pub const INVALID_TASK_INDEX: WinError = WinError(1551);
    /// ERROR_THREAD_ALREADY_IN_TASK: スレッドが既に仕事に入っている。
    pub const THREAD_ALREADY_IN_TASK: WinError = WinError(1552);
    /// ERROR_NO_SYSTEM_RESOURCES
    pub const NO_SYSTEM_RESOURCES: WinError = WinError(1450);
    /// ERROR_NO_TOKEN (SHGetSpecialFolderPathA が成功しても残す。guest/krkrpaths.golden)
    pub const NO_TOKEN: WinError = WinError(1008);
    /// ERROR_BAD_IMPERSONATION_LEVEL。
    pub const BAD_IMPERSONATION_LEVEL: WinError = WinError(1346);
    /// ERROR_NOT_CONNECTED (手元のドライブの道筋は網の名前を持たない)
    pub const NOT_CONNECTED: WinError = WinError(2250);
    /// STATUS_INTEGER_DIVIDE_BY_ZERO を写した答え (番号のまま。guest/ntio.golden・guest/enumres.golden の dividing-proc)。
    pub const INTEGER_DIVIDE: WinError = WinError(0xC000_0094);
    /// ERROR_RESOURCE_DATA_NOT_FOUND (資源のディレクトリが無い)。
    pub const RESOURCE_DATA_NOT_FOUND: WinError = WinError(1812);
    /// ERROR_RESOURCE_TYPE_NOT_FOUND (その種類の資源が無い)。
    pub const RESOURCE_TYPE_NOT_FOUND: WinError = WinError(1813);
    /// ERROR_RESOURCE_NAME_NOT_FOUND (その名前の資源が無い)。
    pub const RESOURCE_NAME_NOT_FOUND: WinError = WinError(1814);
    /// ERROR_RESOURCE_LANG_NOT_FOUND (その言語の資源が無い)。
    pub const RESOURCE_LANG_NOT_FOUND: WinError = WinError(1815);
    /// WSAEFAULT (guest/sockend.golden の nodelay.set_null、NULL の文字列の inet_addr。guest/netaddr.golden の null)。
    pub const WSA_FAULT: WinError = WinError(10014);
    /// WSAEINTR (10004)。
    pub const WSA_INTERRUPTED: WinError = WinError(10004);
    /// WSAEWOULDBLOCK (10035)。
    pub const WSA_WOULD_BLOCK: WinError = WinError(10035);
    /// WSAEALREADY (10037)。
    pub const WSA_ALREADY: WinError = WinError(10037);
    /// WSAECONNABORTED (10053)。
    pub const WSA_CONNECTION_ABORTED: WinError = WinError(10053);
    /// WSAECONNRESET (10054)。
    pub const WSA_CONNECTION_RESET: WinError = WinError(10054);
    /// WSAEISCONN (10056)。
    pub const WSA_IS_CONNECTED: WinError = WinError(10056);
    /// WSAESHUTDOWN (10058)。
    pub const WSA_SHUTDOWN: WinError = WinError(10058);
    /// WSANO_RECOVERY (guest/winaddr.golden の、長さや番地のある引き方)。
    pub const WSA_NO_RECOVERY: WinError = WinError(11003);
    /// WSANO_DATA。
    pub const WSA_NO_DATA: WinError = WinError(11004);
    /// WSATYPE_NOT_FOUND (guest/winaddr.golden の、無い口の名前)。
    pub const WSA_TYPE_NOT_FOUND: WinError = WinError(10109);
    /// WSAETIMEDOUT (10060。実機で返事の無い外の番地への connect、docs/measured/ws2_32.md)。
    pub const WSA_TIMED_OUT: WinError = WinError(10060);
    /// WSAECONNREFUSED (10061)。
    pub const WSA_CONNECTION_REFUSED: WinError = WinError(10061);
    /// ソケットの行き先への道が無い (guest/winoutside.golden)。
    pub const WSA_NETWORK_UNREACHABLE: WinError = WinError(10051);
    /// WSAEMSGSIZE (guest/winudp.golden の short)
    pub const WSA_MESSAGE_SIZE: WinError = WinError(10040);
    /// WSAEACCES (guest/winudp.golden の broadcast)
    pub const WSA_ACCESS: WinError = WinError(10013);
    /// WSAEINVAL (guest/sockopen.golden の unspecified)
    pub const WSA_INVALID: WinError = WinError(10022);
    /// WSAENOTSOCK (guest/sockend.golden の closed)
    pub const WSA_NOT_SOCKET: WinError = WinError(10038);
    /// WSAEPROTONOSUPPORT (guest/sockopen.golden の bad.protocol)
    pub const WSA_PROTOCOL_NOT_SUPPORTED: WinError = WinError(10043);
    /// WSAESOCKTNOSUPPORT (guest/sockopen.golden の bad.kind)
    pub const WSA_KIND_NOT_SUPPORTED: WinError = WinError(10044);
    /// WSAEAFNOSUPPORT (guest/sockopen.golden の bad.family)
    pub const WSA_FAMILY_NOT_SUPPORTED: WinError = WinError(10047);
    /// WSAEOPNOTSUPP (guest/winbind.golden の listen udp)
    pub const WSA_OPERATION_NOT_SUPPORTED: WinError = WinError(10045);
    /// WSAEADDRINUSE (guest/winbind.golden の second same)
    pub const WSA_ADDRESS_IN_USE: WinError = WinError(10048);
    /// WSAEADDRNOTAVAIL (guest/winbind.golden の not mine)
    pub const WSA_ADDRESS_NOT_AVAILABLE: WinError = WinError(10049);
    /// WSAENOTCONN (guest/sockopen.golden の peer)
    pub const WSA_NOT_CONNECTED: WinError = WinError(10057);
    /// ERROR_RESOURCE_ENUM_USER_STOP (資源の列挙を呼び戻しが止めた。ExtractIconA が番号のアイコンで列挙を止める)。
    pub const RESOURCE_ENUM_USER_STOP: WinError = WinError(15106);
    /// WSANOTINITIALISED (WSAStartup の前か、全て WSACleanup した後の WSACleanup。guest/wsastart.golden)
    pub const WSA_NOT_INITIALISED: WinError = WinError(10093);
    /// WSAHOST_NOT_FOUND (誰も答えない名前の getaddrinfo、guest/netname.golden)
    pub const WSA_HOST_NOT_FOUND: WinError = WinError(11001);
}

/// STATUS_ACCESS_VIOLATION
pub const STATUS_ACCESS_VIOLATION: u32 = 0xC000_0005;
/// STATUS_GUARD_PAGE_VIOLATION (見張りのページに触れた。guest/guard.golden)
pub const STATUS_GUARD_PAGE_VIOLATION: u32 = 0x8000_0001;
/// STATUS_FLOAT_DENORMAL_OPERAND (x87 の例外の番号の最初)
pub const STATUS_FLOAT_DENORMAL_OPERAND: u32 = 0xC000_008D;
/// STATUS_FLOAT_DIVIDE_BY_ZERO
pub const STATUS_FLOAT_DIVIDE_BY_ZERO: u32 = 0xC000_008E;
/// STATUS_FLOAT_INEXACT_RESULT
pub const STATUS_FLOAT_INEXACT_RESULT: u32 = 0xC000_008F;
/// STATUS_FLOAT_INVALID_OPERATION
pub const STATUS_FLOAT_INVALID_OPERATION: u32 = 0xC000_0090;
/// STATUS_FLOAT_OVERFLOW
pub const STATUS_FLOAT_OVERFLOW: u32 = 0xC000_0091;
/// STATUS_FLOAT_STACK_CHECK
pub const STATUS_FLOAT_STACK_CHECK: u32 = 0xC000_0092;
/// STATUS_FLOAT_UNDERFLOW
pub const STATUS_FLOAT_UNDERFLOW: u32 = 0xC000_0093;
/// STATUS_FLOAT_MULTIPLE_FAULTS (SSE の例外のうち、計算の後で見つかる上位桁あふれ・下位桁あふれ・不正確。guest/sse.golden)
pub const STATUS_FLOAT_MULTIPLE_FAULTS: u32 = 0xC000_02B4;
/// STATUS_FLOAT_MULTIPLE_TRAPS (SSE の例外のうち、計算の前に見つかる無効な演算・非正規化数の相手・0 での割り算。guest/sse.golden)
pub const STATUS_FLOAT_MULTIPLE_TRAPS: u32 = 0xC000_02B5;
/// STATUS_ILLEGAL_INSTRUCTION
pub const STATUS_ILLEGAL_INSTRUCTION: u32 = 0xC000_001D;
/// STATUS_INTEGER_DIVIDE_BY_ZERO
pub const STATUS_INTEGER_DIVIDE_BY_ZERO: u32 = 0xC000_0094;
/// STATUS_INTEGER_OVERFLOW
pub const STATUS_INTEGER_OVERFLOW: u32 = 0xC000_0095;
/// STATUS_PRIVILEGED_INSTRUCTION
pub const STATUS_PRIVILEGED_INSTRUCTION: u32 = 0xC000_0096;
/// STATUS_BREAKPOINT
pub const STATUS_BREAKPOINT: u32 = 0x8000_0003;
/// STATUS_SINGLE_STEP
pub const STATUS_SINGLE_STEP: u32 = 0x8000_0004;

/// WAIT_OBJECT_0
pub const WAIT_OBJECT_0: u32 = 0;
/// WAIT_ABANDONED
pub const WAIT_ABANDONED: u32 = 0x80;
/// WAIT_IO_COMPLETION (警告可能な待ちが、積まれた手続きを呼んで解けた)
pub const WAIT_IO_COMPLETION: u32 = 0xC0;
/// WAIT_TIMEOUT
pub const WAIT_TIMEOUT: u32 = 0x102;
/// WAIT_FAILED
pub const WAIT_FAILED: u32 = 0xFFFF_FFFF;
/// INFINITE
pub const INFINITE: u32 = 0xFFFF_FFFF;
/// STILL_ACTIVE
pub const STILL_ACTIVE: u32 = 259;
/// INVALID_HANDLE_VALUE
pub const INVALID_HANDLE_VALUE: u32 = 0xFFFF_FFFF;

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_cpu::exec::{Access, Cause, MemFault};

    use super::{Side, WinError};

    /// 数から作ったエラーは、その番号と名前の付いた値に一致する。
    #[test]
    fn codes_keep_their_number() {
        assert_eq!(WinError::code::<87>(), WinError::INVALID_PARAMETER);
        assert_eq!(WinError::code::<0x8000_0002>().number(), 0x8000_0002);
        assert_eq!(WinError::NULL_OUTPUT.number(), 998);
    }

    proptest! {
        /// 触れられなかったバッファの値は番地にも読み書きにもよらず、見張りのページは受け取り先でだけ別の値になる。
        #[test]
        fn an_untouchable_buffer_is_told_by_its_side(addr in any::<u32>(), access in prop::sample::select(vec![Access::Read, Access::Write]), cause in prop::sample::select(vec![Cause::Guard, Cause::NotPresent, Cause::Protection])) {
            let fault = MemFault { addr, access, cause };
            prop_assert_eq!(WinError::of_buffer(fault, Side::In).number(), 1784);
            let told = if cause == Cause::Guard { 0x8000_0001 } else { 998 };
            prop_assert_eq!(WinError::of_buffer(fault, Side::Out).number(), told);
            prop_assert_eq!(WinError::of_buffer(fault, Side::Caught).number(), told);
        }
    }
}
