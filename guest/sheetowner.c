/*
 * comctl32 の PropertySheetA の、持ち主のあるシート、呼び返しの無いシート、PSH_NOAPPLYNOW、PSH_PROPSHEETPAGE のページの配列を
 * 問うゲスト (中身は guest/sheet.h)。
 */
#define SHEET_VARIANTS
#include "sheet.h"

IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);

/* 持ち主に届くメッセージ。他のプロセスの送るものと、ポインタの位置で数の変わるものは書かない。 */
static LRESULT CALLBACK holder(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    if (sheet != NULL && message < 0xc000 && message != 0x7f && message != 0x3d && message != 0xc && message != 0xd && message != 0x84 && message != 0x20 && message != 0x200) {
        DWORD now = GetLastError();
        put("  owner ");
        put_hex(message);
        put(" ");
        what(wparam);
        put("\r\n");
        SetLastError(now);
    }
    return DefWindowProcA(hwnd, message, wparam, lparam);
}

static void after(void) {
    put("  owner enabled ");
    number(IsWindowEnabled(owner));
    put(" focus ");
    what((DWORD)GetFocus());
    put("\r\n");
}

void entry(void) {
    static const int ok[] = {195, OK, -1};
    static const int switched[] = {101, 195, CANCEL, -1};
    static WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = -1;
    wc.proc = holder;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeSheetOwner";
    RegisterClassA(&wc);
    put("sheetowner: start\r\n");
    owner = CreateWindowExA(0, "SakeSheetOwner", "owner", 0x10CF0000u, 100, 100, 300, 220, NULL, NULL, wc.instance, NULL);
    run("owned", 0, 2, 0, switched);
    after();
    run("owned once", 0, 1, 0, ok);
    after();
    DestroyWindow(owner);
    owner = NULL;
    run("no apply", 0x80, 1, 0, ok);
    as_array = TRUE;
    run("array", 0, 2, 0, switched);
    as_array = FALSE;
    without_callback = TRUE;
    run("no callback", 0, 2, 0, switched);
    put("sheetowner: end\r\n");
    put_held();
    ExitProcess(42);
}
