/*
 * 隠れた重なるウィンドウの大きさ・スクロールバーの範囲・フォントを決める縦断シナリオ (user32 の SetWindowPos (0x14)・SetScrollInfo・
 * WM_SETFONT・WM_SETICON の既定の処理)。体験版 c02c の Inno Setup の子 trial.tmp (Delphi の TMainForm) は、作った直後に縦横の SetScrollInfo
 * (SIF_ALL、範囲 0..0、1 ページがクライアントの大きさ + 1)、WM_SETFONT、SetWindowPos(NULL, .., SWP_NOZORDER | SWP_NOACTIVATE) を
 * 隠れたまま順に呼ぶ。それぞれの間に届くメッセージ、答え、最後のエラー (前に 1234 にする)、後の長方形と様式を書く。範囲がページを
 * 超える SetScrollInfo (スクロールバーが現れる) と GetScrollInfo の答えも書く。
 */
#include "out.h"
#include "gdi.h"

typedef struct {
    HWND hwnd;
    HWND after;
    int x;
    int y;
    int cx;
    int cy;
    UINT flags;
} WINDOWPOS;

typedef struct {
    UINT size;
    UINT mask;
    int min;
    int max;
    UINT page;
    int pos;
    int track;
} SCROLLINFO;

IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT int WINAPI SetScrollInfo(HWND hwnd, int bar, const SCROLLINFO *info, BOOL redraw);
IMPORT BOOL WINAPI GetScrollInfo(HWND hwnd, int bar, SCROLLINFO *info);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);

#define WS_FORM 0x06CF0000u
#define MARK 1234u
#define WM_WINDOWPOSCHANGING 0x0046u
#define WM_WINDOWPOSCHANGED 0x0047u
#define WM_ERASEBKGND 0x0014u
#define WM_PAINT 0x000Fu
#define WM_ACTIVATEAPP 0x001Cu
#define WM_SETCURSOR 0x0020u
#define WM_GETOBJECT 0x003Du
#define WM_SETFONT 0x0030u
#define WM_SETICON 0x0080u
#define WM_NCCREATE 0x0081u
#define WM_KILLFOCUS 0x0008u
#define WM_DWMNCRENDERINGCHANGED 0x031Fu

static int depth;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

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

static void indent(void) {
    int i;
    for (i = 0; i < depth; i++) {
        put("  ");
    }
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    RECT before;
    DWORD entered;
    if (msg >= 0xC000u || (msg == 0x007Fu && lparam != 0) || msg == WM_GETOBJECT || msg == WM_DWMNCRENDERINGCHANGED) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    entered = GetLastError();
    indent();
    put("proc");
    put_value(" msg", msg);
    put_value(" error", entered);
    if (msg == WM_SETFONT) {
        put_value(" wparam_given", wparam != 0);
    } else if (msg != WM_ERASEBKGND && msg != WM_PAINT && msg != WM_SETCURSOR) {
        put_value(" wparam", wparam);
    }
    if (msg == WM_SETCURSOR) {
        put_value(" wparam_same", (HWND)wparam == hwnd);
    }
    switch (msg) {
    case WM_NCCALCSIZE:
        before = *(RECT *)lparam;
        put_rect(" before", &before);
        break;
    case WM_WINDOWPOSCHANGING:
    case WM_WINDOWPOSCHANGED: {
        const WINDOWPOS *pos = (const WINDOWPOS *)lparam;
        put_value(" pos", (DWORD)pos->x);
        put(",");
        put_hex((DWORD)pos->y);
        put(",");
        put_hex((DWORD)pos->cx);
        put(",");
        put_hex((DWORD)pos->cy);
        put_value(" flags", pos->flags);
        put_value(" after", pos->after == NULL ? 0u : (pos->after == hwnd ? 1u : 2u));
        break;
    }
    case WM_ACTIVATEAPP:
        break;
    case WM_SETICON:
        put_value(" lparam_given", lparam != 0);
        break;
    case WM_NCCREATE:
    case WM_CREATE:
        break;
    case 0x0024u:
    case WM_ERASEBKGND:
    case WM_PAINT:
    case 0x0094u:
    case 0x0095u:
        break;
    default:
        if (msg != WM_NCCALCSIZE) {
            put_value(" lparam", (DWORD)lparam);
        }
        break;
    }
    put("\r\n");
    depth++;
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    depth--;
    indent();
    put("ret");
    put_value(" msg", msg);
    if (msg == 0x007Fu || msg == WM_SETICON) {
        put_value(" result_zero", result == 0);
    } else {
        put_value(" result", (DWORD)result);
    }
    if (msg == WM_NCCALCSIZE) {
        put_rect(" after", (RECT *)lparam);
    }
    put("\r\n");
    return result;
}

static void drain(HWND window) {
    MSG msg;
    int i;
    for (i = 0; i < 40 && PeekMessageA(&msg, NULL, 0, 0, 1); i++) {
        if (msg.message < 0xC000u && msg.message != WM_DWMNCRENDERINGCHANGED) {
            put_value("peek", msg.message);
            put_value(" same", msg.hwnd == window);
            put("\r\n");
        }
        depth++;
        DispatchMessageA(&msg);
        depth--;
    }
}

static void place(HWND window) {
    RECT got;
    GetWindowRect(window, &got);
    put_rect("window", &got);
    GetClientRect(window, &got);
    put_rect(" client", &got);
    put_value(" style", (DWORD)GetWindowLongA(window, -16));
    put("\r\n");
}

static void done(const char *name, DWORD got) {
    DWORD error = GetLastError();
    depth--;
    put_value(name, got);
    put_value(" error", error);
    put("\r\n");
}

static void begin(const char *name) {
    put(name);
    put("\r\n");
    depth++;
    SetLastError(MARK);
}

static void range(HWND window, const char *name, int bar, UINT mask, int max, UINT page, int pos) {
    SCROLLINFO info;
    info.size = sizeof(info);
    info.mask = mask;
    info.min = 0;
    info.max = max;
    info.page = page;
    info.pos = pos;
    info.track = 0;
    begin(name);
    done("range", (DWORD)SetScrollInfo(window, bar, &info, TRUE));
    info.mask = 0x17u;
    info.min = info.max = info.pos = info.track = -1;
    info.page = 0xFFFFFFFFu;
    SetLastError(MARK);
    depth++;
    done("asked", (DWORD)GetScrollInfo(window, bar, &info));
    put_value("info", (DWORD)info.min);
    put(",");
    put_hex((DWORD)info.max);
    put(",");
    put_hex(info.page);
    put(",");
    put_hex((DWORD)info.pos);
    put(",");
    put_hex((DWORD)info.track);
    put("\r\n");
    place(window);
}

static void move(HWND window, const char *name, int x, int y, int cx, int cy) {
    begin(name);
    done("move", (DWORD)SetWindowPos(window, NULL, x, y, cx, cy, 0x14u));
    place(window);
}

static void icon(HWND window, const char *name, WPARAM kind, HICON given) {
    begin(name);
    done("icon", SendMessageA(window, WM_SETICON, kind, (LPARAM)given) != 0);
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    HWND window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wizform: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 8;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeWizardForm";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    begin("create");
    window = CreateWindowExA(0, "SakeWizardForm", "MainForm", WS_FORM, 1, 95, 320, 240, NULL, NULL, module, NULL);
    done("created", window != NULL);
    drain(window);
    place(window);

    range(window, "range.horizontal", 0, 0x17u, 0, 0x131u, 0);
    range(window, "range.vertical", 1, 0x17u, 0, 0xCAu, 0);
    range(window, "range.horizontal.again", 0, 0x17u, 0, 0x131u, 0);
    drain(window);
    begin("font");
    done("font", (DWORD)SendMessageA(window, WM_SETFONT, (WPARAM)GetStockObject(17), 1));
    icon(window, "icon.big", 1, LoadIconA(NULL, (LPCSTR)32512));
    icon(window, "icon.small", 0, LoadIconA(NULL, (LPCSTR)32513));
    icon(window, "icon.gone", 1, NULL);
    icon(window, "icon.none", 1, NULL);
    drain(window);
    move(window, "move.narrow", 1, 95, 0x91, 240);
    drain(window);
    range(window, "range.narrow", 0, 0x17u, 0, 0x82u, 0);
    move(window, "move.low", 1, 95, 0x91, 0xA8);
    move(window, "move.same", 1, 95, 0x91, 0xA8);
    move(window, "move.small", 1, 95, 16, 39);
    move(window, "move.wide", 1, 95, 600, 400);
    drain(window);

    range(window, "scroll.vertical", 1, 0x17u, 1000, 100, 0);
    range(window, "scroll.moved", 1, 0x17u, 1000, 100, 300);
    range(window, "scroll.beyond", 1, 0x17u, 1000, 100, 2000);
    range(window, "scroll.gone", 1, 0x17u, 0, 0xCAu, 0);
    range(window, "scroll.disabled", 1, 0x1Fu, 10, 100, 0);
    drain(window);
    begin("bad");
    {
        SCROLLINFO info;
        info.size = sizeof(info);
        info.mask = 0x17u;
        info.min = info.max = info.pos = info.track = 0;
        info.page = 1;
        done("bad", (DWORD)SetScrollInfo((HWND)0x1234FFF0u, 1, &info, TRUE));
    }
    begin("destroy");
    done("destroyed", (DWORD)DestroyWindow(window));
    put("wizform: end\r\n");
    ExitProcess(42);
}
