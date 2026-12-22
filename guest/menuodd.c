/*
 * メニューの関数の、範囲の外・負の位置、メニューでない値、余分な旗、絵と区切りと持ち主が描く印の組、変わった雛形の答え・最後のエラーと項目の全ての欄。
 *
 * - position: 位置 -1 と範囲の外を、項目を読む・状態を替える・消す関数で。
 * - gone: 壊したメニューを番号で。
 * - flags: MF_BYCOMMAND と MF_BYPOSITION の他の旗。
 * - remove: RemoveMenu を番号で (サブメニューの中も)。
 * - mixed: MF_BITMAP・MF_SEPARATOR・MF_OWNERDRAW の二つ以上の組を AppendMenuA と MIIM_TYPE で。
 * - template: 名前の空の項目と、古い形の印の付いた項目の雛形。
 */
#include "menuitem.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI DestroyMenu(HMENU menu);
IMPORT BOOL WINAPI RemoveMenu(HMENU menu, UINT item, UINT flags);
IMPORT DWORD WINAPI CheckMenuItem(HMENU menu, UINT item, UINT flags);
IMPORT BOOL WINAPI EnableMenuItem(HMENU menu, UINT item, UINT flags);
IMPORT HMENU WINAPI GetSubMenu(HMENU menu, int position);
IMPORT HMENU WINAPI LoadMenuIndirectW(const void *bytes);

static void lines(void) {
    int count = GetMenuItemCount(menu);
    int i;
    for (i = 0; i < count; i++) {
        item_line((UINT)i);
    }
}

static void positions(const char *name, HMENU at, UINT item, UINT flags) {
    put(name);
    put("\r\n");
    SetLastError(MARK);
    answer("  state", GetMenuState(at, item, flags));
    SetLastError(MARK);
    answer("  id", GetMenuItemID(at, (int)item));
    SetLastError(MARK);
    answer("  sub", (DWORD)GetSubMenu(at, (int)item) != 0);
    SetLastError(MARK);
    answer("  check", CheckMenuItem(at, item, flags | 8));
    SetLastError(MARK);
    answer("  enable", (DWORD)EnableMenuItem(at, item, flags | 1));
    SetLastError(MARK);
    answer("  remove", (DWORD)RemoveMenu(at, item, flags));
    SetLastError(MARK);
    answer("  delete", (DWORD)DeleteMenu(at, item, flags));
}

static void refill(void) {
    clear();
    AppendMenuA(menu, 0, 1, "one");
    AppendMenuA(menu, 0, 2, "two");
    AppendMenuA(subs[0], 0, 3, "three");
    AppendMenuA(menu, 0x10, (UINT_PTR)subs[0], "sub");
    AppendMenuA(menu, 0, 4, "four");
}

static void mixed(const char *name, UINT kind, LPCSTR value) {
    int i;
    clear();
    SetLastError(MARK);
    answer(name, (DWORD)AppendMenuA(menu, kind, 9, value));
    lines();
    clear();
    for (i = 0; i < WORDS; i++) {
        info[i] = 0;
    }
    info[0] = 48;
    info[1] = 0x12;
    info[2] = kind;
    info[4] = 9;
    info[9] = (DWORD)value;
    SetLastError(MARK);
    answer("  info", (DWORD)InsertMenuItemA(menu, 0, 1, info));
    lines();
    AppendMenuA(menu, 0, 5, "old");
    SetLastError(MARK);
    answer("  modify", (DWORD)ModifyMenuA(menu, 1, BY_POSITION | kind, 9, value));
    lines();
}

static void loaded(const char *name, const void *bytes, DWORD size) {
    HMENU kept = menu;
    given = bytes;
    given_size = size;
    SetLastError(MARK);
    menu = LoadMenuIndirectW(bytes);
    answer(name, menu != NULL);
    if (menu != NULL) {
        lines();
        DestroyMenu(menu);
    }
    menu = kept;
}

void entry(void) {
    static const WCHAR old[] = {
        0, 0,
        0x0001, 21, 0,
        0x0008, 22, 0,
        0x0800, 23, 0,
        0x0800, 24, 'a', 0,
        0x0100, 25, 'b', 0,
        0x0200, 26, 'c', 0,
        0x0060, 27, 'd', 0,
        0x0010, 0, 0x0080, 28, 'e', 0,
        0x0081, 29, 'f', 0,
    };
    /* 項目は 4 バイトの境から: 種類・状態・番号・印・名前。 */
    static const WCHAR extended[] = {
        1, 4, 0, 0,
        0, 0, 0, 0, 31, 0, 0, 0,
        0x0200, 0, 8, 0, 32, 0, 0, 0,
        0x0040, 0, 0, 0, 33, 0, 0, 0,
        0x0800, 0, 0, 0, 34, 0, 0, 'a', 0, 0,
        0x0100, 0, 0, 0, 35, 0, 0, 'b', 0, 0,
        0, 0, 0, 0, 36, 0, 0x80, 'c', 0, 0,
    };
    static const char text[] = "x";
    HMENU gone;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    prepare();
    refill();
    positions("position.minus", menu, 0xFFFFFFFFu, BY_POSITION);
    positions("position.outside", menu, 4, BY_POSITION);
    lines();
    gone = CreatePopupMenu();
    DestroyMenu(gone);
    positions("gone.command", gone, 1, 0);
    positions("gone.position", gone, 0, BY_POSITION);
    refill();
    positions("flags.state", menu, 1, BY_POSITION | 0x80);
    lines();
    refill();
    positions("flags.high", menu, 1, BY_POSITION | 0x10000);
    lines();
    refill();
    positions("remove.command", menu, 2, 0);
    lines();
    refill();
    positions("remove.nested", menu, 3, 0);
    put_hex((DWORD)GetMenuItemCount(subs[0]));
    put("\r\n");
    refill();
    positions("remove.popup", menu, (UINT)subs[0], 0);
    put_hex((DWORD)IsMenu(subs[0]));
    put("\r\n");
    mixed("mixed.bitmap.separator", 0x0804, (LPCSTR)bitmaps[0]);
    mixed("mixed.bitmap.drawn", 0x0104, (LPCSTR)bitmaps[0]);
    given = text;
    given_size = sizeof text;
    mixed("mixed.separator.drawn", 0x0900, text);
    given_size = 0;
    mixed("mixed.all", 0x0904, (LPCSTR)bitmaps[0]);
    loaded("template.old", old, sizeof old);
    loaded("template.extended", extended, sizeof extended);
    put("menuodd: exit\r\n");
    ExitProcess(42);
}
