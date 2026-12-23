/*
 * メニューの関数の旗の一ビットずつと、区切りだけの丸の印の範囲、絵の印の雛形の答え・最後のエラー。
 *
 * - bit: 旗 1 << n を足した GetMenuState・CheckMenuItem・EnableMenuItem・RemoveMenu・DeleteMenu・CheckMenuRadioItem・SetMenuItemBitmaps を、
 *   番号で (位置の旗のビットだけは位置)。項目は一つごとに作り直し、後の状態も書く。
 * - gone: 知らない旗と壊したメニューの組。
 * - separator: 区切りだけの範囲と、番号の最も小さい項目が区切りの範囲の CheckMenuRadioItem。
 * - template: MF_BITMAP の印の項目の雛形。
 */
#include "menuitem.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI DestroyMenu(HMENU menu);
IMPORT BOOL WINAPI RemoveMenu(HMENU menu, UINT item, UINT flags);
IMPORT DWORD WINAPI CheckMenuItem(HMENU menu, UINT item, UINT flags);
IMPORT BOOL WINAPI EnableMenuItem(HMENU menu, UINT item, UINT flags);
IMPORT BOOL WINAPI CheckMenuRadioItem(HMENU menu, UINT first, UINT last, UINT check, UINT flags);
IMPORT BOOL WINAPI SetMenuItemBitmaps(HMENU menu, UINT item, UINT flags, HANDLE unchecked, HANDLE checked);
IMPORT HMENU WINAPI LoadMenuIndirectW(const void *bytes);

/* 答えと最後のエラー、その後の位置 1 の項目の状態と数。 */
static void brief(DWORD got) {
    DWORD error = GetLastError();
    put(" ");
    put_hex(got);
    put(":");
    put_hex(error);
    put(":");
    put_hex(GetMenuState(menu, 1, BY_POSITION));
    put(":");
    put_hex((DWORD)GetMenuItemCount(menu));
}

static void refill(void) {
    clear();
    AppendMenuA(menu, 0, 1, "zero");
    AppendMenuA(menu, 0, 1, "one");
    AppendMenuA(menu, 0, 2, "two");
    SetLastError(MARK);
}

/* 位置 1 の項目は番号 1、番号 1 の最初の項目は位置 0。 */
static void every(const char *name, HMENU at, UINT flags) {
    put(name);
    refill();
    brief(GetMenuState(at, 1, flags));
    refill();
    brief(CheckMenuItem(at, 1, flags));
    refill();
    brief((DWORD)EnableMenuItem(at, 1, flags));
    refill();
    brief((DWORD)RemoveMenu(at, 1, flags));
    refill();
    brief((DWORD)DeleteMenu(at, 1, flags));
    refill();
    brief((DWORD)CheckMenuRadioItem(at, 1, 2, 1, flags));
    refill();
    brief((DWORD)SetMenuItemBitmaps(at, 1, flags, NULL, NULL));
    put("\r\n");
}

static void lines(HMENU at) {
    HMENU kept = menu;
    int i;
    menu = at;
    for (i = 0; i < GetMenuItemCount(at); i++) {
        item_line((UINT)i);
    }
    menu = kept;
}

static void radio(const char *name, UINT first, UINT last, UINT check, UINT flags) {
    clear();
    AppendMenuA(menu, 0x0800, 10, NULL);
    AppendMenuA(menu, 8, 12, "a");
    AppendMenuA(subs[0], 8, 11, "b");
    AppendMenuA(subs[0], 0x0800, 9, NULL);
    AppendMenuA(menu, 0x10, (UINT_PTR)subs[0], "sub");
    SetLastError(MARK);
    answer(name, (DWORD)CheckMenuRadioItem(menu, first, last, check, flags));
    lines(menu);
    lines(subs[0]);
}

static void loaded(const char *name, const void *bytes) {
    HMENU made;
    SetLastError(MARK);
    made = LoadMenuIndirectW(bytes);
    answer(name, made != NULL);
    if (made != NULL) {
        lines(made);
    }
}

void entry(void) {
    static const WCHAR old[] = {0, 0, 0x0084, 41, 'a', 0};
    static const WCHAR extended[] = {1, 4, 0, 0, 4, 0, 0, 0, 42, 0, 0x80, 'b', 0, 0};
    HMENU gone;
    UINT bit;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    prepare();
    gone = CreatePopupMenu();
    DestroyMenu(gone);
    for (bit = 0; bit < 32; bit++) {
        put_hex(bit);
        every("", menu, 1u << bit);
    }
    every("gone.high", gone, 0x10000);
    every("gone.position", gone, BY_POSITION);
    radio("separator.position", 0, 0, 0, BY_POSITION);
    radio("separator.command", 10, 10, 10, 0);
    radio("separator.lowest", 10, 12, 12, 0);
    radio("separator.owner", 9, 12, 12, 0);
    radio("separator.inside", 9, 11, 11, 0);
    loaded("template.old", old);
    loaded("template.extended", extended);
    put("menuflag: exit\r\n");
    ExitProcess(42);
}
