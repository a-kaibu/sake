/*
 * IsDialogMessageA・IsDialogMessageW の戻り値と最後のエラーと手続きが受けるメッセージ (user32)。
 *
 * ダイアログのクラスでないウィンドウ a をダイアログとして渡し、a へのメッセージ・別のウィンドウ b をダイアログにした呼び出し・
 * hwnd が NULL のメッセージ・NULL と壊したウィンドウのダイアログを A と W の順に呼ぶ。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT BOOL WINAPI IsDialogMessageA(HWND dialog, MSG *message);
IMPORT BOOL WINAPI IsDialogMessageW(HWND dialog, MSG *message);

#define MARK 1234u
#define WM_APP 0x8000u

static int logging;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging) {
        put("proc.");
        put_hex(msg);
        put(" ");
        put_hex((DWORD)wparam);
        put("\r\n");
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void row(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

static HWND create(const char *title) {
    return CreateWindowExA(0, "dlgmsgw", title, 0x80000000u, 0, 0, 20, 20, NULL, NULL, GetModuleHandleA(NULL), NULL);
}

static void calls(const char *which, BOOL (WINAPI *ask)(HWND, MSG *), HWND a, HWND b) {
    MSG m = {0};
    m.hwnd = a;
    m.message = WM_APP;
    m.wparam = 7;
    put(which);
    put("\r\n");
    SetLastError(MARK);
    row("  own", (DWORD)ask(a, &m));
    row("  other", (DWORD)ask(b, &m));
    m.hwnd = NULL;
    row("  thread", (DWORD)ask(a, &m));
    m.hwnd = a;
    row("  null", (DWORD)ask(NULL, &m));
}

void entry(void) {
    WNDCLASSA wc = {0};
    HWND a, b;
    MSG m = {0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgmsgw: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "dlgmsgw";
    RegisterClassA(&wc);
    a = create("a");
    b = create("b");
    logging = 1;
    calls("ansi", IsDialogMessageA, a, b);
    calls("wide", IsDialogMessageW, a, b);
    logging = 0;
    DestroyWindow(b);
    m.hwnd = a;
    m.message = WM_APP;
    SetLastError(MARK);
    row("gone.ansi", (DWORD)IsDialogMessageA(b, &m));
    row("gone.wide", (DWORD)IsDialogMessageW(b, &m));
    put("dlgmsgw: end\r\n");
    ExitProcess(42);
}
