/*
 * W のウィンドウの縦断シナリオ (user32 の RegisterClassExW・CreateWindowExW・DefWindowProcW・SetWindowPos・ShowWindow・
 * UpdateWindow・SetForegroundWindow・SetWindowTextW・GetClassNameW・SetWindowLongW)。体験版 9e38 (BISHOP) の起動と同じ順に、
 * CS_CLASSDC・資源の番号 101 のアイコン・黒い背景のクラスで、親がデスクトップ・様式 WS_CLIPCHILDREN | WS_CAPTION |
 * WS_SYSMENU | WS_MINIMIZEBOX (0x02CA0000)・大きさ 0 の隠れたウィンドウを作り、作業域の中へ SWP_NOZORDER | SWP_FRAMECHANGED
 * で移してから見せる。
 *
 * 届くメッセージの書き方は guest/proclog.h。後に様式・親・文字種・長方形・題名・クラスの名前と、それぞれの後の
 * 最後のエラーを書き、壊す。
 */
#include "proclog.h"

IMPORT HINSTANCE WINAPI GetModuleHandleW(LPCWSTR name);
IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT HANDLE WINAPI GetDC(HWND hwnd);
IMPORT HWND WINAPI WindowFromDC(HANDLE dc);
IMPORT int WINAPI GetClipBox(HANDLE dc, RECT *rect);
IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);
IMPORT void *WINAPI GetStockObject(int object);

#define WS_TRIAL 0x02CA0000u
#define CS_CLASSDC 0x0040u
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define GWL_HWNDPARENT (-8)
#define BLACK_BRUSH 4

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

static void rects(HWND window) {
    RECT got;
    GetWindowRect(window, &got);
    put_rect("rects window", &got);
    GetClientRect(window, &got);
    put_rect(" client", &got);
    put("\r\n");
}

static void texts(HWND window) {
    WCHAR text[64];
    int got;
    text[0] = 0;
    SetLastError(MARK);
    got = GetWindowTextW(window, text, 64);
    put_value("text", (DWORD)got);
    put_value(" error", GetLastError());
    put_wide(" units", text);
    put("\r\n");
    text[0] = 0;
    SetLastError(MARK);
    got = GetWindowTextW(window, text, 4);
    put_value("text4", (DWORD)got);
    put_value(" error", GetLastError());
    put_wide(" units", text);
    put("\r\n");
    text[0] = 'x';
    text[1] = 'y';
    SetLastError(MARK);
    got = GetWindowTextW(window, text, -1);
    put_value("text_negative", (DWORD)got);
    put_value(" error", GetLastError());
    put_value(" units", text[0]);
    put(",");
    put_hex(text[1]);
    put("\r\n");
    text[0] = 'x';
    SetLastError(MARK);
    got = GetWindowTextW(window, text, 0);
    put_value("text_zero", (DWORD)got);
    put_value(" error", GetLastError());
    put_value(" units", text[0]);
    put("\r\n");
    text[0] = 0;
    SetLastError(MARK);
    got = GetClassNameW(window, text, 64);
    put_value("class_name", (DWORD)got);
    put_value(" error", GetLastError());
    put_wide(" units", text);
    put("\r\n");
    text[0] = 0;
    SetLastError(MARK);
    got = GetClassNameW(window, text, 5);
    put_value("class_name5", (DWORD)got);
    put_value(" error", GetLastError());
    put_wide(" units", text);
    put("\r\n");
}

/* ウィンドウの DC の、今の描ける範囲。DC は大きさが 0 のうちに得て、大きさを変えた後も見せた後も使い続ける。 */
static void clip_box(const char *name, HANDLE dc) {
    RECT box;
    SetLastError(MARK);
    put_value(name, (DWORD)GetClipBox(dc, &box));
    put_rect(" box", &box);
    put("\r\n");
}

/* DC の描く先のウィンドウ: ウィンドウの DC、NULL、画面の DC、メモリの DC。 */
static void owners(HWND window, HANDLE dc) {
    SetLastError(MARK);
    put_value("owner", WindowFromDC(dc) == window);
    put_value(" error", GetLastError());
    SetLastError(MARK);
    put_value(" null", WindowFromDC(NULL) != NULL);
    put_value(" error", GetLastError());
    SetLastError(MARK);
    put_value(" screen", WindowFromDC(GetDC(NULL)) != NULL);
    put_value(" error", GetLastError());
    SetLastError(MARK);
    put_value(" memory", WindowFromDC(CreateCompatibleDC(dc)) != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
}

void entry(void) {
    WNDCLASSEXW wc;
    HWND window;
    HANDLE dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("widewin: start\r\n");
    class_icon = LoadIconW(GetModuleHandleW(NULL), (LPCWSTR)101);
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
    wc.class_name = L"SakeWideWin";
    wc.icon_small = NULL;
    SetLastError(MARK);
    put_value("class", RegisterClassExW(&wc) != 0);
    put_value(" error", GetLastError());
    put("\r\n");
    step("create.call");
    window = CreateWindowExW(0, L"SakeWideWin", L"\x3055\x3051 \x4F53\x9A13\x7248", WS_TRIAL, 0, 0, 0, 0, GetDesktopWindow(), NULL,
                             GetModuleHandleW(NULL), NULL);
    done("window", window != NULL);
    put_value("style", (DWORD)GetWindowLongW(window, GWL_STYLE));
    put_value(" exstyle", (DWORD)GetWindowLongW(window, GWL_EXSTYLE));
    put_value(" owner", (DWORD)GetWindowLongW(window, GWL_HWNDPARENT));
    put_value(" parent", GetParent(window) != NULL);
    SetLastError(MARK);
    put_value(" unicode", (DWORD)IsWindowUnicode(window));
    put_value(" error", GetLastError());
    put("\r\n");
    rects(window);
    texts(window);
    SetLastError(MARK);
    dc = GetDC(window);
    put_value("dc", dc != NULL);
    put_value(" error", GetLastError());
    put_value(" again", dc == GetDC(window));
    put("\r\n");
    owners(window, dc);
    clip_box("clip_empty", dc);
    step("move.call");
    done("move", (DWORD)SetWindowPos(window, NULL, 100, 50, 646, 509, 0x24));
    rects(window);
    clip_box("clip_hidden", dc);
    step("show.call");
    done("show", (DWORD)ShowWindow(window, 5));
    clip_box("clip_shown", dc);
    step("update.call");
    done("update", (DWORD)UpdateWindow(window));
    step("foreground.call");
    done("foreground", (DWORD)SetForegroundWindow(window));
    step("settext.call");
    done("settext", (DWORD)SetWindowTextW(window, L"\x65B0\x3057\x3044 title"));
    texts(window);
    step("settext_null.call");
    done("settext_null", (DWORD)SetWindowTextW(window, NULL));
    texts(window);
    step("userdata.call");
    done("userdata", (DWORD)SetWindowLongW(window, GWL_USERDATA, 77));
    put_value("userdata_now", (DWORD)GetWindowLongW(window, GWL_USERDATA));
    put("\r\n");
    step("style.call");
    done("style_set", (DWORD)SetWindowLongW(window, GWL_STYLE, (LONG)(WS_TRIAL | 0x10000000u)));
    put_value("style", (DWORD)GetWindowLongW(window, GWL_STYLE));
    put("\r\n");
    step("destroy.call");
    done("destroy", (DWORD)DestroyWindow(window));
    put("widewin: end\r\n");
    ExitProcess(42);
}
