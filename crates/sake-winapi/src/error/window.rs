//! ウィンドウ・メニュー・フック・資源の番号のエラー。

use super::WinError;

impl WinError {
    /// ERROR_INVALID_HOOK_HANDLE (guest/hookown.golden)。
    pub const INVALID_HOOK_HANDLE: WinError = WinError(1404);
    /// ERROR_INVALID_HOOK_FILTER (guest/hookown.golden)。
    pub const INVALID_HOOK_FILTER: WinError = WinError(1426);
    /// ERROR_INVALID_FILTER_PROC (guest/hookown.golden)。
    pub const INVALID_FILTER_PROC: WinError = WinError(1427);
    /// ERROR_HOOK_NEEDS_HMOD (guest/hookown.golden)。
    pub const HOOK_NEEDS_HMOD: WinError = WinError(1428);
    /// ERROR_NO_SCROLLBARS (範囲の無いウィンドウの SetScrollInfo・GetScrollInfo、guest/scrollbars.golden)
    pub const NO_SCROLLBARS: WinError = WinError(1447);
    /// ERROR_WORKING_SET_QUOTA (留められる数を超える VirtualLock、guest/othermem.golden の lock limit)
    pub const WORKING_SET_QUOTA: WinError = WinError(1453);
    /// ERROR_DC_NOT_FOUND (消した表示の装置の DC の ReleaseDC、guest/createdc.golden の lower.release_after_delete)
    pub const DC_NOT_FOUND: WinError = WinError(1425);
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
    /// ERROR_NO_SYSTEM_RESOURCES
    pub const NO_SYSTEM_RESOURCES: WinError = WinError(1450);
}
