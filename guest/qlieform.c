/*
 * 持ち主つきの題名の欄のあるフォームを作り、見せ、見えるまま動かして大きさを変える縦断シナリオ。体験版 b502b06fe9f1 (QLIE、Delphi の
 * Forms の TApplication と TForm) と同じ順に呼ぶ:
 *
 * - 大きさ 0 のアプリのウィンドウ (様式 0x84CA0000) に WM_SETICON (大きいアイコン) と SetClassLongA(GCL_HICON)。
 * - それを持ち主にした隠れたフォーム (拡張 WS_EX_CONTROLPARENT、様式 0x06CA0000、クラスの様式 CS_DBLCLKS、背景なし) を作る。
 *   WM_NCCREATE の間にメニューを外す SetMenu(NULL) と GetSystemMenu・EnableMenuItem(SC_MAXIMIZE, MF_GRAYED)、WM_CREATE の間に拡張の
 *   様式を同じ値に置く SetWindowLongA と RedrawWindow。WM_SIZE が来るたびに平らなスクロールバーを置く。
 * - 隠れたフォームの大きさを SetWindowPos (0x14) で変える。
 * - アプリのウィンドウを SetWindowPos (0x57) で見せ、フォームを中央へ動かし、ShowWindow(SW_SHOWNORMAL) で見せる。
 * - 見えるフォームの WindowFromPoint、大きさと位置を変える SetWindowPos (0x14・0x16)、見える平らなスクロールバー、InvalidateRect。
 *
 * BARS_FIRST が 1 (guest/qliebars.c) なら、SetMenu の代わりに WM_NCCREATE の間に平らなスクロールバーを置き、隠れたフォームの大きさは
 * 変えない。
 */
#include "winlog.h"

#ifndef BARS_FIRST
#define BARS_FIRST 0
#endif

typedef struct {
    UINT size;
    UINT mask;
    int min;
    int max;
    UINT page;
    int pos;
    int track;
} SCROLLINFO;

IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT DWORD WINAPI SetClassLongA(HWND hwnd, int index, LONG value);
IMPORT BOOL WINAPI SetMenu(HWND hwnd, HMENU menu);
IMPORT HMENU WINAPI GetSystemMenu(HWND hwnd, BOOL revert);
IMPORT BOOL WINAPI EnableMenuItem(HMENU menu, UINT item, UINT enable);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT UINT WINAPI GetMenuItemID(HMENU menu, int position);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT BOOL WINAPI RedrawWindow(HWND hwnd, const RECT *rect, HANDLE region, UINT flags);
IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);
IMPORT HWND WINAPI WindowFromPoint(POINT point);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI GetForegroundWindow(void);
IMPORT BOOL WINAPI InitializeFlatSB(HWND hwnd);
IMPORT BOOL WINAPI FlatSB_SetScrollProp(HWND hwnd, UINT index, int value, BOOL redraw);
IMPORT int WINAPI FlatSB_SetScrollInfo(HWND hwnd, int bar, SCROLLINFO *info, BOOL redraw);
IMPORT int WINAPI FlatSB_GetScrollPos(HWND hwnd, int bar);

#define WM_SETICON 0x0080u
#define GCL_HICON (-14)
#define SC_MAXIMIZE 0xF030u
#define MF_BYPOSITION 0x400u
#define MF_GRAYED 1u

static HWND app;
static HWND form;

static void put_menu(HMENU menu) {
    int count = GetMenuItemCount(menu);
    int i;
    for (i = 0; i < count; i++) {
        indent();
        put_value("item id", GetMenuItemID(menu, i));
        put_value(" state", GetMenuState(menu, (UINT)i, MF_BYPOSITION));
        put("\r\n");
    }
}

/* 平らなスクロールバーを客領域の大きさのページで置く (Delphi の TControlScrollBar.Update。縦、横の順)。 */
static void bars(HWND hwnd, int positions) {
    int bar;
    RECT client;
    for (bar = 1; bar >= 0; bar--) {
        SCROLLINFO info = {sizeof info, 0x17, 0, 0, 0, 0, 0};
        GetClientRect(hwnd, &client);
        info.page = (UINT)(bar == 1 ? client.bottom : client.right) + 1u;
        call_begin("flat.prop");
        call_end("flat.prop", (DWORD)FlatSB_SetScrollProp(hwnd, bar == 1 ? 0x100u : 0x200u, 0, 0));
        call_begin("flat.back");
        call_end("flat.back", (DWORD)FlatSB_SetScrollProp(hwnd, bar == 1 ? 0x40u : 0x80u, 0xFFFFFF, 0));
        call_begin("flat.info");
        call_end("flat.info", (DWORD)FlatSB_SetScrollInfo(hwnd, bar, &info, -1));
        if (positions) {
            call_begin("flat.pos");
            call_end("flat.pos", (DWORD)FlatSB_GetScrollPos(hwnd, bar));
        }
    }
}

static LRESULT CALLBACK form_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    HMENU menu;
    result = naming_proc(hwnd, msg, wparam, lparam);
    if (msg == WM_SIZE && !BARS_FIRST) {
        bars(hwnd, 0);
    } else if (msg == WM_NCCREATE) {
        if (BARS_FIRST) {
            bars(hwnd, 0);
        } else {
            call_begin("menu.none");
            call_end("menu.none", (DWORD)SetMenu(hwnd, NULL));
        }
        call_begin("system");
        menu = GetSystemMenu(hwnd, 0);
        call_end("system", menu != NULL);
        put_menu(menu);
        call_begin("gray");
        call_end("gray", (DWORD)EnableMenuItem(menu, SC_MAXIMIZE, MF_GRAYED));
        call_begin("gray.again");
        call_end("gray.again", (DWORD)EnableMenuItem(menu, SC_MAXIMIZE, MF_GRAYED));
        call_begin("gray.missing");
        call_end("gray.missing", (DWORD)EnableMenuItem(menu, 0x7531u, MF_GRAYED));
        put_menu(menu);
    } else if (msg == WM_CREATE) {
        LONG ex = GetWindowLongA(hwnd, GWL_EXSTYLE);
        put_value("ex_style", (DWORD)ex);
        put("\r\n");
        call_begin("ex_style.same");
        call_end("ex_style.same", (DWORD)SetWindowLongA(hwnd, GWL_EXSTYLE, ex));
        call_begin("redraw");
        call_end("redraw", (DWORD)RedrawWindow(hwnd, NULL, NULL, 0x485u));
    }
    return result;
}

static void who(const char *name) {
    put(name);
    put_window(" active", GetActiveWindow());
    put_window(" focus", GetFocus());
    put_window(" foreground", GetForegroundWindow());
    put("\r\n");
}

static void from(const char *name, int x, int y) {
    POINT point;
    HWND answer;
    point.x = x;
    point.y = y;
    answer = WindowFromPoint(point);
    put(name);
    put_window(" window", answer);
    put("\r\n");
}

static void icons(const char *name, HWND hwnd, HICON icon) {
    WPARAM kind;
    put(name);
    logging = 0;
    for (kind = 0; kind < 3; kind++) {
        LRESULT got = SendMessageA(hwnd, 0x007Fu, kind, 0);
        put(got == 0 ? " none" : got == (LRESULT)icon ? " big" : " other");
    }
    on_screen = 1;
    logging = 1;
    put("\r\n");
}

static void place(const char *name, int x, int y, int cx, int cy, UINT flags) {
    call_begin(name);
    call_end(name, (DWORD)SetWindowPos(form, NULL, x, y, cx, cy, flags));
}

void entry(void) {
    WNDCLASSA wc = {0, form_proc, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeApp"};
    HICON icon;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("qlieform: start\r\n");
    wc.instance = GetModuleHandleA(NULL);
    wc.proc = naming_proc;
    RegisterClassA(&wc);
    wc.proc = form_proc;
    wc.style = 8;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.class_name = "SakeForm";
    RegisterClassA(&wc);
    icon = LoadIconA(NULL, (LPCSTR)32512);

    app = CreateWindowExA(0, "SakeApp", "app", 0x84CA0000u, 0x200, 0x180, 0, 0, NULL, NULL, wc.instance, NULL);
    watch(0, app, "app");
    icons("app.icons.first", app, icon);
    logging = 0;
    SetLastError(MARK);
    put_value("app.icon", (DWORD)SendMessageA(app, WM_SETICON, 1, (LPARAM)icon));
    put_value(" error", GetLastError());
    put("\r\n");
    icons("app.icons", app, icon);
    put_value("app.class_icon", SetClassLongA(app, GCL_HICON, (LONG)icon));
    put("\r\n");
    icons("app.icons.class", app, icon);
    logging = 1;

    call_begin("create");
    name_next(1, "form");
    form = CreateWindowExA(0x10000u, "SakeForm", "form", 0x06CA0000u, 0x17D, 0xEB, 0x140, 0xF0, app, NULL, wc.instance, NULL);
    call_end("create", form != NULL);
    put_family("form", form);
    call_begin("flat.initialize");
    call_end("flat.initialize", (DWORD)InitializeFlatSB(form));
    bars(form, 0);
    logging = 0;
    SendMessageA(form, WM_SETICON, 1, (LPARAM)icon);
    logging = 1;
    icons("form.icons", form, icon);
    if (!BARS_FIRST) {
        place("form.wide", 0x17D, 0xEB, 0x150, 0xF0, 0x14);
        place("form.tall", 0x17D, 0xEB, 0x150, 0x117, 0x14);
    }

    call_begin("app.show");
    call_end("app.show", (DWORD)SetWindowPos(app, NULL, 0, 0, 0, 0, 0x57));
    who("app.shown");
    place("form.center", 0x160, 0x108, BARS_FIRST ? 0x140 : 0x150, BARS_FIRST ? 0xF0 : 0x117, 0x14);
    hide_errors = 1;
    call_begin("form.show");
    call_end("form.show", (DWORD)ShowWindow(form, 1));
    who("form.shown");
    put_family("form", form);
    drain();
    if (!BARS_FIRST) {
        place("front", 0, 0, 0, 0, 3);
        place("front.away", 5, 6, 7, 8, 3);
        who("form.front");
        drain();
    }
    from("from.client", 0x200, 0x180);
    from("from.caption", 0x1C0, 0x110);
    from("from.edge", 0x160, 0x108);

    place("wide", 0x160, 0x108, 0x330, 0xF0, 0x14);
    place("wide.size", 0, 0, 0x330, 0xF0, 0x16);
    bars(form, 1);
    place("tall", 0x160, 0x108, 0x330, 0x27F, 0x14);
    place("tall.size", 0, 0, 0x330, 0x27F, 0x16);
    bars(form, 1);
    place("left", 0x70, 0x108, 0x330, 0x27F, 0x14);
    place("up", 0x70, 0x54, 0x330, 0x27F, 0x14);
    call_begin("invalidate");
    call_end("invalidate", (DWORD)InvalidateRect(form, NULL, -1));
    drain();
    place("same", 0x70, 0x54, 0x330, 0x27F, 0x14);
    call_begin("invalidate.again");
    call_end("invalidate.again", (DWORD)InvalidateRect(form, NULL, 0));
    drain();
    put_family("form", form);
    call_begin("destroy.form");
    call_end("destroy.form", (DWORD)DestroyWindow(form));
    who("form.destroyed");
    call_begin("destroy.app");
    call_end("destroy.app", (DWORD)DestroyWindow(app));
    for (i = 0; i < 2; i++) {
        drain();
    }
    put("qlieform: exit\r\n");
    ExitProcess(42);
}
