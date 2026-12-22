/*
 * 見えるウィンドウの様式から WS_VISIBLE を外して隠し、置き直して見せ直す縦断シナリオ (user32 の SetWindowLongW・SetWindowPos・
 * ShowWindow・UpdateWindow)。体験版 9e38 (BISHOP) は起動の終わりに、作ったときの様式 0x02CA0000 をそのまま GWL_STYLE へ書く
 * (見えているので WS_VISIBLE が外れる)。続けて同じ長方形へ SWP_NOZORDER | SWP_FRAMECHANGED で置き、SW_SHOWDEFAULT で見せる。
 *
 * - create・place・show・update: 9e38 の起動と同じ順に作って見せる。
 * - hide.style: 様式を書いて隠す。後の様式・見えるか・活性・フォーカス・長方形を書く。
 * - replace: 同じ長方形へ置く。reshow・reupdate: 見せ直して描く。
 * - hide.again・moved: もう一度隠し、違う長方形へ置く。reshow.moved・reupdate.moved: 見せ直して描く。
 *
 * 届くメッセージの書き方は guest/proclog.h。
 */
#include "proclog.h"

IMPORT HINSTANCE WINAPI GetModuleHandleW(LPCWSTR name);
IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT HANDLE WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI GetClipBox(HANDLE dc, RECT *rect);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetFocus(void);
IMPORT void *WINAPI GetStockObject(int object);

#define WS_TRIAL 0x02CA0000u
#define CS_CLASSDC 0x0040u
#define GWL_STYLE (-16)
#define BLACK_BRUSH 4
#define SW_SHOWDEFAULT 10
#define PLACE 0x24u

static void step(const char *name) {
    put(name);
    put("\r\n");
    depth++;
    SetLastError(MARK);
}

static void done(const char *name, DWORD value) {
    DWORD error = GetLastError();
    depth--;
    put_value(name, value);
    put_value(" error", error);
    put("\r\n");
}

/* ウィンドウの様式・見えるか・活性・フォーカス・長方形と、使い続ける DC の描ける範囲。 */
static void state(HWND window, HANDLE dc) {
    RECT got;
    put_value("state style", (DWORD)GetWindowLongW(window, GWL_STYLE));
    put_value(" visible", (DWORD)IsWindowVisible(window));
    put_value(" active", GetActiveWindow() == window);
    put_value(" focus", GetFocus() == window);
    GetWindowRect(window, &got);
    put_rect(" window", &got);
    GetClientRect(window, &got);
    put_rect(" client", &got);
    put_value(" clip", (DWORD)GetClipBox(dc, &got));
    put_rect(" box", &got);
    put("\r\n");
}

static void hide(const char *call, const char *name, HWND window, HANDLE dc) {
    step(call);
    done(name, (DWORD)SetWindowLongW(window, GWL_STYLE, (LONG)WS_TRIAL));
    state(window, dc);
}

static void place(const char *call, const char *name, HWND window, HANDLE dc, int x, int y, int cx, int cy) {
    step(call);
    done(name, (DWORD)SetWindowPos(window, NULL, x, y, cx, cy, PLACE));
    state(window, dc);
}

static void show(const char *call, const char *name, HWND window, HANDLE dc) {
    step(call);
    done(name, (DWORD)ShowWindow(window, SW_SHOWDEFAULT));
    state(window, dc);
}

static void update(const char *call, const char *name, HWND window) {
    step(call);
    done(name, (DWORD)UpdateWindow(window));
}

void entry(void) {
    WNDCLASSEXW wc;
    HWND window;
    HANDLE dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("restyle: start\r\n");
    class_icon = LoadIconW(NULL, (LPCWSTR)32512);
    wc.size = sizeof(wc);
    wc.style = CS_CLASSDC;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleW(NULL);
    wc.icon = class_icon;
    wc.cursor = LoadCursorW(NULL, (LPCWSTR)32512);
    wc.background = GetStockObject(BLACK_BRUSH);
    wc.menu_name = NULL;
    wc.class_name = L"SakeRestyle";
    wc.icon_small = NULL;
    put_value("class", RegisterClassExW(&wc) != 0);
    put("\r\n");
    step("create.call");
    window = CreateWindowExW(0, L"SakeRestyle", L"restyle", WS_TRIAL, 0, 0, 0, 0, GetDesktopWindow(), NULL, GetModuleHandleW(NULL), NULL);
    done("create", window != NULL);
    dc = GetDC(window);
    place("place.call", "place", window, dc, 104, 41, 646, 509);
    show("show.call", "show", window, dc);
    update("update.call", "update", window);
    hide("hide.style.call", "hide.style", window, dc);
    place("replace.call", "replace", window, dc, 104, 41, 646, 509);
    show("reshow.call", "reshow", window, dc);
    update("reupdate.call", "reupdate", window);
    hide("hide.again.call", "hide.again", window, dc);
    place("moved.call", "moved", window, dc, 80, 60, 500, 400);
    show("reshow.moved.call", "reshow.moved", window, dc);
    update("reupdate.moved.call", "reupdate.moved", window);
    put("restyle: end\r\n");
    ExitProcess(42);
}
