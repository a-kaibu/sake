/*
 * プロセスの意識を GDI の拡大つきの非対応 (-5) にした後の値と、無いウィンドウの GetWindowDpiAwarenessContext の最後のエラー、
 * 有効と無効の比べ方、意識のあるウィンドウの EnableNonClientDpiScaling を書く。
 */
#include "out.h"
#include "user.h"
#include "dpiimports.h"
#include "dpiprobe.h"

static void absent(const char *name, HWND hwnd) {
    HANDLE got;
    SetLastError(MARK);
    got = GetWindowDpiAwarenessContext(hwnd);
    answer(name, (DWORD)got);
}

static void scaling(DWORD context) {
    HWND made;
    line("nonclient", context);
    SetThreadDpiAwarenessContext((HANDLE)context);
    made = window();
    window_context("made", made);
    SetLastError(MARK);
    answer("scaling", (DWORD)EnableNonClientDpiScaling(made));
    SetLastError(MARK);
    answer("again", (DWORD)EnableNonClientDpiScaling(made));
    DestroyWindow(made);
}

void entry(void) {
    HWND gone;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dpimore: start\r\n");
    set_process(0xfffffffbu);
    state();
    window_context("late", window());
    set_thread(0xffffffffu);
    set_process(0xfffffffbu);
    set_process(0u);
    set_process(0x1234u);
    scaling(0xffffffffu);
    scaling(0xfffffffbu);
    scaling(0xfffffffeu);
    scaling(0xfffffffdu);
    scaling(0xfffffffcu);
    absent("absent.null", NULL);
    absent("absent.bad", (HWND)0x1234);
    gone = window();
    DestroyWindow(gone);
    absent("absent.gone", gone);
    SetLastError(MARK);
    answer("equal.valid.bad", (DWORD)AreDpiAwarenessContextsEqual((HANDLE)-1, (HANDLE)0x1234));
    answer("equal.bad.valid", (DWORD)AreDpiAwarenessContextsEqual((HANDLE)0x1234, (HANDLE)-1));
    SetLastError(MARK);
    answer("process.dpi.bad", GetSystemDpiForProcess((HANDLE)0x1234));
    ExitProcess(42);
}
