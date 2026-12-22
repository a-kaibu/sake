/*
 * 見える VCL のフォーム (体験版 9ecf) のメニューの行・大きさ・点の下のウィンドウの縦断シナリオ (user32 の SetMenu・DrawMenuBar・
 * InsertMenuItemA・RemoveMenu・SetWindowPos・WindowFromPoint と gdi32 の GetWindowOrgEx)。
 *
 * 見えるが大きさの無い持ち主の、メニューとクライアントいっぱいの子を持つ見えるフォームのメニューの行を替え、WM_NCPAINT の領域と
 * 描き直しの範囲を見る。子の無いフォームでも同じことをする。
 */
#include "winlog.h"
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
        return DefWindowProcA(hwnd, msg, wparam, lparam);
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
        result = transparent && hwnd == panel ? HTTRANSPARENT : DefWindowProcA(hwnd, msg, wparam, lparam);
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

/* フォームのクライアントの左上から測った点の下のウィンドウ。 */
static void from_point(const char *name, int x, int y) {
    POINT point = {0, 0};
    ClientToScreen(form, &point);
    point.x += x;
    point.y += y;
    call_begin(name);
    call_end(name, 0);
    put_window("  window", WindowFromPoint(point));
    put_value(" error", GetLastError());
    put("\r\n");
}

/* フォームの左上から測った点の列 (進み dx・dy) の下のウィンドウと、WM_NCHITTEST の届いた数の、同じ続きの長さ。 */
static void scan(const char *name, int x, int y, int dx, int dy, int count) {
    RECT window;
    HWND last = NULL;
    int last_hits = -1;
    int run = 0;
    int i;
    GetWindowRect(form, &window);
    counting = 1;
    put(name);
    for (i = 0; i <= count; i++) {
        POINT point = {window.left + x + i * dx, window.top + y + i * dy};
        HWND found = NULL;
        hits = -1;
        if (i < count) {
            hits = 0;
            found = WindowFromPoint(point);
        }
        if (run > 0 && (found != last || hits != last_hits)) {
            put_window(" window", last);
            put_value(" hits", (DWORD)last_hits);
            put_value(" run", (DWORD)run);
            run = 0;
        }
        last = found;
        last_hits = hits;
        run++;
    }
    counting = 0;
    put("\r\n");
}

static void put_origin(const char *name, HDC dc, POINT *point) {
    DWORD result;
    SetLastError(1234);
    result = (DWORD)GetWindowOrgEx(dc, point);
    put_value(name, result);
    put_value(" error", GetLastError());
    if (point != NULL) {
        put_value(" x", (DWORD)point->x);
        put_value(" y", (DWORD)point->y);
    }
    put("\r\n");
}

static void origins(void) {
    HDC dc = CreateCompatibleDC(NULL);
    POINT point = {77, 88};
    put_origin("origin.fresh", dc, &point);
    SetWindowOrgEx(dc, -5, 9, NULL);
    SetViewportOrgEx(dc, 30, 40, NULL);
    put_origin("origin.set", dc, &point);
    put_origin("origin.null_point", dc, NULL);
    point.x = 77;
    point.y = 88;
    put_origin("origin.null_dc", NULL, &point);
    DeleteDC(dc);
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

/* 描き直しの待ちがある間に枠を変える。 */
static void pending(HWND hwnd, HMENU menu, BOOL erase) {
    static const RECT part = {10, 20, 50, 60};
    static const RECT low = {30, 0x180, 70, 0x1B0};
    set_menu("pending.start", hwnd, menu);
    InvalidateRect(hwnd, &part, erase);
    call_begin("pending.draw");
    call_end("pending.draw", (DWORD)DrawMenuBar(hwnd));
    put_update(hwnd);
    call_begin("pending.none");
    call_end("pending.none", (DWORD)SetMenu(hwnd, NULL));
    put_update(hwnd);
    InvalidateRect(hwnd, &low, erase);
    call_begin("pending.menu");
    call_end("pending.menu", (DWORD)SetMenu(hwnd, menu));
    put_update(hwnd);
    call_begin("pending.none.again");
    call_end("pending.none.again", (DWORD)SetMenu(hwnd, NULL));
    put_update(hwnd);
    drain();
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc = {CS_DBLCLKS, form_proc, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeFormStay"};
    HMENU menu;
    HMENU bare_menu;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("formstay: start\r\n");
    GetSystemMetrics(0);
    watched_by_others = 1;
    module = GetModuleHandleA(NULL);
    wc.instance = module;
    RegisterClassA(&wc);
    SetCursorPos(5, 5);
    owner = CreateWindowExA(0, "SakeFormStay", "Application", WS_APPLICATION, 0x200, 0x180, 0, 0, NULL, NULL, module, NULL);
    watch(0, owner, "owner");
    form = CreateWindowExA(0x10000u, "SakeFormStay", "Form", WS_FORM, 26, 26, 0x284, 0x1E4, owner, NULL, module, NULL);
    watch(1, form, "form");
    menu = bar_menu(3);
    SetMenu(form, menu);
    panel = CreateWindowExA(0x10200u, "SakeFormStay", NULL, WS_PANEL, 0, 0, 0x274, 0x1A9, form, NULL, module, NULL);
    watch(2, panel, "panel");
    SetWindowPos(panel, NULL, 0, 0, 0, 0, SWP_SHOW_QUIET);
    SetWindowPos(owner, NULL, 0, 0, 0, 0, SWP_SHOW_QUIET);
    ShowWindow(form, 1);
    drain();
    logging = 1;
    resize("resize.same", form, SWP_RESIZE);
    resize("resize.nothing", form, SWP_NOTHING);
    from_point("point.panel", 0x100, 0x100);
    from_point("point.panel.edge", 0, 0);
    from_point("point.menu", 20, -10);
    from_point("point.caption", 100, -40);
    from_point("point.frame", -5, 50);
    transparent = 1;
    from_point("point.transparent", 0x100, 0x100);
    transparent = 0;
    call_begin("disable");
    call_end("disable", (DWORD)EnableWindow(panel, FALSE));
    from_point("point.disabled", 0x100, 0x100);
    call_begin("enable");
    call_end("enable", (DWORD)EnableWindow(panel, TRUE));
    drain();
    scan("scan.left", 0, 200, 1, 0, 14);
    scan("scan.right", 0x284 - 14, 200, 1, 0, 14);
    scan("scan.top", 100, 0, 0, 1, 54);
    scan("scan.top.corner", 2, 0, 0, 1, 54);
    scan("scan.bottom", 100, 0x1E4 - 14, 0, 1, 14);
    scan("scan.caption", 0, 20, 1, 0, 0x284);
    scan("scan.caption.high", 0, 4, 1, 0, 0x284);
    scan("scan.menu", 0, 40, 1, 0, 0x284);
    origins();
    bar(form, menu);
    pending(form, menu, TRUE);
    logging = 0;
    ShowWindow(form, 0);
    drain();
    bare = CreateWindowExA(0x10000u, "SakeFormStay", "Bare", WS_FORM, 26, 26, 0x284, 0x1E4, owner, NULL, module, NULL);
    watch(3, bare, "bare");
    bare_menu = bar_menu(3);
    SetMenu(bare, bare_menu);
    ShowWindow(bare, 1);
    drain();
    logging = 1;
    bar(bare, bare_menu);
    pending(bare, bare_menu, TRUE);
    pending(bare, bare_menu, FALSE);
    logging = 0;
    put("formstay: end\r\n");
    ExitProcess(42);
}
