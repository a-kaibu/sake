/*
 * SetParent(最上位のウィンドウ, 別の最上位のウィンドウ) を、重なる・ポップアップのウィンドウの活性の見える・活性でない見える・隠れた状態で呼んだときのメッセージと状態 (user32)。
 */
#include "out.h"
#include "user.h"
#include "input.h"

IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT cmd);
IMPORT HWND WINAPI SetParent(HWND child, HWND parent);
IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI GetAncestor(HWND hwnd, UINT flags);
IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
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
        if (message == 0x46 || message == 0x47) {
            const DWORD *pos = (const DWORD *)lparam;
            /* 後ろの窓は、特別な値 (-2〜1) はそのまま、ウィンドウは自分なら 0x100、他なら 0x200。 */
            line("   after", pos[1] + 2u <= 3u ? pos[1] : (pos[1] == (DWORD)(UINT_PTR)watched ? 0x100u : 0x200u));
            line("   x", pos[2]);
            line("   y", pos[3]);
            line("   cx", pos[4]);
            line("   cy", pos[5]);
            line("   flags", pos[6]);
        }
    }
    return DefWindowProcA(hwnd, message, wparam, lparam);
}

static void one(DWORD style, int from) {
    HWND other, previous;
    RECT rect;
    take_last_input();
    other = create(0x00CF0000u);
    watched = create(style);
    /* from: 0 は隠れたまま、1 は見えて活性、2 は見えて活性でない。 */
    if (from == 2) {
        ShowWindow(watched, 5);
    }
    ShowWindow(other, 5);
    if (from == 1) {
        ShowWindow(watched, 5);
    }
    pump();
    line("style", style);
    line("from", (DWORD)from);
    recording = 1;
    SetLastError(1234);
    previous = SetParent(watched, other);
    line("  desktop", (DWORD)(previous == GetDesktopWindow()));
    line("  null", (DWORD)(previous == NULL));
    line("  error", GetLastError());
    line("  parent", (DWORD)(GetParent(watched) == other));
    line("  owned", (DWORD)(GetAncestor(watched, 1) == other));
    line("  style.after", (DWORD)GetWindowLongA(watched, -16));
    GetWindowRect(watched, &rect);
    line("  left", (DWORD)rect.left);
    line("  top", (DWORD)rect.top);
    line("  focus", (DWORD)(GetFocus() == watched));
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
    static const DWORD STYLES[2] = {0x00CF0000u, 0x80000000u};
    WNDCLASSA wc = {0};
    DWORD i;
    int from;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("adopt: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "showcmds";
    RegisterClassA(&wc);
    for (i = 0; i < 2; i++) {
        for (from = 0; from < 3; from++) {
            one(STYLES[i], from);
        }
    }
    put("adopt: end\r\n");
    ExitProcess(42);
}
