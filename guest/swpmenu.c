/*
 * メニューと題名の欄のある隠れたポップアップを、SetWindowPos(HWND_NOTOPMOST, .., 旗 0) で動かして大きさを変え、
 * ShowWindow(SW_SHOW)・SetFocus で見せる縦断シナリオ (user32)。体験版 4025deebff58 (看護戦隊
 * ナースレンジャー) は CS_HREDRAW | CS_VREDRAW・追加の 4 バイト・黒いブラシのクラスで、様式 0x82CB0000 のメニューつきの
 * ウィンドウを 800x600 で作り、DirectDraw の用意の前に枠とメニューの分だけ広げて画面の中央へ動かし、用意の後で見せる。
 *
 * 作る間・動かす間・見せる間とその後に取り出すメッセージを guest/swpmove.c と同じ書き方で全て書き、答えと最後のエラー、
 * 後のウィンドウとクライアントの長方形を書く。隠れたまま同じ長方形・位置だけ・大きさだけへ動かすことも問う。
 *
 * 機械の IME で変わるもの (WM_IME_NOTIFY の時、WM_SETFOCUS の入口のエラー) と、時によって変わるもの (他のウィンドウ宛ての
 * 取り出したメッセージ、0x164) は書かない。前面を取れるかも機械によるので SetForegroundWindow は呼ばない。WM_UAHINITMENU・WM_UAHDRAWMENU は lParam の旗だけを、WM_UAHDRAWMENUITEM は旗・項目の状態・位置・長方形を書く。
 */
#include "out.h"
#include "user.h"

typedef struct {
    HWND hwnd;
    HWND after;
    int x;
    int y;
    int cx;
    int cy;
    UINT flags;
} WINDOWPOS;

IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HMENU WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI AdjustWindowRect(RECT *rect, DWORD style, BOOL menu);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);

#define WS_TRIAL 0x82CB0000u
#define HWND_NOTOPMOST ((HWND)-2)
#define MARK 1234u
#define WM_WINDOWPOSCHANGING 0x0046u
#define WM_WINDOWPOSCHANGED 0x0047u
#define WM_ERASEBKGND 0x0014u
#define WM_PAINT 0x000Fu
#define WM_ACTIVATEAPP 0x001Cu
#define WM_SETCURSOR 0x0020u
#define WM_GETOBJECT 0x003Du
#define WM_SETFOCUS 0x0007u
#define WM_INTERNAL_164 0x0164u
#define WM_IME_NOTIFY 0x0282u
#define WM_NCCREATE 0x0081u
#define SW_SHOW 5
#define BLACK_BRUSH 4

static int depth;
static HICON class_icon;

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
    if (msg >= 0xC000u || (msg == 0x007Fu && lparam != 0) || msg == WM_GETOBJECT || msg == WM_IME_NOTIFY || msg == WM_INTERNAL_164) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    entered = GetLastError();
    indent();
    put("proc");
    put_value(" msg", msg);
    if (msg != WM_SETFOCUS) {
        put_value(" error", entered);
    }
    if (msg != WM_ERASEBKGND && msg != WM_PAINT && msg != WM_SETCURSOR) {
        put_value(" wparam", wparam);
    }
    if (msg == WM_SETCURSOR) {
        put_value(" wparam_same", (HWND)wparam == hwnd);
    }
    switch (msg) {
    case WM_NCCALCSIZE:
        before = *(RECT *)lparam;
        put_rect(" before", &before);
        if (wparam != 0) {
            const WINDOWPOS *pos = *(const WINDOWPOS *const *)(lparam + 3 * sizeof(RECT));
            put_value(" pos_flags", pos->flags);
        }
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
    case WM_NCCREATE:
    case WM_CREATE:
    case WM_ERASEBKGND:
    case WM_PAINT:
        break;
    case 0x0091u:
    case 0x0093u:
        put_value(" flags", ((const DWORD *)lparam)[2]);
        break;
    case 0x0092u:
        put_value(" flags", ((const DWORD *)lparam)[14]);
        put_value(" state", ((const DWORD *)lparam)[4]);
        put_value(" position", ((const DWORD *)lparam)[15]);
        put_rect(" rect", (const RECT *)((const DWORD *)lparam + 7));
        break;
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
    if (msg == 0x007Fu) {
        put_value(" result_zero", result == 0);
        put_value(" result_class", (HICON)result == class_icon);
    } else {
        put_value(" result", (DWORD)result);
    }
    if (msg == WM_NCCALCSIZE) {
        put_rect(" after", (RECT *)lparam);
    }
    put("\r\n");
    return result;
}

static void pump(HWND window) {
    MSG msg;
    int i;
    /* 取り出す間に最後のエラーが変わるかは問わない。 */
    SetLastError(0);
    for (i = 0; i < 40 && PeekMessageA(&msg, NULL, WM_PAINT, WM_PAINT, 1); i++) {
        if (msg.message < 0xC000u && msg.hwnd == window) {
            put_value("peek", msg.message);
            put("\r\n");
        }
        depth++;
        DispatchMessageA(&msg);
        depth--;
    }
}

#include "zabove.h"
static void put_rects(const char *name, HWND window) {
    RECT got;
    put(name);
    GetWindowRect(window, &got);
    put_rect(" window", &got);
    GetClientRect(window, &got);
    put_rect(" client", &got);
    put("\r\n");
}

static void pos_call(const char *name, HWND window, int x, int y, int cx, int cy) {
    BOOL done;
    put(name);
    put(".call\r\n");
    SetLastError(MARK);
    depth++;
    done = SetWindowPos(window, HWND_NOTOPMOST, x, y, cx, cy, 0);
    depth--;
    put_value(name, (DWORD)done);
    put_value(" error", GetLastError());
    put("\r\n");
    put_rects(name, window);
}

/* 呼ぶ前に 1234 を最後のエラーにし、呼んだ後の答えと最後のエラーを書く。 */
#define CALL(name, answer)                 \
    do {                                   \
        DWORD got_;                        \
        put(name ".call\r\n");             \
        SetLastError(MARK);                \
        depth++;                           \
        got_ = (DWORD)(answer);            \
        depth--;                           \
        put_value(name, got_);             \
        put_value(" error", GetLastError()); \
        put("\r\n");                       \
    } while (0)

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    RECT want;
    HWND window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("swpmenu: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 3;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 4;
    wc.instance = module;
    class_icon = LoadIconA(NULL, (LPCSTR)32512);
    wc.icon = class_icon;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = GetStockObject(BLACK_BRUSH);
    wc.menu_name = NULL;
    wc.class_name = "SakeSwpMenu";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    put("create.call\r\n");
    depth++;
    window = CreateWindowExA(0, "SakeSwpMenu", "SakeSwpMenu", WS_TRIAL, 0, 0, 800, 600, NULL, LoadMenuA(module, "SAKESWPMENU"), module, NULL);
    depth--;
    put_value("window", window != NULL);
    put("\r\n");
    want.left = 0;
    want.top = 0;
    want.right = 640;
    want.bottom = 480;
    AdjustWindowRect(&want, WS_TRIAL, TRUE);
    put_rect("adjusted", &want);
    put("\r\n");
    pos_call("pos", window, 100, 50, want.right - want.left, want.bottom - want.top);
    above(window, "pos");
    pos_call("same", window, 100, 50, want.right - want.left, want.bottom - want.top);
    above(window, "same");
    pos_call("move", window, 120, 70, want.right - want.left, want.bottom - want.top);
    above(window, "move");
    pos_call("size", window, 120, 70, 700, 500);
    above(window, "size");
    pos_call("back", window, 100, 50, want.right - want.left, want.bottom - want.top);
    above(window, "back");
    pump(window);
    above(window, "pumped");
    CALL("show", ShowWindow(window, SW_SHOW));
    above(window, "show");
    CALL("focus", SetFocus(window) == window);
    put_rects("shown", window);
    pump(window);
    CALL("destroy", DestroyWindow(window));
    put("swpmenu: end\r\n");
    ExitProcess(42);
}
