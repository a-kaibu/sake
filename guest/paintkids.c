/*
 * 子のコントロールのあるウィンドウの UpdateWindow で、親の WM_PAINT の手続きが描き直しを済ませずに戻ったときの順 (user32)。
 *
 * STATIC の子のある隠れたポップアップを見せ、その間の WM_ERASEBKGND に 0 を返す。UpdateWindow を三度呼び、送られた順を書く: P は親の WM_PAINT、E は親の WM_ERASEBKGND、C は子が描くときの WM_CTLCOLORSTATIC。
 *
 * - show: ShowWindow の間。
 * - update: UpdateWindow (親は WM_PAINT で何もしない)。
 * - rest: 親が BeginPaint と EndPaint で描き直す UpdateWindow。
 */
#include "out.h"
#include "input.h"
#include "paint.h"

#define WM_CTLCOLORSTATIC 0x0138u

static int paints;
static char order[16];
static DWORD orders;

static void note(char mark) {
    if (orders < sizeof order - 1) {
        order[orders++] = mark;
        order[orders] = 0;
    }
}

static LRESULT WINAPI proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_ERASEBKGND) {
        note('E');
        return 0;
    }
    if (msg == WM_CTLCOLORSTATIC) {
        note('C');
    }
    if (msg == WM_PAINT) {
        PAINTSTRUCT paint;
        note('P');
        if (paints) {
            BeginPaint(hwnd, &paint);
            EndPaint(hwnd, &paint);
        }
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void row(const char *label, DWORD result) {
    put(label);
    put("=");
    put_hex(result);
    put(" order=");
    put(order);
    put("\r\n");
    orders = 0;
    order[0] = 0;
}

void entry(void) {
    WNDCLASSA wc;
    HWND window;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakePaintKids";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakePaintKids", "paintkids", WS_POPUP, 10, 10, 80, 60, NULL, NULL, wc.instance, NULL);
    CreateWindowExA(0, "STATIC", "", 0x50000000u, 4, 4, 40, 20, window, (HMENU)100, wc.instance, NULL);
    orders = 0;
    order[0] = 0;
    ShowWindow(window, SW_SHOWNORMAL);
    row("show", 0);
    for (i = 0; i < 3; i++) {
        row("update", (DWORD)UpdateWindow(window));
    }
    paints = 1;
    row("rest", (DWORD)UpdateWindow(window));
    row("after", (DWORD)UpdateWindow(window));
    DestroyWindow(window);
    ExitProcess(42);
}
