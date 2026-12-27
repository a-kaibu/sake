/*
 * ShowWindow と ShowWindowAsync の指定ごとの結果の比べ (user32)。
 *
 * 指定ごとに、同じウィンドウを作り直して ShowWindow と ShowWindowAsync で順に呼び、戻り値と最後のエラーと、呼んだ直後と取り出した後の見え方・最小化・最大化・活性を
 * 書く (メッセージの順は guest/showasync.c と guest/show*.c が測る)。見せる前は隠れている場合と、見えている場合。
 */
#include "out.h"
#include "user.h"
#include "input.h"

IMPORT BOOL WINAPI ShowWindowAsync(HWND hwnd, int command);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT BOOL WINAPI IsIconic(HWND hwnd);
IMPORT BOOL WINAPI IsZoomed(HWND hwnd);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);

static void pump(void) {
    MSG m;
    while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&m);
    }
}

static HWND create(DWORD style) {
    return CreateWindowExA(0, "showcmds", "showcmds", style, 10, 10, 200, 100, NULL, NULL, GetModuleHandleA(NULL), NULL);
}

static void state(HWND hwnd) {
    line("  visible", (DWORD)IsWindowVisible(hwnd));
    line("  iconic", (DWORD)IsIconic(hwnd));
    line("  zoomed", (DWORD)IsZoomed(hwnd));
    line("  active", (DWORD)(GetActiveWindow() == hwnd));
}

static void one(DWORD command, int shown, int async) {
    HWND hwnd;
    take_last_input();
    hwnd = create(0x00CF0000u);
    if (shown) {
        ShowWindow(hwnd, 5);
        SetForegroundWindow(hwnd);
    }
    pump();
    line("command", command);
    line("shown", (DWORD)shown);
    line("async", (DWORD)async);
    SetLastError(1234);
    line("  result", (DWORD)(async ? ShowWindowAsync(hwnd, (int)command) : ShowWindow(hwnd, (int)command)));
    line("  error", GetLastError());
    state(hwnd);
    pump();
    put("  pumped\r\n");
    state(hwnd);
    DestroyWindow(hwnd);
    pump();
}

void entry(void) {
    /* 指定と、呼ぶ前に見えているか。 */
    static const DWORD CASES[][2] = {{1, 0}, {1, 1}, {2, 1}, {6, 1}, {7, 1}, {9, 1}, {10, 0}, {10, 1}, {11, 0}};
    WNDCLASSA wc = {0};
    DWORD i, async;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("showcmds: start\r\n");
    wc.proc = DefWindowProcA;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "showcmds";
    RegisterClassA(&wc);
    for (i = 0; i < sizeof(CASES) / sizeof(CASES[0]); i++) {
        for (async = 0; async < 2; async++) {
            one(CASES[i][0], (int)CASES[i][1], (int)async);
        }
    }
    put("showcmds: end\r\n");
    ExitProcess(42);
}
