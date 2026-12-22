/*
 * メニューの丸の印と判定 (user32 の CheckMenuRadioItem・IsMenu・GetMenuCheckMarkDimensions・SetMenuItemBitmaps) の答え・最後のエラー・
 * 後の全ての項目の状態と種類 (GetMenuState と GetMenuItemInfoA の fType・fState)。
 *
 * - radio: 位置と番号の範囲、範囲の外の印、初めと終わりの逆、区切りとサブメニューを含む範囲、サブメニューの中の番号、無い番号、灰色の項目、もう一度。
 *   初めの番号や終わりの番号の無い範囲、同じ番号の二つの項目 (twin)、二つの段にまたがる範囲 (owner)。
 * - bitmaps: 印のビットマップ (NULL の組だけ、番号と位置、無い項目、メニューでない値)。
 */
#include "out.h"
#include "user.h"

#define MARK 1234u
#define BY_POSITION 0x0400u

IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT BOOL WINAPI DestroyMenu(HMENU menu);
IMPORT BOOL WINAPI IsMenu(HMENU menu);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR id, LPCSTR name);
IMPORT BOOL WINAPI CheckMenuRadioItem(HMENU menu, UINT first, UINT last, UINT check, UINT flags);
IMPORT DWORD WINAPI CheckMenuItem(HMENU menu, UINT item, UINT flags);
IMPORT LONG WINAPI GetMenuCheckMarkDimensions(void);
IMPORT BOOL WINAPI SetMenuItemBitmaps(HMENU menu, UINT item, UINT flags, HANDLE unchecked, HANDLE checked);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);
IMPORT BOOL WINAPI GetMenuItemInfoA(HMENU menu, UINT item, BOOL by_position, DWORD *info);

static HMENU menu;
static HMENU sub;

static void answer(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void states(const char *name, HMENU from, UINT count) {
    DWORD info[12];
    UINT i;
    put(name);
    for (i = 0; i < count; i++) {
        put(i == 0 ? "=" : ",");
        put_hex(GetMenuState(from, i, BY_POSITION));
        info[0] = 48;
        info[1] = 0x101;
        info[2] = 0;
        info[3] = 0;
        GetMenuItemInfoA(from, i, 1, info);
        put(":");
        put_hex(info[2]);
        put(":");
        put_hex(info[3]);
    }
    put("\r\n");
}

static void radio(const char *name, HMENU to, UINT first, UINT last, UINT check, UINT flags) {
    BOOL got;
    SetLastError(MARK);
    got = CheckMenuRadioItem(to, first, last, check, flags);
    answer(name, (DWORD)got);
    states("  menu", menu, 6);
    states("  sub", sub, 3);
}

static void owned(const char *name, HMENU top, HMENU deep, UINT first, UINT last, UINT check) {
    BOOL got;
    SetLastError(MARK);
    got = CheckMenuRadioItem(top, first, last, check, 0);
    answer(name, (DWORD)got);
    states("  top", top, 3);
    states("  deep", deep, 2);
}

static void asked(const char *name, HMENU value) {
    BOOL got;
    SetLastError(MARK);
    got = IsMenu(value);
    answer(name, (DWORD)got);
}

static void bitmaps(const char *name, HMENU to, UINT item, UINT flags) {
    BOOL got;
    SetLastError(MARK);
    got = SetMenuItemBitmaps(to, item, flags, NULL, NULL);
    answer(name, (DWORD)got);
}

void entry(void) {
    HMENU gone;
    HMENU twin;
    HMENU deep;
    LONG size;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    menu = CreatePopupMenu();
    sub = CreatePopupMenu();
    gone = CreatePopupMenu();
    DestroyMenu(gone);
    AppendMenuA(sub, 0, 20, "a");
    AppendMenuA(sub, 8, 21, "b");
    AppendMenuA(sub, 0, 22, "c");
    AppendMenuA(menu, 8, 10, "one");
    AppendMenuA(menu, 0, 11, "two");
    AppendMenuA(menu, 1, 12, "gray");
    AppendMenuA(menu, 0x0800u, 13, NULL);
    AppendMenuA(menu, 0x10u, (UINT_PTR)sub, "sub");
    AppendMenuA(menu, 8, 14, "last");
    states("start", menu, 6);
    radio("radio.position", menu, 0, 2, 1, BY_POSITION);
    radio("radio.again", menu, 0, 2, 1, BY_POSITION);
    radio("radio.command", menu, 10, 12, 12, 0);
    radio("radio.beyond", menu, 0, 1, 5, BY_POSITION);
    radio("radio.reversed", menu, 2, 0, 1, BY_POSITION);
    radio("radio.all", menu, 0, 5, 3, BY_POSITION);
    radio("radio.popup", menu, 0, 5, 4, BY_POSITION);
    radio("radio.inside", menu, 20, 22, 22, 0);
    radio("radio.mixed", menu, 10, 22, 21, 0);
    radio("radio.none", menu, 100, 102, 101, 0);
    radio("radio.missing", menu, 10, 12, 99, 0);
    radio("radio.over", menu, 0, 99, 5, BY_POSITION);
    radio("radio.early", menu, 9, 11, 10, 0);
    radio("radio.late", menu, 14, 19, 14, 0);
    radio("radio.start.outside", menu, 6, 9, 7, BY_POSITION);
    radio("radio.deep.first", menu, 20, 0xFFFFFFFFu, 21, 0);
    radio("radio.order", menu, 14, 20, 14, 0);
    radio("radio.order.deep", menu, 14, 20, 20, 0);
    twin = CreatePopupMenu();
    AppendMenuA(twin, 8, 40, "a");
    AppendMenuA(twin, 8, 41, "b");
    AppendMenuA(twin, 8, 40, "c");
    AppendMenuA(twin, 8, 41, "d");
    SetLastError(MARK);
    answer("radio.twin", (DWORD)CheckMenuRadioItem(twin, 40, 41, 40, 0));
    states("  twin", twin, 4);
    /* 番号の並びと、持つメニュー: 上の段は 61・サブメニュー (60・62)・63。 */
    deep = CreatePopupMenu();
    AppendMenuA(deep, 0, 60, "a");
    AppendMenuA(deep, 8, 62, "b");
    twin = CreatePopupMenu();
    AppendMenuA(twin, 8, 61, "a");
    AppendMenuA(twin, 0x10u, (UINT_PTR)deep, "sub");
    AppendMenuA(twin, 8, 63, "c");
    owned("radio.owner.low", twin, deep, 60, 63, 61);
    owned("radio.owner.top", twin, deep, 61, 63, 63);
    owned("radio.owner.deep", twin, deep, 62, 63, 62);
    owned("radio.owner.last", twin, deep, 62, 62, 62);
    owned("radio.owner.handle", twin, deep, 63, (UINT)deep, (UINT)deep);
    owned("radio.owner.only", twin, deep, (UINT)deep, (UINT)deep, (UINT)deep);
    CheckMenuItem(menu, 5, BY_POSITION);
    states("unchecked", menu, 6);
    CheckMenuItem(menu, 5, BY_POSITION | 8);
    states("checked", menu, 6);
    SetLastError(MARK);
    answer("radio.gone", (DWORD)CheckMenuRadioItem(gone, 0, 1, 0, BY_POSITION));
    asked("is.menu", menu);
    asked("is.sub", sub);
    asked("is.gone", gone);
    asked("is.null", NULL);
    asked("is.value", (HMENU)0xFFF0u);
    SetLastError(MARK);
    size = GetMenuCheckMarkDimensions();
    answer("mark.size", (DWORD)size);
    bitmaps("bitmaps.position", menu, 0, BY_POSITION);
    bitmaps("bitmaps.command", menu, 22, 0);
    bitmaps("bitmaps.separator", menu, 3, BY_POSITION);
    bitmaps("bitmaps.none", menu, 99, 0);
    bitmaps("bitmaps.outside", menu, 99, BY_POSITION);
    bitmaps("bitmaps.gone", gone, 0, BY_POSITION);
    put("menuradio: exit\r\n");
    ExitProcess(42);
}
