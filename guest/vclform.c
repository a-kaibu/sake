/*
 * 吉里吉里 (Borland の VCL) のフォームの作り方の縦断シナリオ (user32 の CreateMenu・DestroyMenu・SetMenu・DrawMenuBar・
 * SetWindowPos・GetSystemMenu・WM_SETICON)。体験版 9ecf は、隠れたアプリケーションのウィンドウを持ち主にして
 * 拡張の様式 WS_EX_TOOLWINDOW・様式 0x06C80000 のフォームと、拡張の様式 0x10000・様式 0x06CF0000 のフォームを作り、
 * WM_NCCREATE の中で SetMenu と GetSystemMenu を呼ぶ。作った後に WM_SETICON、SetWindowPos (HWND_TOP、旗 0x14)、
 * 様式 0x46000000 の子、空のメニューの差し替えと DrawMenuBar、項目を入れたメニューの差し替え、WM_SETICON の NULL、
 * InvalidateRect を呼び、最後にフォームを壊す。どのウィンドウも見せない。
 *
 * ウィンドウの位置は (26, 26) に決める。各呼び出しの答えと最後のエラー (前に 1234 にする)、呼び出しの間に手続きに届く
 * メッセージを入れ子の深さをつけて書く (書き方は guest/sysmenuthick.c と同じで、先頭にウィンドウの名前を足す)。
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
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);

#define WS_FIRST 0x06C80000u
#define WS_MAIN 0x06CF0000u
#define WS_INNER 0x46000000u
#define WM_GETMINMAXINFO 0x0024u
#define MARK 1234u
#define WM_WINDOWPOSCHANGING 0x0046u
#define WM_WINDOWPOSCHANGED 0x0047u
#define WM_ERASEBKGND 0x0014u
#define WM_PAINT 0x000Fu
#define WM_ACTIVATEAPP 0x001Cu
#define WM_SETCURSOR 0x0020u
#define WM_GETOBJECT 0x003Du
#define WM_NCCREATE 0x0081u
#define WM_PARENTNOTIFY 0x0210u
#define WM_SETICON 0x0080u
#define WM_GETICON 0x007Fu
#define ICON_BIG 1
#define MIIM_ID 0x0002u
#define MIIM_TYPE 0x0010u
#define MIIM_DATA 0x0020u
#define MFT_SEPARATOR 0x0800u
#define MF_BYPOSITION 0x0400u

typedef struct {
    UINT size;
    UINT mask;
    UINT type;
    UINT state;
    UINT id;
    HMENU submenu;
    void *checked;
    void *unchecked;
    DWORD data;
    char *text;
    UINT cch;
    void *item_bitmap;
} MENUITEMINFOA;

IMPORT HMENU WINAPI GetSystemMenu(HWND hwnd, BOOL revert);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT UINT WINAPI GetMenuItemID(HMENU menu, int position);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);
IMPORT int WINAPI GetMenuStringA(HMENU menu, UINT item, char *text, int size, UINT flags);
IMPORT BOOL WINAPI InsertMenuItemA(HMENU menu, UINT item, BOOL by_position, const MENUITEMINFOA *info);
IMPORT BOOL WINAPI DrawMenuBar(HWND hwnd);
IMPORT HMENU WINAPI CreateMenu(void);
IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT BOOL WINAPI DestroyMenu(HMENU menu);
IMPORT HMENU WINAPI GetMenu(HWND hwnd);
IMPORT BOOL WINAPI SetMenu(HWND hwnd, HMENU menu);
IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);
IMPORT LRESULT WINAPI SendMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);

static void call_begin(const char *name);
static void call_end(const char *name, DWORD result);

static int depth;
static int logging;
static HICON class_icon;
static HICON big_icon;
static HWND owner;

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

static int created;
static void in_create(HWND hwnd);

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    RECT before;
    DWORD entered;
    if (!logging || msg >= 0xC000u || (msg == 0x007Fu && lparam != 0) || msg == WM_GETOBJECT) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    entered = GetLastError();
    indent();
    put(hwnd == owner ? "owner" : (GetWindowLongA(hwnd, -16) & 0x40000000) != 0 ? "inner" : (GetWindowLongA(hwnd, -16) & 0x00070000) != 0 ? "main" : "first");
    put_value(" msg", msg);
    put_value(" error", entered);
    if (msg != WM_ERASEBKGND && msg != WM_PAINT && msg != WM_SETCURSOR) {
        put_value(" wparam", wparam);
    }
    if (msg == WM_SETICON) {
        put_value(" lparam_big", (HICON)lparam == big_icon);
        put_value(" lparam_null", lparam == 0);
    }
    if (msg == WM_SETCURSOR) {
        put_value(" wparam_same", (HWND)wparam == hwnd);
    }
    switch (msg) {
    case WM_NCCALCSIZE: {
        const RECT *rects = (const RECT *)lparam;
        const WINDOWPOS *pos;
        if (wparam == 0) {
            put_rect(" proposed", rects);
            break;
        }
        pos = *(const WINDOWPOS *const *)(rects + 3);
        before = rects[0];
        put_rect(" before", &before);
        put_rect(" old_window", rects + 1);
        put_rect(" old_client", rects + 2);
        put_value(" pos_flags", pos->flags);
        if ((DWORD)pos->after + 2u <= 3u) {
            put_value(" pos_after_value", (DWORD)pos->after);
        } else {
            put_value(" pos_after_self", pos->after == hwnd);
        }
        break;
    }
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
        if ((DWORD)pos->after + 2u <= 3u) {
            put_value(" after_value", (DWORD)pos->after);
        } else {
            put_value(" after_self", pos->after == hwnd);
        }
        break;
    }
    case WM_ACTIVATEAPP:
        break;
    case WM_GETMINMAXINFO:
    case WM_SETICON:
        break;
    case WM_PARENTNOTIFY:
        put_value(" lparam_set", lparam != 0);
        break;
    case WM_NCCREATE:
    case WM_CREATE:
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
    if (msg == WM_NCCREATE && hwnd != owner && created != 0) {
        in_create(hwnd);
    }
    depth--;
    indent();
    put("ret");
    put_value(" msg", msg);
    if (msg == 0x007Fu) {
        put_value(" result_zero", result == 0);
        put_value(" result_class", (HICON)result == class_icon);
        put_value(" result_big", (HICON)result == big_icon);
    } else if (msg == WM_SETICON) {
        put_value(" result_big", (HICON)result == big_icon);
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

static void put_menu(HMENU menu) {
    int count;
    int i;
    SetLastError(MARK);
    count = GetMenuItemCount(menu);
    put_value("menu count", (DWORD)count);
    put_value(" error", GetLastError());
    put("\r\n");
    for (i = 0; i < count; i++) {
        put_value("  item", (DWORD)i);
        put_value(" id", GetMenuItemID(menu, i));
        put_value(" state", GetMenuState(menu, (UINT)i, MF_BYPOSITION));
        put("\r\n");
    }
}


/* 作る途中の手順 (0 は何もしない、1 は SetMenu(NULL)、2 は空のメニューの SetMenu)。 */
static HMENU menu;

/* VCL の CreateWnd は WM_NCCREATE の中でメニューを付け、システムメニューを取る。 */
static void in_create(HWND hwnd) {
    HMENU system;
    if (created == 1) {
        call_begin("nccreate.setmenu.null");
        call_end("nccreate.setmenu.null", (DWORD)SetMenu(hwnd, NULL));
    } else {
        call_begin("nccreate.createmenu");
        menu = CreateMenu();
        call_end("nccreate.createmenu", menu != NULL);
        call_begin("nccreate.getmenu");
        call_end("nccreate.getmenu", (DWORD)GetMenu(hwnd));
        call_begin("nccreate.setmenu.empty");
        call_end("nccreate.setmenu.empty", (DWORD)SetMenu(hwnd, menu));
        call_begin("nccreate.count");
        call_end("nccreate.count", (DWORD)GetMenuItemCount(menu));
    }
    call_begin("nccreate.system");
    system = GetSystemMenu(hwnd, FALSE);
    call_end("nccreate.system", system != NULL);
    put_menu(system);
}
static void call_begin(const char *name) {
    put(name);
    put(".call\r\n");
    depth++;
    SetLastError(MARK);
}

static void call_end(const char *name, DWORD result) {
    DWORD error = GetLastError();
    depth--;
    put(name);
    put_value(" result", result);
    put_value(" error", error);
    put("\r\n");
}

static void put_rects(HWND window);

static HWND create(const char *name, DWORD ex, DWORD style, int x, int y, int cx, int cy, HWND parent) {
    HWND window;
    call_begin(name);
    window = CreateWindowExA(ex, "SakeVclForm", "", style, x, y, cx, cy, parent, NULL, GetModuleHandleA(NULL), NULL);
    call_end(name, window != NULL);
    return window;
}

static void place(const char *name, HWND window, HWND after, int x, int y, int cx, int cy, UINT flags) {
    call_begin(name);
    call_end(name, (DWORD)SetWindowPos(window, after, x, y, cx, cy, flags));
}

static void set_menu(const char *name, HWND window, HMENU next) {
    call_begin(name);
    call_end(name, (DWORD)SetMenu(window, next));
}

static void draw_menu_bar(HWND window) {
    call_begin("drawmenubar");
    call_end("drawmenubar", (DWORD)DrawMenuBar(window));
}

static void destroy_menu(const char *name, HMENU gone) {
    call_begin(name);
    call_end(name, (DWORD)DestroyMenu(gone));
}

static void set_icon(const char *name, HWND window, WPARAM kind, HICON icon) {
    LRESULT old;
    call_begin(name);
    old = SendMessageA(window, WM_SETICON, kind, (LPARAM)icon);
    call_end(name, (HICON)old == big_icon ? 1 : old == 0 ? 0 : 2);
}

static void fill(MENUITEMINFOA *info, UINT id, char *text) {
    info->size = sizeof *info;
    info->mask = MIIM_ID | MIIM_TYPE;
    info->type = 0;
    info->state = 0;
    info->id = id;
    info->submenu = NULL;
    info->checked = NULL;
    info->unchecked = NULL;
    info->data = 0;
    info->text = text;
    info->cch = 0;
    info->item_bitmap = NULL;
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    HWND first;
    HWND form;
    HWND inner;
    HMENU old;
    HMENU popup;
    MENUITEMINFOA info;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("vclform: start\r\n");
    module = GetModuleHandleA(NULL);
    class_icon = LoadIconA(NULL, (LPCSTR)32512);
    big_icon = LoadIconA(NULL, (LPCSTR)32513);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeVclForm";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    owner = CreateWindowExA(0, "SakeVclForm", "SakeVclForm", 0x84CA0000u, 0x200, 0x180, 0, 0, NULL, NULL, module, NULL);
    put_value("owner", owner != NULL);
    put("\r\n");
    logging = 1;
    set_icon("owner.seticon", owner, ICON_BIG, big_icon);
    created = 1;
    first = create("first", 0x80u, WS_FIRST, 26, 26, 0x140, 0xF0, owner);
    put_rects(first);
    set_icon("first.seticon", first, ICON_BIG, big_icon);
    place("first.pos", first, NULL, 0x1A, 0x1A, 0x93, 0xF0, 0x14u);
    place("first.pos.again", first, NULL, 0x1A, 0x1A, 0x140, 0x3D, 0x14u);
    place("first.pos.same", first, NULL, 0x1A, 0x1A, 0x140, 0x3D, 0x14u);
    put_rects(first);
    place("owner.pos", owner, NULL, 0, 0, 0, 0, 0x57u);
    created = 2;
    form = create("main", 0x10000u, WS_MAIN, 26, 26, 0x143, 0xE3, owner);
    put_rects(form);
    set_icon("main.seticon", form, ICON_BIG, big_icon);
    created = 0;
    inner = create("inner", 0x10200u, WS_INNER, 0, 0, 0x13B, 0xC8, form);
    put_rects(inner);
    place("inner.pos", inner, NULL, 0, 0, 0, 0, 0x13u);
    place("inner.pos.bottom", inner, (HWND)1, 0, 0, 0, 0, 0x13u);
    old = menu;
    destroy_menu("menu.destroy.attached", old);
    call_begin("getmenu.destroyed");
    call_end("getmenu.destroyed", GetMenu(form) == old);
    menu = CreateMenu();
    set_menu("menu.empty", form, menu);
    draw_menu_bar(form);
    set_menu("menu.empty.again", form, menu);
    draw_menu_bar(form);
    set_menu("menu.null", form, NULL);
    draw_menu_bar(form);
    destroy_menu("menu.destroy", menu);
    destroy_menu("menu.destroy.again", menu);
    call_begin("count.destroyed");
    call_end("count.destroyed", (DWORD)GetMenuItemCount(menu));
    menu = CreateMenu();
    popup = CreatePopupMenu();
    put_menu(popup);
    fill(&info, 7, "SakeItem");
    call_begin("popup.insert");
    call_end("popup.insert", (DWORD)InsertMenuItemA(popup, 0xFFFFFFFFu, TRUE, &info));
    put_menu(popup);
    set_menu("menu.other.empty", form, menu);
    draw_menu_bar(form);
    destroy_menu("popup.destroy", popup);
    set_menu("menu.null.last", form, NULL);
    destroy_menu("menu.destroy.last", menu);
    set_icon("main.seticon.null", form, ICON_BIG, NULL);
    draw_menu_bar(form);
    place("main.pos", form, NULL, 30, 40, 0x188, 0x161, 0x14u);
    put_rects(form);
    put_rects(inner);
    call_begin("invalidate");
    call_end("invalidate", (DWORD)InvalidateRect(form, NULL, TRUE));
    call_begin("invalidate.inner");
    call_end("invalidate.inner", (DWORD)InvalidateRect(inner, NULL, TRUE));
    logging = 0;
    SetLastError(MARK);
    put_value("destroy", (DWORD)DestroyWindow(form));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("destroy.first", (DWORD)DestroyWindow(first));
    put_value(" error", GetLastError());
    put("\r\n");
    put("vclform: end\r\n");
    ExitProcess(42);
}

static void put_rects(HWND window) {
    RECT got;
    SetLastError(MARK);
    GetWindowRect(window, &got);
    put_rect("rects window", &got);
    put_value(" error", GetLastError());
    SetLastError(MARK);
    GetClientRect(window, &got);
    put_rect(" client", &got);
    put_value(" error", GetLastError());
    put("\r\n");
}
