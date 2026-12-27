/*
 * SW_SHOWNOACTIVATE・SW_SHOW を、活性の見える・活性でない見えるウィンドウへ呼んだときのメッセージと状態 (user32)。
 */
#include "out.h"
#include "user.h"
#include "input.h"

IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT cmd);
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

static HWND watched;
static int recording;

static LRESULT WINAPI proc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    /* シェルが後から送る WM_GETICON と登録されたメッセージは、呼び出しの結果でなく時刻で変わるので数えない。 */
    if (recording && message != 0x20 && message != 0x7F && message != 0x84 && message != 0x200 && message < 0xC000u) {
        line(hwnd == watched ? "  msg" : "  other", message);
        line("   wparam", message == 0x18 || message == 0x86 || message == 0x1C || message == 0x6 || message == 0x281 || message == 0x85 || message == 0x5 ? (DWORD)(wparam & 0xFFFFFFu) : 0);
    }
    return DefWindowProcA(hwnd, message, wparam, lparam);
}

static void one(DWORD command, int from) {
    HWND other;
    take_last_input();
    other = create(0x00CF0000u);
    watched = create(0x00CF0000u);
    /* from: 1 は見えて活性、2 は見えて活性でない。 */
    if (from == 2) {
        ShowWindow(watched, 5);
    }
    ShowWindow(other, 5);
    if (from == 1) {
        ShowWindow(watched, 5);
    }
    pump();
    line("command", command);
    line("from", (DWORD)from);
    recording = 1;
    SetLastError(1234);
    line("  result", (DWORD)ShowWindow(watched, (int)command));
    line("  error", GetLastError());
    state(watched);
    line("  above", (DWORD)(GetWindow(watched, 2) == other));
    pump();
    put("  pumped\r\n");
    recording = 0;
    state(watched);
    line("  above", (DWORD)(GetWindow(watched, 2) == other));
    /* 活性でない方を先に壊す。 */
    if (GetActiveWindow() == watched) {
        DestroyWindow(other);
        DestroyWindow(watched);
    } else {
        DestroyWindow(watched);
        DestroyWindow(other);
    }
    pump();
}

void entry(void) {
    static const DWORD COMMANDS[2] = {4, 5};
    WNDCLASSA wc = {0};
    DWORD i;
    int from;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("showna: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "showcmds";
    RegisterClassA(&wc);
    for (i = 0; i < 2; i++) {
        for (from = 1; from < 3; from++) {
            one(COMMANDS[i], from);
        }
    }
    put("showna: end\r\n");
    ExitProcess(42);
}
