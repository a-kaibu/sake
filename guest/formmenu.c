/*
 * メニューの項目の全ての欄の縦断シナリオ (user32 の InsertMenuItemA・RemoveMenu・DestroyMenu・CheckMenuItem・EnableMenuItem・GetMenuState・
 * GetMenuStringA)。体験版 9ecf の VCL の TMenuItem は、全ての欄の旗 0x3F で、サブメニューの項目にも番号を付けて InsertMenuItemA で足す。
 *
 * 種類・状態・番号・サブメニューの組ごとに項目を足して読み直し、番号で見つかる項目、外した後と壊した後の答えと最後のエラーを書く。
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
IMPORT BOOL WINAPI EnableMenuItem(HMENU menu, UINT item, UINT enable);
IMPORT DWORD WINAPI CheckMenuItem(HMENU menu, UINT item, UINT check);

#define MF_BYPOSITION 0x0400u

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

void entry(void) {
    HMENU menu;
    HMENU popup;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("formmenu: start\r\n");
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

    put("formmenu: end\r\n");
    ExitProcess(42);
}
