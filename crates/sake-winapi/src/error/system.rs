//! カーネルの関数のエラー。

use super::WinError;

impl WinError {
    /// ERROR_SERVICE_ALREADY_RUNNING (2 度目の StartServiceCtrlDispatcher、guest/services.golden)
    pub const SERVICE_ALREADY_RUNNING: WinError = WinError(1056);
    /// ERROR_SERVICE_DOES_NOT_EXIST
    pub const SERVICE_DOES_NOT_EXIST: WinError = WinError(1060);
    /// ERROR_FAILED_SERVICE_CONTROLLER_CONNECT
    pub const FAILED_SERVICE_CONTROLLER_CONNECT: WinError = WinError(1063);
    /// ERROR_DATABASE_DOES_NOT_EXIST
    pub const DATABASE_DOES_NOT_EXIST: WinError = WinError(1065);
    /// STATUS_ACCESS_VIOLATION を写した答え (サービスでないプロセスの RegisterServiceCtrlHandler、guest/services.golden)
    pub const HANDLER_OUTSIDE_SERVICE: WinError = WinError(0xC000_0005);
    /// E_FAIL を写した答え (Shell_NotifyIcon の失敗、guest/trayicon.golden)
    pub const FAILED: WinError = WinError(0x8000_4005);
    /// ERROR_SUCCESS
    pub const SUCCESS: WinError = WinError(0);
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
    /// ERROR_NO_ASSOCIATION (登録の無い動詞の ShellExecute、guest/shellmask.golden)
    pub const NO_ASSOCIATION: WinError = WinError(1155);
    /// E_PENDING (SEE_MASK_NOASYNC の無い SEE_MASK_ASYNCOK で起こせた後の最後のエラー、guest/shellmask.golden)
    pub const PENDING: WinError = WinError(0x8000_000A);
    /// ERROR_ACCESS_DENIED
    pub const ACCESS_DENIED: WinError = WinError(5);
    /// ERROR_INVALID_HANDLE
    pub const INVALID_HANDLE: WinError = WinError(6);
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
    /// ERROR_INVALID_LEVEL
    pub const INVALID_LEVEL: WinError = WinError(124);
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
    /// ERROR_BAD_DEVICE
    pub const BAD_DEVICE: WinError = WinError(1200);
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
    /// ERROR_NOT_A_REPARSE_POINT
    pub const NOT_A_REPARSE_POINT: WinError = WinError(4390);
    /// ERROR_INVALID_DATA
    pub const INVALID_DATA: WinError = WinError(13);
    /// ERROR_FILE_INVALID (空のファイルの LoadCursorFromFileA、guest/curfile.golden の empty)
    pub const FILE_INVALID: WinError = WinError(1006);
    /// ERROR_INVALID_FLAGS
    pub const INVALID_FLAGS: WinError = WinError(1004);
    /// ERROR_NO_UNICODE_TRANSLATION
    pub const NO_UNICODE_TRANSLATION: WinError = WinError(1113);
    /// ERROR_TOO_MANY_POSTS
    pub const TOO_MANY_POSTS: WinError = WinError(298);
    /// ERROR_INVALID_MESSAGE
    pub const INVALID_MESSAGE: WinError = WinError(1002);
    /// ERROR_MESSAGE_SYNC_ONLY
    pub const MESSAGE_SYNC_ONLY: WinError = WinError(1159);
    /// ERROR_ALREADY_FIBER
    pub const ALREADY_FIBER: WinError = WinError(1280);
    /// ERROR_ALREADY_THREAD
    pub const ALREADY_THREAD: WinError = WinError(1281);
    /// ERROR_INVALID_TASK_NAME: 登録の無い仕事の名前。
    pub const INVALID_TASK_NAME: WinError = WinError(1550);
    /// ERROR_INVALID_TASK_INDEX: 渡していない仕事の組の番号。
    pub const INVALID_TASK_INDEX: WinError = WinError(1551);
    /// ERROR_THREAD_ALREADY_IN_TASK: スレッドが既に仕事に入っている。
    pub const THREAD_ALREADY_IN_TASK: WinError = WinError(1552);
    /// ERROR_NO_TOKEN (SHGetSpecialFolderPathA が成功しても残す。guest/krkrpaths.golden)
    pub const NO_TOKEN: WinError = WinError(1008);
    /// ERROR_NOT_CONNECTED (手元のドライブの道筋は網の名前を持たない)
    pub const NOT_CONNECTED: WinError = WinError(2250);
    /// STATUS_INTEGER_DIVIDE_BY_ZERO を写した答え (番号のまま。guest/ntio.golden・guest/enumres.golden の dividing-proc)。
    pub const INTEGER_DIVIDE: WinError = WinError(0xC000_0094);
    /// ERROR_FILE_CORRUPT。
    pub const FILE_CORRUPT: WinError = WinError(1392);
    /// ERROR_CRC (ReportEvent が知らない種類に返す)。
    pub const CRC: WinError = WinError(23);
    /// RPC_S_INVALID_BOUND。
    pub const INVALID_BOUND: WinError = WinError(1734);
    /// RPC が受け渡せないデータに返す番号 (winerror.h の 1783)。
    pub const BAD_STUB_DATA: WinError = WinError(1783);
    /// ERROR_RESOURCE_DATA_NOT_FOUND (資源のディレクトリが無い)。
    pub const RESOURCE_DATA_NOT_FOUND: WinError = WinError(1812);
    /// ERROR_RESOURCE_TYPE_NOT_FOUND (その種類の資源が無い)。
    pub const RESOURCE_TYPE_NOT_FOUND: WinError = WinError(1813);
    /// ERROR_RESOURCE_NAME_NOT_FOUND (その名前の資源が無い)。
    pub const RESOURCE_NAME_NOT_FOUND: WinError = WinError(1814);
    /// ERROR_RESOURCE_LANG_NOT_FOUND (その言語の資源が無い)。
    pub const RESOURCE_LANG_NOT_FOUND: WinError = WinError(1815);
    /// ERROR_RESOURCE_ENUM_USER_STOP (資源の列挙を呼び戻しが止めた。ExtractIconA が番号のアイコンで列挙を止める)。
    pub const RESOURCE_ENUM_USER_STOP: WinError = WinError(15106);
}
