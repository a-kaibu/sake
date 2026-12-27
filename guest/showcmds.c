/*
 * ShowWindow と ShowWindowAsync の指定ごとの結果の比べ (user32)。
 *
 * 指定ごとに、同じウィンドウを作り直して ShowWindow と ShowWindowAsync で順に呼び、受けたメッセージと、見え方・最小化・最大化・
 * 活性を書く。見せる前は隠れている場合と、見えている場合。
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

static int logging;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging && msg < 0xC000u && msg != 0x7Fu && msg != 0x14u) {
        put("  proc.");
        put_hex(msg);
        put(" ");
        put_hex((DWORD)wparam);
        put("\r\n");
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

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
    logging = 1;
    SetLastError(1234);
    line("  result", (DWORD)(async ? ShowWindowAsync(hwnd, (int)command) : ShowWindow(hwnd, (int)command)));
    line("  error", GetLastError());
    state(hwnd);
    pump();
    put("  pumped\r\n");
    logging = 0;
    state(hwnd);
    DestroyWindow(hwnd);
    pump();
}

void entry(void) {
    static const DWORD COMMANDS[] = {1, 2, 3, 6, 7, 9, 10, 11};
    WNDCLASSA wc = {0};
    DWORD i, shown, async;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("showcmds: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "showcmds";
    RegisterClassA(&wc);
    for (i = 0; i < sizeof(COMMANDS) / sizeof(COMMANDS[0]); i++) {
        for (shown = 0; shown < 2; shown++) {
            for (async = 0; async < 2; async++) {
                one(COMMANDS[i], (int)shown, (int)async);
            }
        }
    }
    put("showcmds: end\r\n");
    ExitProcess(42);
}
