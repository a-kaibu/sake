/*
 * メニューのある隠れた VCL のフォーム (体験版 9ecf) の縦断シナリオ (user32 の InsertMenuItemA・RemoveMenu・DestroyMenu・SetMenu・
 * DrawMenuBar・EnableMenuItem・SetWindowPos と、comctl32 の FlatSB_SetScrollInfo、shell32 の DragAcceptFiles)。
 *
 * VCL の TMainMenu は、項目が変わる度に付けたままのメニューを DestroyMenu で壊し、CreateMenu と InsertMenuItemA (全ての欄の旗 0x3F、
 * サブメニューの項目にも番号) で作り直して SetMenu で付ける。フォームは WM_SIZE の中でクライアントいっぱいの子の大きさを合わせる。
 * どのウィンドウも見せない。
 */
#include "winlog.h"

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

typedef struct {
    UINT size;
    UINT mask;
    int min;
    int max;
    UINT page;
    int pos;
    int track;
} SCROLLINFO;

IMPORT HMENU WINAPI CreateMenu(void);
IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT BOOL WINAPI DestroyMenu(HMENU menu);
IMPORT BOOL WINAPI InsertMenuItemA(HMENU menu, UINT item, BOOL by_position, const MENUITEMINFO *info);
IMPORT BOOL WINAPI RemoveMenu(HMENU menu, UINT item, UINT flags);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT UINT WINAPI GetMenuItemID(HMENU menu, int position);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);
IMPORT int WINAPI GetMenuStringA(HMENU menu, UINT item, char *text, int size, UINT flags);
IMPORT HMENU WINAPI GetSubMenu(HMENU menu, int position);
IMPORT HMENU WINAPI GetMenu(HWND hwnd);
IMPORT BOOL WINAPI SetMenu(HWND hwnd, HMENU menu);
IMPORT BOOL WINAPI DrawMenuBar(HWND hwnd);
IMPORT BOOL WINAPI EnableMenuItem(HMENU menu, UINT item, UINT enable);
IMPORT DWORD WINAPI CheckMenuItem(HMENU menu, UINT item, UINT check);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI InitializeFlatSB(HWND hwnd);
IMPORT BOOL WINAPI FlatSB_SetScrollProp(HWND hwnd, UINT index, int value, BOOL redraw);
IMPORT int WINAPI FlatSB_SetScrollInfo(HWND hwnd, int bar, SCROLLINFO *info, BOOL redraw);
IMPORT BOOL WINAPI GetScrollInfo(HWND hwnd, int bar, SCROLLINFO *info);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT void WINAPI DragAcceptFiles(HWND hwnd, BOOL accept);

#define WM_SIZE 0x0005u
#define MF_BYPOSITION 0x0400u
#define WS_APPLICATION 0x84CA0000u
#define WS_FORM 0x06CF0000u
#define WS_PANEL 0x46000000u
#define SWP_PLACE 0x14u

static HWND form;
static HWND panel;

/* クライアントいっぱいに子の大きさを合わせるフォームの手続き (VCL の alClient)。 */
static LRESULT CALLBACK form_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    if (msg != WM_SIZE || panel == NULL || hwnd != form) {
        return naming_proc(hwnd, msg, wparam, lparam);
    }
    enter(hwnd, msg, wparam, lparam);
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    call_begin("align");
    call_end("align", (DWORD)SetWindowPos(panel, NULL, 0, 0, (int)(lparam & 0xFFFF), (int)((DWORD)lparam >> 16), SWP_PLACE));
    leave(hwnd, msg, lparam, result);
    return result;
}

static void add(HMENU menu, const char *text, UINT type, UINT state, UINT id, HMENU submenu, DWORD data) {
    MENUITEMINFO info;
    info.size = sizeof info;
    info.mask = 0x3F;
    info.type = type;
    info.state = state;
    info.id = id;
    info.submenu = submenu;
    info.checked = NULL;
    info.unchecked = NULL;
    info.data = data;
    info.text = (char *)text;
    info.length = 0;
    call_begin("insert");
    call_end(text, (DWORD)InsertMenuItemA(menu, 0xFFFFFFFFu, TRUE, &info));
}

static void read_item(HMENU menu, UINT item, UINT flags) {
    char text[32];
    int length;
    UINT state;
    DWORD i;
    for (i = 0; i < sizeof text; i++) {
        text[i] = 0;
    }
    SetLastError(MARK);
    length = GetMenuStringA(menu, item, text, sizeof text, flags);
    put_value("  item", item);
    put_value(" flags", flags);
    put_value(" length", (DWORD)length);
    put_value(" error", GetLastError());
    put(" text=[");
    put(text);
    put("]");
    SetLastError(MARK);
    state = GetMenuState(menu, item, flags);
    put_value(" state", state);
    put_value(" error", GetLastError());
    if (flags == MF_BYPOSITION) {
        put_value(" id", GetMenuItemID(menu, (int)item));
        put_value(" submenu", GetSubMenu(menu, (int)item) != NULL);
    }
    put("\r\n");
}

static void read_menu(const char *name, HMENU menu) {
    int count = GetMenuItemCount(menu);
    int i;
    put(name);
    put_value(" count", (DWORD)count);
    put("\r\n");
    for (i = 0; i < count; i++) {
        read_item(menu, (UINT)i, MF_BYPOSITION);
    }
}

static void set_menu(const char *name, HMENU menu) {
    call_begin(name);
    call_end(name, (DWORD)SetMenu(form, menu));
    put_value("  same", GetMenu(form) == menu);
    put("\r\n");
}

static void draw(const char *name) {
    call_begin(name);
    call_end(name, (DWORD)DrawMenuBar(form));
}

static void destroy_menu(const char *name, HMENU menu) {
    call_begin(name);
    call_end(name, (DWORD)DestroyMenu(menu));
    put_value("  same", GetMenu(form) == menu);
    put("\r\n");
}

static void place(const char *name, HWND window, HWND after, int x, int y, int cx, int cy, UINT flags) {
    call_begin(name);
    call_end(name, (DWORD)SetWindowPos(window, after, x, y, cx, cy, flags));
}

static void put_ranges(HWND window) {
    int bar;
    for (bar = 0; bar < 2; bar++) {
        SCROLLINFO info;
        BOOL ok;
        info.size = sizeof info;
        info.mask = 0x17;
        info.min = info.max = info.pos = info.track = -1;
        info.page = 0xEEEEEEEEu;
        SetLastError(MARK);
        ok = GetScrollInfo(window, bar, &info);
        put_value(bar == 0 ? "  horizontal" : "  vertical", (DWORD)ok);
        put_value(" error", GetLastError());
        put_four(" info", info.min, info.max, (int)info.page, info.pos);
        put("\r\n");
    }
}

static void scroll(const char *name, HWND window, int bar) {
    SCROLLINFO info = {sizeof(SCROLLINFO), 0x17, 0, 0, 0, 0, 0};
    call_begin(name);
    call_end(name, (DWORD)FlatSB_SetScrollInfo(window, bar, &info, TRUE));
    put_ranges(window);
}

/* フォームの様式と長方形。メニューのあるウィンドウの GWL_ID はメニューのハンドルで、実行の度に変わるので比べるだけにする。 */
static void put_form(void) {
    RECT rect;
    put_value("form style", (DWORD)GetWindowLongA(form, GWL_STYLE));
    put_value(" ex_style", (DWORD)GetWindowLongA(form, GWL_EXSTYLE));
    put_value(" id_is_menu", (HMENU)GetWindowLongA(form, GWL_ID) == GetMenu(form));
    put_value(" visible", (DWORD)IsWindowVisible(form));
    GetWindowRect(form, &rect);
    put_screen_rect(" window", &rect);
    GetClientRect(form, &rect);
    put_rect(" client", &rect);
    put("\r\n");
}

/* 平らなスクロールバーの性質 (VCL の TControlScrollBar の四つ)。 */
static void prop(UINT index, int value) {
    call_begin("prop");
    call_end("prop", (DWORD)FlatSB_SetScrollProp(form, index, value, FALSE));
}

/* 同じ番号の、サブメニューの項目・その中の項目・後の項目のどれを番号で見つけるか。 */
static void find_same_ids(void) {
    HMENU menu = CreateMenu();
    HMENU sub = CreatePopupMenu();
    HMENU nested = CreatePopupMenu();
    add(sub, "inner", 0, 0, 0x31, NULL, 0);
    add(menu, "outer of inner", 0, 0, 0x31, sub, 0);
    add(menu, "first popup", 0, 0, 0x32, CreatePopupMenu(), 0);
    add(menu, "second popup", 0, 0, 0x32, CreatePopupMenu(), 0);
    add(nested, "nested popup", 0, 0, 0x33, CreatePopupMenu(), 0);
    add(menu, "holder", 0, 0, 0x34, nested, 0);
    add(menu, "plain 32", 0, 0, 0x32, NULL, 0);
    add(menu, "plain 33", 0, 0, 0x33, NULL, 0);
    read_item(menu, 0x31, 0);
    read_item(menu, 0x32, 0);
    read_item(menu, 0x33, 0);
    read_item(menu, 0x34, 0);
    call_begin("remove.plain");
    call_end("remove.plain", (DWORD)RemoveMenu(menu, 4, MF_BYPOSITION));
    read_item(menu, 0x32, 0);
    call_begin("destroy.same");
    call_end("destroy.same", (DWORD)DestroyMenu(menu));
}

/* 番号 0x51 から `count` 個の、一つの項目を持つサブメニューの並ぶメニュー。 */
static HMENU bar_menu(int count) {
    static const char *names[] = {"&System", "&Display", "&Character", "&Forward", "&Debug", "&Window size", "&Help and more"};
    HMENU bar = CreateMenu();
    int i;
    for (i = 0; i < count; i++) {
        HMENU popup = CreatePopupMenu();
        add(popup, "&Quit", 0, 0, 0x71u + (UINT)i, NULL, 0);
        add(bar, names[i], 0, 0, 0x51u + (UINT)i, popup, 0);
    }
    return bar;
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    HWND owner;
    HMENU menu;
    HMENU popup;
    HMENU next;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("formmenu: start\r\n");
    /* プロセスで最初の一度だけの準備を済ませ、下の最後のエラーに混ぜない。 */
    GetSystemMetrics(0);
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = form_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeFormMenu";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");

    popup = CreatePopupMenu();
    add(popup, "&Text", 0, 0, 0x21, NULL, 5);
    add(popup, "-", 0x800, 0, 0x22, NULL, 6);
    add(popup, "&Radio", 0x200, 0, 0x23, NULL, 7);
    add(popup, "Radio &on\tCtrl+R", 0x200, 8, 0x24, NULL, 8);
    add(popup, "Checked", 0, 8, 0x25, NULL, 9);
    add(popup, "Grayed", 0, 3, 0x26, NULL, 10);
    add(popup, "Gray one", 0, 1, 0x27, NULL, 11);
    add(popup, "Disabled", 0, 2, 0x28, NULL, 12);
    read_menu("popup", popup);
    menu = CreateMenu();
    add(menu, "&File", 0, 0, 0x51, popup, 13);
    add(menu, "&Radio", 0x200, 0, 0x52, CreatePopupMenu(), 14);
    add(menu, "&Plain", 0, 0, 0x53, NULL, 15);
    add(menu, "&Gray", 0, 3, 0x54, CreatePopupMenu(), 16);
    read_menu("menu", menu);
    read_item(menu, 0x51, 0);
    read_item(menu, 0x52, 0);
    read_item(menu, 0x53, 0);
    read_item(menu, 0x24, 0);
    read_item(menu, 0x99, 0);
    call_begin("check.radio");
    call_end("check.radio", CheckMenuItem(popup, 0x23, 8));
    call_begin("check.text");
    call_end("check.text", CheckMenuItem(popup, 0x21, 8));
    call_begin("enable.gray");
    call_end("enable.gray", (DWORD)EnableMenuItem(menu, 0x54, 0));
    call_begin("enable.text");
    call_end("enable.text", (DWORD)EnableMenuItem(menu, 0x21, 3));
    call_begin("enable.missing");
    call_end("enable.missing", (DWORD)EnableMenuItem(menu, 0x99, 3));
    read_menu("popup", popup);
    read_menu("menu", menu);
    call_begin("remove.over");
    call_end("remove.over", (DWORD)RemoveMenu(menu, 4, MF_BYPOSITION));
    call_begin("remove.minus");
    call_end("remove.minus", (DWORD)RemoveMenu(menu, 0xFFFFFFFFu, MF_BYPOSITION));
    call_begin("remove.null");
    call_end("remove.null", (DWORD)RemoveMenu(NULL, 0, MF_BYPOSITION));
    call_begin("remove.popup");
    call_end("remove.popup", (DWORD)RemoveMenu(menu, 0, MF_BYPOSITION));
    read_menu("menu", menu);
    read_menu("popup", popup);
    call_begin("remove.first");
    call_end("remove.first", (DWORD)RemoveMenu(popup, 0, MF_BYPOSITION));
    call_begin("remove.separator");
    call_end("remove.separator", (DWORD)RemoveMenu(popup, 0, MF_BYPOSITION));
    read_menu("popup", popup);
    call_begin("destroy.popup");
    call_end("destroy.popup", (DWORD)DestroyMenu(popup));
    call_begin("destroy.menu");
    call_end("destroy.menu", (DWORD)DestroyMenu(menu));
    find_same_ids();

    owner = CreateWindowExA(0, "SakeFormMenu", "Application", WS_APPLICATION, 0x200, 0x180, 0, 0, NULL, NULL, module, NULL);
    watch(0, owner, "owner");
    logging = 1;
    call_begin("create");
    name_next(1, "form");
    form = CreateWindowExA(0x10000u, "SakeFormMenu", "Form", WS_FORM, 26, 26, 0x143, 0xE3, owner, NULL, module, NULL);
    call_end("create", form != NULL);
    call_begin("initialize");
    call_end("initialize", (DWORD)InitializeFlatSB(form));
    menu = CreateMenu();
    set_menu("setmenu.empty", menu);
    prop(0x100, 0);
    prop(0x40, 0xFFFFFF);
    prop(0x200, 0);
    prop(0x80, 0xFFFFFF);
    set_menu("setmenu.props", menu);
    call_begin("panel");
    name_next(2, "panel");
    panel = CreateWindowExA(0x10200u, "SakeFormMenu", NULL, WS_PANEL, 0, 0, 0x133, 0xBC, form, NULL, module, NULL);
    call_end("panel", panel != NULL);
    destroy_menu("destroymenu.empty", menu);
    menu = bar_menu(1);
    set_menu("setmenu.one", menu);
    draw("draw.one");
    put_form();
    put_family("panel", panel);
    for (i = 2; i <= 7; i++) {
        destroy_menu("destroymenu", menu);
        menu = bar_menu(i);
        put_value("items", (DWORD)i);
        put("\r\n");
        set_menu("setmenu", menu);
    }
    draw("draw.seven");
    put_form();
    put_family("panel", panel);
    scroll("scroll.vertical", form, 1);
    scroll("scroll.horizontal", form, 0);
    scroll("scroll.vertical.again", form, 1);
    scroll("scroll.vertical.twice", form, 1);
    scroll("scroll.horizontal.last", form, 0);
    call_begin("enable.bar");
    call_end("enable.bar", (DWORD)EnableMenuItem(menu, 0x51, 3));
    call_begin("enable.bar.again");
    call_end("enable.bar.again", (DWORD)EnableMenuItem(menu, 0x51, 3));
    call_begin("enable.bar.last");
    call_end("enable.bar.last", (DWORD)EnableMenuItem(menu, 0x57, 3));
    call_begin("enable.inside");
    call_end("enable.inside", (DWORD)EnableMenuItem(menu, 0x71, 3));
    read_menu("bar", menu);
    draw("draw.enabled");
    call_begin("enable.back");
    call_end("enable.back", (DWORD)EnableMenuItem(menu, 0x51, 0));

    place("wide", form, NULL, 26, 26, 0x334, 0xE3, SWP_PLACE);
    place("tall", form, NULL, 26, 26, 0x334, 0x297, SWP_PLACE);
    place("moved", form, NULL, 102, 26, 0x334, 0x297, SWP_PLACE);
    place("moved.again", form, NULL, 102, 28, 0x334, 0x297, SWP_PLACE);
    place("same", form, NULL, 102, 28, 0x334, 0x297, SWP_PLACE);
    place("narrow", form, NULL, 26, 26, 0x143, 0x120, SWP_PLACE);
    place("both", form, NULL, 40, 50, 0x334, 0x297, SWP_PLACE);
    put_form();
    put_family("panel", panel);
    place("panel.moved", panel, NULL, 5, 7, 0x100, 0x80, SWP_PLACE);
    place("panel.only", panel, NULL, 9, 12, 0x100, 0x80, SWP_PLACE);
    place("panel.same", panel, NULL, 9, 12, 0x100, 0x80, SWP_PLACE);
    put_family("panel", panel);
    place("panel.show", panel, NULL, 0, 0, 0, 0, 0x57u);
    put_family("panel", panel);
    place("panel.show.again", panel, NULL, 0, 0, 0, 0, 0x57u);
    place("panel.shown.size", panel, NULL, 0, 0, 0x90, 0x60, SWP_PLACE);
    place("wide.shown", form, NULL, 26, 26, 0x300, 0x200, SWP_PLACE);
    call_begin("drag");
    DragAcceptFiles(form, TRUE);
    call_end("drag", 0);
    call_begin("drag.again");
    DragAcceptFiles(form, TRUE);
    call_end("drag.again", 0);
    put_form();

    panel = NULL;
    call_begin("destroy.panel");
    call_end("destroy.panel", (DWORD)DestroyWindow(watched[2]));
    destroy_menu("destroymenu.seven", menu);
    next = CreateMenu();
    set_menu("setmenu.after", next);
    set_menu("setmenu.null", NULL);
    destroy_menu("destroymenu.after", next);
    call_begin("destroy.form");
    call_end("destroy.form", (DWORD)DestroyWindow(form));
    call_begin("destroy.owner");
    call_end("destroy.owner", (DWORD)DestroyWindow(owner));
    logging = 0;
    put("formmenu: end\r\n");
    ExitProcess(42);
}
