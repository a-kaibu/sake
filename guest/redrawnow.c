/*
 * 見えているウィンドウへの RedrawWindow が送るメッセージの順と、残る更新の長方形 (user32)。
 *
 * 親 P、その子 C、孫 G を見せ、旗と対象と長方形の組ごとに、呼び出しの間に送られたメッセージ (ウィンドウの字と、N=WM_NCPAINT、
 * E=WM_ERASEBKGND、P=WM_PAINT)、その後のウィンドウごとの更新の長方形、続く UpdateWindow が送るメッセージを書く。
 */
#include "out.h"
#include "input.h"
#include "paint.h"

#define WM_NCPAINT_ 0x0085u

IMPORT BOOL WINAPI RedrawWindow(HWND hwnd, const RECT *rect, void *region, UINT flags);
IMPORT BOOL WINAPI GetUpdateRect(HWND hwnd, RECT *rect, BOOL erase);

static HWND windows[3];
static char order[64];
static DWORD orders;
static int logging;

static void note(char window, char mark) {
    if (logging && orders < sizeof order - 3) {
        order[orders++] = window;
        order[orders++] = mark;
        order[orders++] = ' ';
        order[orders] = 0;
    }
}

static char who(HWND hwnd) {
    return hwnd == windows[0] ? 'P' : hwnd == windows[1] ? 'C' : hwnd == windows[2] ? 'G' : '?';
}

static LRESULT WINAPI proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_NCPAINT_) {
        note(who(hwnd), 'N');
    }
    if (msg == WM_ERASEBKGND) {
        note(who(hwnd), 'E');
    }
    if (msg == WM_PAINT) {
        PAINTSTRUCT paint;
        note(who(hwnd), 'P');
        BeginPaint(hwnd, &paint);
        EndPaint(hwnd, &paint);
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void begin(void) {
    orders = 0;
    order[0] = 0;
    logging = 1;
}

static void finish(const char *label, DWORD result) {
    logging = 0;
    put(label);
    put("=");
    put_hex(result);
    put(" order=");
    put(order);
    put("\r\n");
}

static void updates(void) {
    int i;
    for (i = 0; i < 3; i++) {
        RECT rect = {0, 0, 0, 0};
        DWORD pending = (DWORD)GetUpdateRect(windows[i], &rect, 0);
        char name[2];
        name[0] = who(windows[i]);
        name[1] = 0;
        put("  ");
        put(name);
        put(" pending=");
        put_hex(pending);
        put(" left=");
        put_hex((DWORD)rect.left);
        put(" top=");
        put_hex((DWORD)rect.top);
        put(" right=");
        put_hex((DWORD)rect.right);
        put(" bottom=");
        put_hex((DWORD)rect.bottom);
        put("\r\n");
    }
}

static void cell(int target, const RECT *rect, UINT flags) {
    static const char *const names[3] = {"P", "C", "G"};
    DWORD result;
    put("== ");
    put(names[target]);
    put(rect ? " rect" : " whole");
    put(" flags=");
    put_hex(flags);
    put("\r\n");
    begin();
    result = (DWORD)RedrawWindow(windows[target], rect, NULL, flags);
    finish("redraw", result);
    updates();
    begin();
    result = (DWORD)UpdateWindow(windows[0]);
    finish("update", result);
}

static void family(HINSTANCE instance, DWORD parent_style) {
    static const UINT FLAGS[] = {0x0005u, 0x0105u, 0x0185u, 0x0101u, 0x0145u, 0x0181u, 0x0085u, 0x0485u, 0x0585u, 0x0100u, 0x0180u};
    static const RECT part = {6, 6, 20, 20};
    int i;
    int target;
    put("=== style=");
    put_hex(parent_style);
    put("\r\n");
    windows[0] = CreateWindowExA(0, "SakeRedraw", "p", parent_style, 10, 10, 120, 100, NULL, NULL, instance, NULL);
    ShowWindow(windows[0], SW_SHOWNORMAL);
    windows[1] = CreateWindowExA(0, "SakeRedraw", "c", 0x50000000u, 4, 4, 60, 40, windows[0], (HMENU)1, instance, NULL);
    windows[2] = CreateWindowExA(0, "SakeRedraw", "g", 0x50000000u, 2, 2, 30, 20, windows[1], (HMENU)2, instance, NULL);
    UpdateWindow(windows[0]);
    for (target = 0; target < 2; target++) {
        for (i = 0; i < (int)(sizeof FLAGS / sizeof FLAGS[0]); i++) {
            cell(target, NULL, FLAGS[i]);
            cell(target, &part, FLAGS[i]);
        }
    }
    DestroyWindow(windows[0]);
}

void entry(void) {
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = (HBRUSH)16;
    wc.menu_name = NULL;
    wc.class_name = "SakeRedraw";
    RegisterClassA(&wc);
    family(wc.instance, WS_POPUP);
    family(wc.instance, WS_POPUP | 0x02000000u);
    ExitProcess(42);
}
