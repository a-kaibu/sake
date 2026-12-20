/*
 * 区切りを含む資源のメニューと、メニューの項目の印を変える関数の縦断シナリオ (user32 の LoadMenuA・GetMenuState・
 * GetMenuItemID・GetSubMenu・GetMenuStringA・CheckMenuItem・EnableMenuItem・AppendMenuA・DeleteMenu)。LiLiM の
 * 体験版 (sfa11.exe) は区切りを含むメニューを LoadMenuA で読み、CheckMenuItem・EnableMenuItem・AppendMenuA・
 * DeleteMenu で変える。
 *
 * 資源は guest/menusep.rc。
 * - 読んだメニューのポップアップの各位置の状態・ID・サブメニューの有無・名前 (と答えの長さ)。
 * - CheckMenuItem と EnableMenuItem を位置 (区切り、名前の空の項目、灰色の項目、ポップアップ、範囲の外) と番号
 *   (0、11、13、無い番号、入れ子の中の番号) で呼び、答え (前の状態) とその後の状態。
 * - AppendMenuA で名前の項目、区切り (番号 0 と 21)、印つきの灰色の項目、ポップアップを足し、その後の各位置。
 * - DeleteMenu で区切りを位置で消した後の数。無いハンドル。
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "user.h"

IMPORT HMENU WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT HMENU WINAPI GetSubMenu(HMENU menu, int position);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT UINT WINAPI GetMenuItemID(HMENU menu, int position);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);
IMPORT int WINAPI GetMenuStringA(HMENU menu, UINT item, char *text, int size, UINT flags);
IMPORT DWORD WINAPI CheckMenuItem(HMENU menu, UINT item, UINT flags);
IMPORT BOOL WINAPI EnableMenuItem(HMENU menu, UINT item, UINT flags);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR id, LPCSTR text);
IMPORT BOOL WINAPI DeleteMenu(HMENU menu, UINT position, UINT flags);

#define MARK 1234u
#define MF_BYCOMMAND 0x0000u
#define MF_BYPOSITION 0x0400u
#define MF_STRING 0x0000u
#define MF_GRAYED 0x0001u
#define MF_DISABLED 0x0002u
#define MF_CHECKED 0x0008u
#define MF_POPUP 0x0010u
#define MF_SEPARATOR 0x0800u

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void items(const char *name, HMENU menu) {
    int count;
    int i;
    SetLastError(MARK);
    count = GetMenuItemCount(menu);
    put(name);
    put_value(".count", (DWORD)count);
    put_value(" error", GetLastError());
    put("\r\n");
    for (i = 0; i <= count; i++) {
        char text[16];
        int got;
        DWORD k;
        put(name);
        put_value(".at", (DWORD)i);
        SetLastError(MARK);
        put_value(" state", GetMenuState(menu, (UINT)i, MF_BYPOSITION));
        put_value(" error", GetLastError());
        SetLastError(MARK);
        put_value(" id", GetMenuItemID(menu, i));
        put_value(" error", GetLastError());
        SetLastError(MARK);
        put_value(" sub", GetSubMenu(menu, i) != NULL);
        put_value(" error", GetLastError());
        for (k = 0; k < sizeof text; k++) {
            text[k] = '#';
        }
        SetLastError(MARK);
        got = GetMenuStringA(menu, (UINT)i, text, sizeof text, MF_BYPOSITION);
        put_value(" string", (DWORD)got);
        put_value(" error", GetLastError());
        put(" text=");
        for (k = 0; k < 4; k++) {
            put_hex((DWORD)(unsigned char)text[k]);
            put(k < 3 ? "," : "");
        }
        put("\r\n");
    }
}

static void state(const char *name, HMENU menu, UINT item, UINT flags) {
    SetLastError(MARK);
    put_value(" after", GetMenuState(menu, item, flags));
    put_value(" error", GetLastError());
    put("\r\n");
    (void)name;
}

static void check(const char *name, HMENU menu, UINT item, UINT flags) {
    SetLastError(MARK);
    put(name);
    put_value(" returned", CheckMenuItem(menu, item, flags));
    put_value(" error", GetLastError());
    state(name, menu, item, flags & MF_BYPOSITION);
}

static void enable(const char *name, HMENU menu, UINT item, UINT flags) {
    SetLastError(MARK);
    put(name);
    put_value(" returned", (DWORD)EnableMenuItem(menu, item, flags));
    put_value(" error", GetLastError());
    state(name, menu, item, flags & MF_BYPOSITION);
}

static void append(const char *name, HMENU menu, UINT flags, UINT_PTR id, LPCSTR text) {
    SetLastError(MARK);
    put(name);
    put_value(" returned", (DWORD)AppendMenuA(menu, flags, id, text));
    put_value(" error", GetLastError());
    put("\r\n");
}

void entry(void) {
    HINSTANCE module;
    HMENU menu;
    HMENU popup;
    HMENU nested;
    HMENU extra;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("menusep: start\r\n");
    module = GetModuleHandleA(NULL);
    SetLastError(MARK);
    menu = LoadMenuA(module, "SEPS");
    put_value("load", menu != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    items("top", menu);
    popup = GetSubMenu(menu, 0);
    items("popup", popup);
    nested = GetSubMenu(popup, 5);
    items("nested", nested);

    check("check.sep", popup, 1, MF_BYPOSITION | MF_CHECKED);
    check("uncheck.sep", popup, 1, MF_BYPOSITION);
    check("check.empty", popup, 2, MF_BYPOSITION | MF_CHECKED);
    check("check.gray", popup, 3, MF_BYPOSITION | MF_CHECKED);
    check("check.checked", popup, 4, MF_BYPOSITION | MF_CHECKED);
    check("uncheck.checked", popup, 4, MF_BYPOSITION);
    check("check.popup", popup, 5, MF_BYPOSITION | MF_CHECKED);
    check("uncheck.popup", popup, 5, MF_BYPOSITION);
    check("check.last", popup, 6, MF_BYPOSITION | MF_CHECKED);
    check("uncheck.last", popup, 6, MF_BYPOSITION);
    check("check.outside", popup, 7, MF_BYPOSITION | MF_CHECKED);
    check("check.id0", menu, 0, MF_BYCOMMAND | MF_CHECKED);
    check("uncheck.id0", menu, 0, MF_BYCOMMAND);
    check("check.id11", menu, 11, MF_BYCOMMAND | MF_CHECKED);
    check("uncheck.id11", menu, 11, MF_BYCOMMAND);
    check("check.id14", menu, 14, MF_BYCOMMAND | MF_CHECKED);
    check("check.id15", menu, 15, MF_BYCOMMAND | MF_CHECKED);
    check("uncheck.id15", menu, 15, MF_BYCOMMAND);
    check("check.missing", menu, 999, MF_BYCOMMAND | MF_CHECKED);
    check("check.mixed", popup, 0, MF_BYPOSITION | MF_CHECKED | MF_GRAYED);
    check("check.bad", (HMENU)0x1234, 0, MF_BYPOSITION | MF_CHECKED);

    enable("gray.sep", popup, 1, MF_BYPOSITION | MF_GRAYED);
    enable("enable.sep", popup, 1, MF_BYPOSITION);
    enable("gray.text", popup, 0, MF_BYPOSITION | MF_GRAYED);
    enable("disable.text", popup, 0, MF_BYPOSITION | MF_DISABLED);
    enable("both.text", popup, 0, MF_BYPOSITION | MF_GRAYED | MF_DISABLED);
    enable("enable.text", popup, 0, MF_BYPOSITION);
    enable("enable.gray", popup, 3, MF_BYPOSITION);
    enable("gray.popup", popup, 5, MF_BYPOSITION | MF_GRAYED);
    enable("enable.popup", popup, 5, MF_BYPOSITION);
    enable("gray.top", menu, 0, MF_BYPOSITION | MF_GRAYED);
    enable("enable.top", menu, 0, MF_BYPOSITION);
    enable("gray.id12", menu, 12, MF_BYCOMMAND | MF_GRAYED);
    enable("gray.id0", menu, 0, MF_BYCOMMAND | MF_GRAYED);
    enable("enable.id0", menu, 0, MF_BYCOMMAND);
    enable("gray.outside", popup, 7, MF_BYPOSITION | MF_GRAYED);
    enable("gray.missing", menu, 999, MF_BYCOMMAND | MF_GRAYED);
    enable("gray.checkflag", popup, 4, MF_BYPOSITION | MF_GRAYED | MF_CHECKED);
    enable("enable.checkflag", popup, 4, MF_BYPOSITION);
    enable("gray.bad", (HMENU)0x1234, 0, MF_BYPOSITION | MF_GRAYED);
    items("changed", popup);

    extra = LoadMenuA(module, "SEPS");
    append("append.text", popup, MF_STRING, 20, "F");
    append("append.sep", popup, MF_SEPARATOR, 0, NULL);
    append("append.sep21", popup, MF_SEPARATOR, 21, NULL);
    append("append.marks", popup, MF_STRING | MF_GRAYED | MF_CHECKED, 22, "G");
    append("append.popup", popup, MF_POPUP, (UINT_PTR)GetSubMenu(extra, 0), "H");
    append("append.top", menu, MF_STRING, 23, "I");
    append("append.bad", (HMENU)0x1234, MF_STRING, 24, "J");
    items("appended", popup);
    items("appendtop", menu);

    SetLastError(MARK);
    put_value("delete.sep", (DWORD)DeleteMenu(popup, 1, MF_BYPOSITION));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("delete.id0", (DWORD)DeleteMenu(menu, 0, MF_BYCOMMAND));
    put_value(" error", GetLastError());
    put("\r\n");
    items("deleted", popup);
    put("menusep: end\r\n");
    ExitProcess(42);
}
