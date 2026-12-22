/*
 * 見えるフォームのメニューの行を替える縦断シナリオ (formstay.c と formbare.c) の共通の部分: 手続きの記録、メニューの組み立てと足し引き、
 * 更新の領域の書き出し。
 */
#include "paint.h"

typedef struct {
    UINT size;
    UINT mask;
    UINT type;
    UINT state;
    UINT id;
    HMENU submenu;
    HANDLE checked;
    HANDLE unchecked;
    DWORD data;
    char *text;
    UINT length;
} MENUITEMINFO;

IMPORT HMENU WINAPI CreateMenu(void);
IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT BOOL WINAPI SetMenu(HWND hwnd, HMENU menu);
IMPORT BOOL WINAPI DrawMenuBar(HWND hwnd);
IMPORT BOOL WINAPI InsertMenuItemA(HMENU menu, UINT item, BOOL by_position, const MENUITEMINFO *info);
IMPORT BOOL WINAPI EnableMenuItem(HMENU menu, UINT item, UINT enable);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT BOOL WINAPI SetCursorPos(int x, int y);
IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);
IMPORT BOOL WINAPI RemoveMenu(HMENU menu, UINT item, UINT flags);
IMPORT BOOL WINAPI DestroyMenu(HMENU menu);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);
IMPORT BOOL WINAPI GetUpdateRect(HWND hwnd, RECT *rect, BOOL erase);
IMPORT HWND WINAPI WindowFromPoint(POINT point);
IMPORT int WINAPI GetRgnBox(HRGN region, RECT *rect);
IMPORT BOOL WINAPI PtInRegion(HRGN region, int x, int y);
IMPORT DWORD WINAPI GetObjectType(HGDIOBJ object);
IMPORT int WINAPI GetClipBox(HDC dc, RECT *rect);
IMPORT HDC WINAPI CreateCompatibleDC(HDC dc);
IMPORT BOOL WINAPI DeleteDC(HDC dc);
IMPORT BOOL WINAPI SetWindowOrgEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI SetViewportOrgEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI GetWindowOrgEx(HDC dc, POINT *point);

#define MF_BYPOSITION 0x400u
#define WM_NCHITTEST 0x0084u
#define WM_UAHDRAWMENUITEM 0x0092u
#define SWP_RESIZE 0x16u
#define SWP_NOTHING 0x17u
#define HTTRANSPARENT (-1)
#define HTCLIENT 1

#define WM_SIZE 0x0005u
#define CS_DBLCLKS 8u
#define WS_APPLICATION 0x84CA0000u
#define WS_FORM 0x06CF0000u
#define WS_PANEL 0x46000000u
#define SWP_PLACE 0x14u
#define SWP_SHOW_QUIET 0x57u

static HWND owner;
static HWND form;
static HWND panel;
static HWND bare;
static int transparent;
/* 当たりを確かめる WM_NCHITTEST の届いた数 (数えるだけで書かない間は counting を立てる)。 */
static int counting;
static int hits;

/* WM_NCPAINT の領域: 箱と、フォームの左上から測った点を含むか。 */
static void put_region(HWND hwnd, HRGN region) {
    static const POINT samples[] = {{0, 0}, {2, 100}, {60, 10}, {20, 40}, {300, 40}, {9, 52}, {100, 200}};
    RECT box = {0, 0, 0, 0};
    RECT window;
    unsigned i;
    GetWindowRect(hwnd, &window);
    indent();
    put_value("region", GetObjectType(region));
    put_value(" kind", (DWORD)GetRgnBox(region, &box));
    put_rect(" box", &box);
    put(" inside=");
    for (i = 0; i < sizeof samples / sizeof samples[0]; i++) {
        put(PtInRegion(region, window.left + samples[i].x, window.top + samples[i].y) ? "1" : "0");
    }
    put("\r\n");
}

static LRESULT CALLBACK form_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    name_first(hwnd);
    if (counting && msg == WM_NCHITTEST) {
        hits++;
        return HTCLIENT;
    }
    if (unlogged(msg, lparam) || hwnd == owner) {
        return log_proc(hwnd, msg, wparam, lparam);
    }
    enter(hwnd, msg, wparam, lparam);
    switch (msg) {
    case WM_ERASEBKGND: {
        RECT box = {0, 0, 0, 0};
        indent();
        put_value("clip", (DWORD)GetClipBox((HDC)wparam, &box));
        put_rect(" box", &box);
        put("\r\n");
        result = 1;
        break;
    }
    case WM_NCPAINT:
        if (wparam != 1) {
            put_region(hwnd, (HRGN)wparam);
        }
        result = DefWindowProcA(hwnd, msg, wparam, lparam);
        break;
    case WM_PAINT: {
        PAINTSTRUCT paint;
        HDC dc = BeginPaint(hwnd, &paint);
        indent();
        put_value("dc", dc != NULL);
        put_value(" erase", (DWORD)paint.erase);
        put_rect(" paint", &paint.paint);
        put("\r\n");
        EndPaint(hwnd, &paint);
        result = 0;
        break;
    }
    case WM_UAHDRAWMENUITEM:
        /* DRAWITEMSTRUCT の itemState と、UAHMENUITEM の位置。 */
        indent();
        put_value("state", ((const DWORD *)lparam)[4]);
        put_value(" position", ((const DWORD *)lparam)[15]);
        put("\r\n");
        result = DefWindowProcA(hwnd, msg, wparam, lparam);
        break;
    case WM_NCHITTEST:
        result = transparent && hwnd == panel ? HTTRANSPARENT : HTCLIENT;
        break;
    default:
        result = DefWindowProcA(hwnd, msg, wparam, lparam);
        break;
    }
    if (msg == WM_SIZE && hwnd == form && panel != NULL) {
        call_begin("align");
        call_end("align", (DWORD)SetWindowPos(panel, NULL, 0, 0, (int)(lparam & 0xFFFF), (int)((DWORD)lparam >> 16), SWP_PLACE));
    }
    leave(hwnd, msg, lparam, result);
    return result;
}

static void add(HMENU menu, const char *text, UINT id, HMENU submenu) {
    MENUITEMINFO info = {sizeof info, 0x3F, 0, 0, 0, NULL, NULL, NULL, 0, NULL, 0};
    info.id = id;
    info.submenu = submenu;
    info.text = (char *)text;
    InsertMenuItemA(menu, 0xFFFFFFFFu, TRUE, &info);
}

/* 番号 0x51 から `count` 個の、一つの項目を持つサブメニューの並ぶメニュー。 */
static HMENU bar_menu(int count) {
    static const char *names[] = {"&System", "&Display", "&Character", "&Forward", "&Debug", "&Window size", "&Help and more"};
    HMENU bar = CreateMenu();
    int i;
    for (i = 0; i < count; i++) {
        HMENU popup = CreatePopupMenu();
        add(popup, "&Quit", 0x71u + (UINT)i, NULL);
        add(bar, names[i], 0x51u + (UINT)i, popup);
    }
    return bar;
}

static void enable(const char *name, HMENU menu, UINT id, UINT how) {
    call_begin(name);
    call_end(name, (DWORD)EnableMenuItem(menu, id, how));
    drain();
}

static void put_update(HWND hwnd) {
    RECT rect = {0, 0, 0, 0};
    put_value("  update", (DWORD)GetUpdateRect(hwnd, &rect, FALSE));
    put_rect(" rect", &rect);
    put("\r\n");
}

/* 呼び出しの後の、更新の領域と届くメッセージ。 */
static void done(const char *name, DWORD result, HWND hwnd) {
    call_end(name, result);
    put_value("  error", GetLastError());
    put("\r\n");
    put_update(hwnd);
    drain();
}

static void set_menu(const char *name, HWND hwnd, HMENU menu) {
    call_begin(name);
    done(name, (DWORD)SetMenu(hwnd, menu), hwnd);
}

static void draw(const char *name, HWND hwnd) {
    call_begin(name);
    done(name, (DWORD)DrawMenuBar(hwnd), hwnd);
}

static void remove_item(const char *name, HWND hwnd, HMENU menu, UINT position) {
    call_begin(name);
    done(name, (DWORD)RemoveMenu(menu, position, MF_BYPOSITION), hwnd);
    put_value("  count", (DWORD)GetMenuItemCount(menu));
    put("\r\n");
}

static void insert_item(const char *name, HWND hwnd, HMENU menu, const char *text, UINT id) {
    MENUITEMINFO info = {sizeof info, 0x3F, 0, 0, 0, NULL, NULL, NULL, 0, NULL, 0};
    HMENU popup = CreatePopupMenu();
    add(popup, "&Quit", id + 0x20u, NULL);
    info.id = id;
    info.submenu = popup;
    info.text = (char *)text;
    call_begin(name);
    done(name, (DWORD)InsertMenuItemA(menu, 0xFFFFFFFFu, TRUE, &info), hwnd);
}

static void resize(const char *name, HWND hwnd, UINT flags) {
    RECT rect;
    GetWindowRect(hwnd, &rect);
    call_begin(name);
    done(name, (DWORD)SetWindowPos(hwnd, NULL, 0, 0, rect.right - rect.left, rect.bottom - rect.top, flags), hwnd);
}

/* フォームのメニューの行を、項目を足し引きしながら替える。 */
static void bar(HWND hwnd, HMENU menu) {
    HMENU other = bar_menu(2);
    HMENU empty = CreateMenu();
    draw("bar.draw", hwnd);
    enable("bar.gray", menu, 0x51, 3);
    draw("bar.draw.gray", hwnd);
    enable("bar.back", menu, 0x51, 0);
    remove_item("bar.remove", hwnd, menu, 0);
    draw("bar.draw.removed", hwnd);
    insert_item("bar.insert", hwnd, menu, "&Tail", 0x61);
    draw("bar.draw.inserted", hwnd);
    set_menu("bar.other", hwnd, other);
    set_menu("bar.same", hwnd, other);
    set_menu("bar.empty", hwnd, empty);
    insert_item("bar.first", hwnd, empty, "&First", 0x62);
    draw("bar.draw.first", hwnd);
    set_menu("bar.none", hwnd, NULL);
    draw("bar.draw.none", hwnd);
    set_menu("bar.again", hwnd, menu);
    while (GetMenuItemCount(menu) > 0) {
        remove_item("bar.clear", hwnd, menu, 0);
    }
    draw("bar.draw.cleared", hwnd);
    insert_item("bar.refill", hwnd, menu, "&Refill", 0x63);
    draw("bar.draw.refilled", hwnd);
}
