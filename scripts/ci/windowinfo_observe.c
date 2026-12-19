/*
 * 枠つきのウィンドウの縦断シナリオ (user32 の CreateWindowExA の重なるウィンドウ、AdjustWindowRectEx・
 * AdjustWindowRect・GetSystemMetrics・GetWindowRect・GetClientRect):
 *
 * - 枠と題名の欄の大きさの GetSystemMetrics と、範囲の外の番号。
 * - 640x480 のクライアントを囲む枠の長方形 (題名の欄・システムメニュー・最小化のボタンの様式、メニュー、
 *   太い枠、ポップアップ、WS_EX_WINDOWEDGE)。
 * - SDL 1.2 と同じ作成 (題名の欄・システムメニュー・最小化のボタン、位置は CW_USEDEFAULT、大きさ 0x0) の
 *   メッセージと、その後の長方形と様式。位置は画面の中かどうかだけを書く。
 * - 位置と大きさを指定した同じ様式の作成の、メッセージと長方形。
 *
 * ウィンドウの手続きは受け取った全てのメッセージを書き (環境のメッセージは除く)、既定の処理へ渡す。
 * WM_NCCALCSIZE は渡された長方形の大きさと、既定の処理が縮めた幅 (左・上・右・下) を書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

typedef struct {
    POINT reserved;
    POINT max_size;
    POINT max_position;
    POINT min_track;
    POINT max_track;
} MINMAXINFO;

IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI AdjustWindowRectEx(RECT *rect, DWORD style, BOOL menu, DWORD ex_style);
IMPORT BOOL WINAPI AdjustWindowRect(RECT *rect, DWORD style, BOOL menu);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);
IMPORT BOOL WINAPI ScreenToClient(HWND hwnd, POINT *point);

#define CW_USEDEFAULT ((int)0x80000000)
#define WS_CAPTION 0x00C00000u
#define WS_SYSMENU 0x00080000u
#define WS_THICKFRAME 0x00040000u
#define WS_MINIMIZEBOX 0x00020000u
#define WS_MAXIMIZEBOX 0x00010000u
#define WS_SDL (WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX)
#define WS_OVERLAPPEDWINDOW (WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX)
#define WS_EX_WINDOWEDGE 0x00000100u
#define WS_EX_CLIENTEDGE 0x00000200u
#define WM_GETMINMAXINFO 0x0024u
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define MARK 1234u

static void put_rect(const char *name, const RECT *rect) {
    put(name);
    put("=");
    put_hex((DWORD)rect->left);
    put(",");
    put_hex((DWORD)rect->top);
    put(",");
    put_hex((DWORD)rect->right);
    put(",");
    put_hex((DWORD)rect->bottom);
}

static void put_point(const char *name, const POINT *point) {
    put(name);
    put("=");
    put_hex((DWORD)point->x);
    put(",");
    put_hex((DWORD)point->y);
}

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static int environmental(UINT msg) {
    return msg == 0x007Fu || msg >= 0xC000u;
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    if (environmental(msg)) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    put("proc");
    put_value(" msg", msg);
    switch (msg) {
    case WM_GETMINMAXINFO: {
        const MINMAXINFO *info = (const MINMAXINFO *)lparam;
        put_point(" max_size", &info->max_size);
        put_point(" max_position", &info->max_position);
        put_point(" min_track", &info->min_track);
        put_point(" max_track", &info->max_track);
        break;
    }
    case WM_NCCREATE:
    case WM_CREATE: {
        const CREATESTRUCTA *cs = (const CREATESTRUCTA *)lparam;
        put_value(" style", (DWORD)cs->style);
        put_value(" ex_style", cs->ex_style);
        put(cs->x == CW_USEDEFAULT ? " x=default" : " x=given");
        put(cs->y == CW_USEDEFAULT ? " y=default" : " y=given");
        put_value(" cx", (DWORD)cs->cx);
        put_value(" cy", (DWORD)cs->cy);
        break;
    }
    case WM_NCCALCSIZE: {
        RECT *rect = (RECT *)lparam;
        RECT before = *rect;
        put_value(" wparam", wparam);
        put_value(" width", (DWORD)(before.right - before.left));
        put_value(" height", (DWORD)(before.bottom - before.top));
        result = DefWindowProcA(hwnd, msg, wparam, lparam);
        put_value(" result", (DWORD)result);
        put_value(" inset", (DWORD)(rect->left - before.left));
        put(",");
        put_hex((DWORD)(rect->top - before.top));
        put(",");
        put_hex((DWORD)(before.right - rect->right));
        put(",");
        put_hex((DWORD)(before.bottom - rect->bottom));
        put("\r\n");
        return result;
    }
    case WM_SIZE:
        put_value(" wparam", wparam);
        put_value(" lparam", (DWORD)lparam);
        break;
    default:
        break;
    }
    put("\r\n");
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void metric(const char *name, int index) {
    SetLastError(MARK);
    put_value(name, (DWORD)GetSystemMetrics(index));
    put_value(" error", GetLastError());
    put("\r\n");
}

static void adjust(const char *name, DWORD style, BOOL menu, DWORD ex_style) {
    RECT rect = { 0, 0, 640, 480 };
    BOOL ok;
    SetLastError(MARK);
    ok = AdjustWindowRectEx(&rect, style, menu, ex_style);
    put_value(name, (DWORD)ok);
    put_value(" error", GetLastError());
    put_rect(" rect", &rect);
    put("\r\n");
}

static int on_screen(const RECT *rect) {
    return rect->left >= 0 && rect->top >= 0 && rect->left < GetSystemMetrics(0) && rect->top < GetSystemMetrics(1);
}

/* クライアントの左上と右下の ClientToScreen。置いたウィンドウは画面の座標、他はウィンドウの左上からの差。 */
static void screen_points(const char *name, HWND window, const RECT *frame, const RECT *client, int placed) {
    POINT corners[2];
    DWORD i;
    corners[0].x = 0;
    corners[0].y = 0;
    corners[1].x = client->right;
    corners[1].y = client->bottom;
    put(name);
    for (i = 0; i < 2; i++) {
        POINT back;
        put_value(i == 0 ? " screen.ok" : " screen.end.ok", (DWORD)ClientToScreen(window, &corners[i]));
        back = corners[i];
        put_value(" client.ok", (DWORD)ScreenToClient(window, &back));
        put(" ");
        put_hex((DWORD)back.x);
        put(",");
        put_hex((DWORD)back.y);
        if (!placed) {
            corners[i].x -= frame->left;
            corners[i].y -= frame->top;
        }
        put(" ");
        put_hex((DWORD)corners[i].x);
        put(",");
        put_hex((DWORD)corners[i].y);
    }
    put("\r\n");
}

static void rects(const char *name, HWND window, int placed) {
    RECT frame;
    RECT client;
    put(name);
    put_value(" window.ok", (DWORD)GetWindowRect(window, &frame));
    put_value(" client.ok", (DWORD)GetClientRect(window, &client));
    put("\r\n");
    put(name);
    if (placed) {
        put_rect(" window", &frame);
    } else {
        put_value(" on_screen", (DWORD)on_screen(&frame));
        put_value(" width", (DWORD)(frame.right - frame.left));
        put_value(" height", (DWORD)(frame.bottom - frame.top));
    }
    put_rect(" client", &client);
    put("\r\n");
    screen_points(name, window, &frame, &client, placed);
    put(name);
    put_value(" style", (DWORD)GetWindowLongA(window, GWL_STYLE));
    put_value(" ex_style", (DWORD)GetWindowLongA(window, GWL_EXSTYLE));
    put("\r\n");
}


/* Private GetWindowInfo observation on the existing frame fixture's hidden window. */
IMPORT LPVOID WINAPI GetProcAddress(HINSTANCE module, LPCSTR name);

typedef struct {
    DWORD cb;
    RECT win;
    RECT client;
    DWORD style, ex_style, status;
    UINT border_x, border_y;
    ATOM atom;
    unsigned short creator;
} OBS_WINDOWINFO;

_Static_assert(sizeof(OBS_WINDOWINFO) == 60, "windowinfo size");
_Static_assert(__builtin_offsetof(OBS_WINDOWINFO, win) == 4, "windowinfo window");
_Static_assert(__builtin_offsetof(OBS_WINDOWINFO, client) == 20, "windowinfo client");
_Static_assert(__builtin_offsetof(OBS_WINDOWINFO, style) == 36, "windowinfo style");
_Static_assert(__builtin_offsetof(OBS_WINDOWINFO, ex_style) == 40, "windowinfo ex-style");
_Static_assert(__builtin_offsetof(OBS_WINDOWINFO, status) == 44, "windowinfo status");
_Static_assert(__builtin_offsetof(OBS_WINDOWINFO, border_x) == 48, "windowinfo border-x");
_Static_assert(__builtin_offsetof(OBS_WINDOWINFO, border_y) == 52, "windowinfo border-y");
_Static_assert(__builtin_offsetof(OBS_WINDOWINFO, atom) == 56, "windowinfo atom");
_Static_assert(__builtin_offsetof(OBS_WINDOWINFO, creator) == 58, "windowinfo creator");

typedef BOOL (WINAPI *WindowInfoFn)(HWND, OBS_WINDOWINFO *);
static struct {
    DWORD lower;
    OBS_WINDOWINFO value;
    DWORD upper;
} windowinfo_scratch;

static void record_windowinfo(WindowInfoFn fn, HWND hwnd, ATOM atom, DWORD scope) {
    OBS_WINDOWINFO *value = &windowinfo_scratch.value;
    volatile unsigned char *raw = (volatile unsigned char *)value;
    DWORD result, error, changed = 0;
    unsigned i;
    windowinfo_scratch.lower = 0x7F8392A1u;
    windowinfo_scratch.upper = 0xE141F801u;
    for (i = 0; i < sizeof *value; ++i) raw[i] = 0xCC;
    value->cb = (DWORD)sizeof *value;
    SetLastError(MARK);
    result = (DWORD)fn(hwnd, value);
    error = GetLastError();
    for (i = sizeof(DWORD); i < sizeof *value; ++i) if (raw[i] != 0xCC) ++changed;
    line("winfo.scope", scope);
    line("winfo.ret", result);
    line("winfo.error", error);
    line("winfo.cb", value->cb);
    line("winfo.payload.changed", changed);
    line("winfo.guard.ok", (DWORD)(windowinfo_scratch.lower == 0x7F8392A1u && windowinfo_scratch.upper == 0xE141F801u));
    if (result == 0) return;

    line("winfo.window.left", (DWORD)value->win.left);
    line("winfo.window.top", (DWORD)value->win.top);
    line("winfo.window.right", (DWORD)value->win.right);
    line("winfo.window.bottom", (DWORD)value->win.bottom);
    line("winfo.client.left", (DWORD)value->client.left);
    line("winfo.client.top", (DWORD)value->client.top);
    line("winfo.client.right", (DWORD)value->client.right);
    line("winfo.client.bottom", (DWORD)value->client.bottom);
    line("winfo.style", value->style);
    line("winfo.ex_style", value->ex_style);
    line("winfo.status", value->status);
    line("winfo.border_x", value->border_x);
    line("winfo.border_y", value->border_y);
    line("winfo.atom.class", (DWORD)(value->atom == atom));
    line("winfo.creator", (DWORD)value->creator);
}

static void windowinfo_probe(HWND hwnd, ATOM atom) {
    HINSTANCE user;
    WindowInfoFn fn;
    DWORD error;
    line("winfo.ready", (DWORD)(hwnd != NULL && atom != 0));
    if (hwnd == NULL || atom == 0) return;
    user = GetModuleHandleA("user32.dll");
    line("winfo.module", (DWORD)(user != NULL));
    if (user == NULL) return;
    SetLastError(MARK);
    fn = (WindowInfoFn)GetProcAddress(user, "GetWindowInfo");
    error = GetLastError();
    line("winfo.resolved", (DWORD)(fn != NULL));
    line("winfo.resolve.error", error);
    if (fn == NULL) return;

    record_windowinfo(fn, hwnd, atom, 1);
    record_windowinfo(fn, NULL, atom, 2);
    line("winfo.complete", 2);
}

void entry(void) {
    WNDCLASSA wc;
    HINSTANCE instance;
    HWND window;
    RECT rect;
    POINT point;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("frame: start\r\n");
    instance = GetModuleHandleA(NULL);

    metric("metric.cxscreen", 0);
    metric("metric.cyscreen", 1);
    metric("metric.cxscreen.again", 0);
    metric("metric.cxvscroll", 2);
    metric("metric.cyborder", 6);
    metric("metric.cxborder", 5);
    metric("metric.cycaption", 4);
    metric("metric.cxfixedframe", 7);
    metric("metric.cyfixedframe", 8);
    metric("metric.cxicon", 11);
    metric("metric.cyicon", 12);
    metric("metric.cxcursor", 13);
    metric("metric.cycursor", 14);
    metric("metric.cymenu", 15);
    metric("metric.cxmin", 28);
    metric("metric.cymin", 29);
    metric("metric.cxframe", 32);
    metric("metric.cyframe", 33);
    metric("metric.cxmintrack", 34);
    metric("metric.cymintrack", 35);
    metric("metric.cxedge", 45);
    metric("metric.cyedge", 46);
    metric("metric.cxmaxtrack", 59);
    metric("metric.cymaxtrack", 60);
    metric("metric.cxmaximized", 61);
    metric("metric.cymaximized", 62);
    metric("metric.cxpaddedborder", 92);
    metric("metric.outside", 9999);
    metric("metric.negative", -1);

    adjust("adjust.sdl", WS_SDL, FALSE, 0);
    adjust("adjust.sdl.menu", WS_SDL, TRUE, 0);
    adjust("adjust.sdl.edge", WS_SDL, FALSE, WS_EX_WINDOWEDGE);
    adjust("adjust.sdl.clientedge", WS_SDL, FALSE, WS_EX_CLIENTEDGE);
    adjust("adjust.overlappedwindow", WS_OVERLAPPEDWINDOW, FALSE, 0);
    adjust("adjust.popup", WS_POPUP, FALSE, 0);
    adjust("adjust.popup.caption", WS_POPUP | WS_CAPTION, FALSE, 0);
    adjust("adjust.overlapped", 0, FALSE, 0);
    rect.left = 10;
    rect.top = 20;
    rect.right = 30;
    rect.bottom = 40;
    SetLastError(MARK);
    put_value("adjust.short", (DWORD)AdjustWindowRect(&rect, WS_SDL, FALSE));
    put_value(" error", GetLastError());
    put_rect(" rect", &rect);
    put("\r\n");

    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeFrame";
    ATOM probe_atom = RegisterClassA(&wc);
    line("class.ok", probe_atom != 0);

    put("create.sdl: begin\r\n");
    window = CreateWindowExA(0, "SakeFrame", "sdl", WS_SDL, CW_USEDEFAULT, CW_USEDEFAULT, 0, 0, NULL, NULL, instance, NULL);
    put("create.sdl: end\r\n");
    line("create.sdl.ok", window != NULL);
    rects("sdl", window, 0);
    put("destroy.sdl: begin\r\n");
    line("destroy.sdl", (DWORD)DestroyWindow(window));

    put("create.placed: begin\r\n");
    window = CreateWindowExA(0, "SakeFrame", "placed", WS_SDL, 100, 50, 640, 480, NULL, NULL, instance, NULL);
    put("create.placed: end\r\n");
    line("create.placed.ok", window != NULL);
    rects("placed", window, 1);
    windowinfo_probe(window, probe_atom);
    put("destroy.placed: begin\r\n");
    line("destroy.placed", (DWORD)DestroyWindow(window));

    SetLastError(MARK);
    put_value("rect.gone", (DWORD)GetWindowRect(window, &rect));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    point.x = 7;
    point.y = 9;
    put_value("screen.gone", (DWORD)ClientToScreen(window, &point));
    put_value(" back", (DWORD)ScreenToClient(window, &point));
    put_value(" error", GetLastError());
    put(" ");
    put_hex((DWORD)point.x);
    put(",");
    put_hex((DWORD)point.y);
    put("\r\n");
    SetLastError(MARK);
    put_value("client.gone", (DWORD)GetClientRect(window, &rect));
    put_value(" error", GetLastError());
    put("\r\n");
    put("frame: exit\r\n");
    ExitProcess(42);
}
