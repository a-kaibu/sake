/*
 * comctl32 の PropertySheetA の、持ち主のあるシートを問うゲスト (中身は guest/sheet.h)。持ち主に届くメッセージと、閉じた後の
 * 持ち主の様子も書く。
 */
#define SHEET_VARIANTS
#include "sheet.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);

IMPORT LONG WINAPI SetWindowLongA(HWND hwnd, int index, LONG value);
IMPORT LRESULT WINAPI CallWindowProcA(void *proc, HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam);

static void *original;

static LRESULT CALLBACK pushed(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    DWORD now = GetLastError();
    put("  pushed ");
    put_hex(message);
    put(" e=");
    number((LONG)now);
    put("\r\n");
    SetLastError(now);
    return CallWindowProcA(original, hwnd, message, wparam, lparam);
}

/* 持ち主に届くメッセージ。他のプロセスの送るものと、ポインタの位置で数の変わるものは書かない。 */
static LRESULT CALLBACK holder(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    if (sheet != NULL && message < 0xc000 && message != 0x7f && message != 0x3d && message != 0xc && message != 0xd && message != 0x84 && message != 0x20 && message != 0x200 && message != 0x31f) {
        DWORD now = GetLastError();
        put("  owner ");
        put_hex(message);
        put(" ");
        what(wparam);
        /* 最後のエラーがどこで変わるか */
        put(" e=");
        number((LONG)now);
        put("\r\n");
        if (message == 0x6 && wparam == 1 && original == NULL && GetFocus() != NULL && GetFocus() != hwnd) {
            original = (void *)SetWindowLongA(GetFocus(), -4, (LONG)pushed);
        }
        SetLastError(now);
    }
    return DefWindowProcA(hwnd, message, wparam, lparam);
}

static void after(void) {
    original = NULL;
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
    put("sheetowned: start\r\n");
    owner = CreateWindowExA(0, "SakeSheetOwner", "owner", 0x00CF0000u, 100, 100, 300, 220, NULL, NULL, wc.instance, NULL);
    ShowWindow(owner, 5);
    run("owned", 0, 2, 0, switched);
    after();
    run("owned once", 0, 1, 0, ok);
    after();
    put("sheetowned: end\r\n");
    put_held();
    ExitProcess(42);
}
