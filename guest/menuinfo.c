/*
 * メニューの項目を書き換える SetMenuItemInfoA の縦断シナリオ: MIIM_SUBMENU・MIIM_TYPE・MIIM_TYPE | MIIM_STATE。
 * 体験版 a3fd は、CreatePopupMenu と AppendMenuA で作ったポップアップを資源のメニューの番号の項目へ MIIM_SUBMENU で
 * つなぎ、その項目の名前を MIIM_TYPE で、名前と灰色の状態を MIIM_TYPE | MIIM_STATE (fState は 0 か 3) で書き換える。
 *
 * 資源は guest/menuinfo.rc。変えた項目を、番号と位置の GetMenuState・GetMenuItemID・GetSubMenu・GetMenuStringA で読む。
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "user.h"

typedef struct {
    UINT size;
    UINT mask;
    UINT type;
    UINT state;
    UINT id;
    HMENU sub;
    void *checked;
    void *unchecked;
    DWORD data;
    const char *text;
    UINT text_length;
} MENUITEMINFOA;

IMPORT HMENU WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT id, LPCSTR text);
IMPORT HMENU WINAPI GetSubMenu(HMENU menu, int position);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);
IMPORT UINT WINAPI GetMenuItemID(HMENU menu, int position);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT int WINAPI GetMenuStringA(HMENU menu, UINT item, char *text, int size, UINT flags);
IMPORT BOOL WINAPI SetMenuItemInfoA(HMENU menu, UINT item, BOOL by_position, const MENUITEMINFOA *info);

#define WS_FRAMED 0x02CA0000u
#define MARK 1234u
#define BYPOSITION 0x0400u
#define MIIM_STATE 0x1u
#define MIIM_SUBMENU 0x4u
#define MIIM_TYPE 0x10u

static DWORD messages;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    messages++;
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void field(const char *name, DWORD value) {
    put(name);
    put_hex(value);
}

/* 項目の番号と位置での見え方。 */
static void show(const char *name, HMENU menu, UINT item, UINT flags) {
    char text[32];
    int length;
    text[0] = 0;
    put(name);
    SetLastError(MARK);
    field(" state=", GetMenuState(menu, item, flags));
    length = GetMenuStringA(menu, item, text, sizeof text, flags);
    field(" length=", (DWORD)length);
    put(" text=");
    put(text);
    field(" error=", GetLastError());
    put("\r\n");
}

static void place(const char *name, HMENU menu, int position, HMENU expected) {
    HMENU sub;
    put(name);
    SetLastError(MARK);
    field(" id=", GetMenuItemID(menu, position));
    sub = GetSubMenu(menu, position);
    field(" sub=", sub != NULL);
    field(" expected=", sub == expected);
    field(" error=", GetLastError());
    put("\r\n");
}

static void set(const char *name, HMENU menu, UINT item, UINT mask, UINT state, HMENU sub, const char *text) {
    MENUITEMINFOA info;
    unsigned char *bytes = (unsigned char *)&info;
    BOOL result;
    DWORD i;
    for (i = 0; i < sizeof info; i++) {
        bytes[i] = 0;
    }
    info.size = sizeof info;
    info.mask = mask;
    info.state = state;
    info.sub = sub;
    info.text = text;
    messages = 0;
    SetLastError(MARK);
    result = SetMenuItemInfoA(menu, item, FALSE, &info);
    put(name);
    field("=", (DWORD)result);
    field(" error=", GetLastError());
    field(" messages=", messages);
    put("\r\n");
}

void entry(void) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    HMENU menu;
    HMENU file;
    HMENU first;
    HMENU second;
    HMENU lookup;
    HMENU inner;
    HMENU other;
    HMENU first_replaced;
    HMENU twice;
    HMENU nest;
    WNDCLASSA wc;
    HWND window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    menu = LoadMenuA(instance, "SAKEINFO");
    file = GetSubMenu(menu, 0);
    first = CreatePopupMenu();
    second = CreatePopupMenu();
    AppendMenuA(first, 0, 48001, "one");
    AppendMenuA(first, 0, 48002, "two");
    AppendMenuA(first, 0, 48003, "three");
    AppendMenuA(second, 0, 49001, "alpha");

    /* 名前と状態。 */
    set("text", first, 48001, MIIM_TYPE, 0, NULL, "uno");
    show("text.item", first, 48001, 0);
    set("text_gray", first, 48002, MIIM_TYPE | MIIM_STATE, 3, NULL, "dos");
    show("text_gray.item", first, 48002, 0);
    set("gray_text", first, 48002, MIIM_TYPE, 0, NULL, "deux");
    show("gray_text.item", first, 48002, 0);
    set("text_enable", first, 48002, MIIM_TYPE | MIIM_STATE, 0, NULL, "zwei");
    show("text_enable.item", first, 48002, 0);
    set("state_gray", first, 48003, MIIM_STATE, 3, NULL, NULL);
    show("state_gray.item", first, 48003, 0);
    set("state_gray_check", first, 48003, MIIM_STATE, 0xB, NULL, NULL);
    show("state_gray_check.item", first, 48003, 0);
    set("state_enable", first, 48003, MIIM_STATE, 0, NULL, NULL);
    show("state_enable.item", first, 48003, 0);
    set("text.empty", first, 48003, MIIM_TYPE, 0, NULL, "");
    show("text.empty.item", first, 48003, 0);
    set("text.missing", first, 12345, MIIM_TYPE, 0, NULL, "none");

    /* 番号の項目へサブメニューをつなぐ。 */
    place("sub.before", file, 1, NULL);
    set("sub", menu, 40110, MIIM_SUBMENU, 0, first, NULL);
    place("sub.after", file, 1, first);
    show("sub.by_id", menu, 40110, 0);
    show("sub.by_position", file, 1, BYPOSITION);
    show("sub.inner", menu, 48002, 0);
    line("sub.count", (DWORD)GetMenuItemCount(file));
    set("sub.checked", menu, 40111, MIIM_SUBMENU, 0, second, NULL);
    place("sub.checked.after", file, 2, second);
    show("sub.checked.by_id", menu, 40111, 0);
    show("sub.checked.by_position", file, 2, BYPOSITION);
    set("sub.missing", menu, 40186, MIIM_SUBMENU, 0, second, NULL);
    set("sub.text", menu, 40110, MIIM_TYPE, 0, NULL, "joined");
    show("sub.text.by_position", file, 1, BYPOSITION);
    set("sub.inner_text", menu, 48001, MIIM_TYPE | MIIM_STATE, 3, NULL, "deep");
    show("sub.inner_text.item", first, 48001, 0);
    set("sub.gray", menu, 40110, MIIM_STATE, 3, NULL, NULL);
    show("sub.gray.by_position", file, 1, BYPOSITION);
    set("sub.enable", menu, 40110, MIIM_STATE, 0, NULL, NULL);
    show("sub.enable.by_position", file, 1, BYPOSITION);

    /* 同じ番号が、つないだ項目・その中・後の項目にあるとき、番号で見つかるもの。 */
    lookup = CreatePopupMenu();
    inner = CreatePopupMenu();
    other = CreatePopupMenu();
    AppendMenuA(lookup, 0, 100, "outer");
    AppendMenuA(lookup, 0, 100, "later");
    AppendMenuA(lookup, 0, 101, "last");
    AppendMenuA(lookup, 0x800, 102, NULL);
    AppendMenuA(inner, 0, 200, "inside");
    AppendMenuA(other, 0, 201, "other");
    set("dup.link", lookup, 100, MIIM_SUBMENU, 0, inner, NULL);
    show("dup.later", lookup, 100, 0);
    set("dup.later.text", lookup, 100, MIIM_TYPE, 0, NULL, "found");
    show("dup.outer", lookup, 0, BYPOSITION);
    show("dup.next", lookup, 1, BYPOSITION);
    AppendMenuA(inner, 0, 100, "within");
    show("dup.within", lookup, 100, 0);
    set("only.link", lookup, 101, MIIM_SUBMENU, 0, other, NULL);
    AppendMenuA(other, 0, 101, "nested");
    show("only.nested", lookup, 101, 0);
    twice = CreatePopupMenu();
    AppendMenuA(twice, 0, 300, "one");
    AppendMenuA(twice, 0, 300, "two");
    set("twice.first", twice, 300, MIIM_SUBMENU, 0, CreatePopupMenu(), NULL);
    set("twice.second", twice, 300, MIIM_SUBMENU, 0, CreatePopupMenu(), NULL);
    place("twice.second.after", twice, 1, GetSubMenu(twice, 1));
    show("twice.found", twice, 300, 0);
    nest = CreatePopupMenu();
    AppendMenuA(nest, 0, 300, "low");
    AppendMenuA(twice, 0, 301, "high");
    AppendMenuA(twice, 0, 300, "end");
    set("nest.outer", twice, 301, MIIM_SUBMENU, 0, nest, NULL);
    set("nest.inner", nest, 300, MIIM_SUBMENU, 0, CreatePopupMenu(), NULL);
    show("nest.found", twice, 300, 0);

    /* つなぎ直し。 */
    set("deep.state", lookup, 201, MIIM_STATE, 0, NULL, NULL);
    set("state.one", other, 201, MIIM_STATE, 1, NULL, NULL);
    show("state.one.item", other, 201, 0);
    set("state.two", other, 201, MIIM_STATE, 2, NULL, NULL);
    show("state.two.item", other, 201, 0);
    set("order.link", other, 201, MIIM_SUBMENU, 0, CreatePopupMenu(), NULL);
    show("order.empty", other, 201, 0);
    set("order.again", other, 201, MIIM_SUBMENU, 0, GetSubMenu(other, 0), NULL);
    place("order.again.after", other, 0, GetSubMenu(other, 0));
    first_replaced = GetSubMenu(other, 0);
    set("order.replace", other, 201, MIIM_SUBMENU, 0, CreatePopupMenu(), NULL);
    line("order.replaced.count", (DWORD)GetMenuItemCount(first_replaced));
    set("order.not_menu", other, 201, MIIM_SUBMENU, 0, first_replaced, NULL);
    place("order.not_menu.after", other, 0, NULL);

    /* 区切り。 */
    set("bar.state", lookup, 102, MIIM_STATE, 0, NULL, NULL);
    show("bar.state.item", lookup, 102, 0);
    set("bar.checked", lookup, 102, MIIM_STATE, 8, NULL, NULL);
    show("bar.checked.item", lookup, 102, 0);
    set("bar.cleared", lookup, 102, MIIM_STATE, 0, NULL, NULL);
    show("bar.cleared.item", lookup, 102, 0);
    set("bar.text", lookup, 102, MIIM_TYPE, 0, NULL, "word");
    show("bar.text.item", lookup, 102, 0);
    AppendMenuA(lookup, 0x800, 103, NULL);
    set("bar.text_state", lookup, 103, MIIM_TYPE | MIIM_STATE, 0, NULL, "plain");
    show("bar.text_state.item", lookup, 103, 0);
    AppendMenuA(lookup, 0x800, 104, NULL);
    set("bar.link", lookup, 104, MIIM_SUBMENU, 0, CreatePopupMenu(), NULL);
    show("bar.link.item", lookup, 5, BYPOSITION);
    place("bar.link.after", lookup, 5, NULL);
    show("bar.linked", lookup, 104, 0);
    set("bar.unlink", lookup, 104, MIIM_SUBMENU, 0, NULL, NULL);
    show("bar.unlink.item", lookup, 5, BYPOSITION);
    place("bar.unlink.after", lookup, 5, NULL);

    /* ウィンドウのメニューの、ポップアップの中の項目。 */
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeMenuInfo";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeMenuInfo", "menuinfo", WS_FRAMED, 10, 10, 300, 200, NULL, menu, instance, NULL);
    line("window", window != NULL);
    set("window.text", menu, 48001, MIIM_TYPE | MIIM_STATE, 0, NULL, "window");
    show("window.text.item", menu, 48001, 0);
    set("window.unlink", menu, 40111, MIIM_SUBMENU, 0, NULL, NULL);
    place("window.unlink.after", file, 2, NULL);
    show("window.unlink.item", menu, 40111, 0);
    line("unlinked.count", (DWORD)GetMenuItemCount(second));
    set("window.link", menu, 40112, MIIM_SUBMENU, 0, second, NULL);
    line("linked.count", (DWORD)GetMenuItemCount(second));
    DestroyWindow(window);
    line("destroyed.first", (DWORD)GetMenuItemCount(first));
    line("destroyed.second", (DWORD)GetMenuItemCount(second));
    put("menuinfo: exit\r\n");
    ExitProcess(42);
}
