/*
 * メニューの項目を別の種類の項目へ書き換えた後の欄 (user32 の ModifyMenuA・SetMenuItemInfoA)。欄の書き方は guest/menuitem.h。
 *
 * - kind: 初めの項目 (名前・区切り・サブメニュー・ビットマップ・持ち主が描く) の五つから、ModifyMenuA と SetMenuItemInfoA で他の種類へ。
 * - bitmap: InsertMenuItemA と SetMenuItemInfoA のビットマップの欄 (MIIM_BITMAP) と、ビットマップの種類の MIIM_TYPE。
 * - read: 名前とビットマップの組ごとの、GetMenuStringA と MIIM_TYPE の GetMenuItemInfoA。
 * - wrong: メニューでないサブメニュー、知らない旗、使えない MENUITEMINFO とメニューでない値・無い項目の組。
 */
#include "menuitem.h"

IMPORT BOOL WINAPI DestroyMenu(HMENU menu);
IMPORT int WINAPI GetMenuStringA(HMENU menu, UINT item, char *text, int size, UINT flags);

/* 初めの項目 kind (0 名前・1 区切り・2 サブメニュー・3 ビットマップ・4 持ち主が描く) だけのメニューにする。 */
static void start(int kind) {
    static const UINT flags[] = {8, 0x800, 0x10, 4, 0x100};
    clear();
    AppendMenuA(menu, flags[kind], kind == 2 ? (UINT_PTR)subs[0] : 10, kind == 3 ? (LPCSTR)bitmaps[0] : kind == 4 ? (LPCSTR)0x1234 : "old");
}

static void modified(int kind, UINT flags, UINT_PTR id, LPCSTR name) {
    BOOL done;
    start(kind);
    put("from=");
    put_hex((DWORD)kind);
    put(" flags=");
    put_hex(flags);
    put("\r\n");
    SetLastError(MARK);
    done = ModifyMenuA(menu, 0, BY_POSITION | flags, id != 0 ? id : (UINT_PTR)subs[1], name);
    answer("modify", (DWORD)done);
    item_line(0);
    line("  sub1.lives", (DWORD)IsMenu(subs[0]));
}

/* 位置 0 の項目の、旗 mask の欄を書き換える。 */
static BOOL write(UINT mask, UINT type, DWORD text, HANDLE bitmap) {
    int i;
    for (i = 0; i < WORDS; i++) {
        info[i] = 0;
    }
    info[0] = 48;
    info[1] = mask;
    info[2] = type;
    info[9] = text;
    info[11] = (DWORD)bitmap;
    return SetMenuItemInfoA(menu, 0, 1, info);
}

/* 位置 0 の項目の名前と、MIIM_TYPE で読んだ欄。名前の番地の欄は、入れ物のままなら buf と書く。 */
static void read_type(const char *name) {
    char text[8];
    DWORD got;
    int i;
    put(name);
    put("\r\n");
    text[0] = 'Z';
    text[1] = 0;
    SetLastError(MARK);
    got = (DWORD)GetMenuStringA(menu, 0, text, 8, BY_POSITION);
    answer("string", got);
    put("  text=");
    put(text);
    put("\r\n");
    text[0] = 'Z';
    text[1] = 0;
    for (i = 0; i < WORDS; i++) {
        info[i] = 0;
    }
    info[0] = 48;
    info[1] = 0x10;
    info[9] = (DWORD)text;
    info[10] = 8;
    SetLastError(MARK);
    answer("type", (DWORD)GetMenuItemInfoA(menu, 0, 1, info));
    put(" ");
    for (i = 2; i < WORDS; i++) {
        if (info[i] == (DWORD)text) {
            put(" buf");
        } else {
            word(info[i]);
        }
    }
    put(" text=");
    put(text);
    put("\r\n");
}

/* 初めの項目 kind を書き換えた欄と、同じ引数で差し込んだ項目の欄。 */
static void set(int kind, UINT mask, UINT type, DWORD text, HANDLE bitmap) {
    BOOL done;
    start(kind);
    put("from=");
    put_hex((DWORD)kind);
    put(" mask=");
    put_hex(mask);
    put(" type=");
    put_hex(type);
    put("\r\n");
    SetLastError(MARK);
    done = write(mask, type, text, bitmap);
    answer("set", (DWORD)done);
    item_line(0);
    clear();
    SetLastError(MARK);
    done = InsertMenuItemA(menu, 0, 1, info);
    answer("insert", (DWORD)done);
    item_line(0);
}

/* 今の info で、メニューでない値へ差し込み・書き換え、在るメニューの範囲の外の位置を書き換えた答え。 */
static void refused(const char *name) {
    HMENU gone = CreatePopupMenu();
    DestroyMenu(gone);
    put(name);
    put("\r\n");
    SetLastError(MARK);
    answer("  insert.gone", (DWORD)InsertMenuItemA(gone, 0, 1, info));
    SetLastError(MARK);
    answer("  set.gone", (DWORD)SetMenuItemInfoA(gone, 0, 1, info));
    SetLastError(MARK);
    answer("  set.outside", (DWORD)SetMenuItemInfoA(menu, 9, 1, info));
    SetLastError(MARK);
    answer("  set.missing", (DWORD)SetMenuItemInfoA(menu, 999, 0, info));
    SetLastError(MARK);
    answer("  modify.gone", (DWORD)ModifyMenuA(gone, 0, BY_POSITION | 0x10, 0x4321, "x"));
    SetLastError(MARK);
    answer("  modify.outside", (DWORD)ModifyMenuA(menu, 9, BY_POSITION, 1, "x"));
}

void entry(void) {
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    prepare();
    for (i = 0; i < 5; i++) {
        modified(i, 0, 33, "new");
        modified(i, 0, 33, NULL);
        modified(i, 0x800, 33, "new");
        modified(i, 0x10, 0, "new");
        modified(i, 4, 33, (LPCSTR)bitmaps[1]);
        modified(i, 0x100, 33, (LPCSTR)0x5678);
        set(i, 0x40, 0, (DWORD) "new", NULL);
        set(i, 0x40, 0, 0, NULL);
        set(i, 0x10, 0, (DWORD) "new", NULL);
        set(i, 0x100, 0, 0, NULL);
        set(i, 0x100, 0x20, 0, NULL);
        set(i, 0x100, 0x800, 0, NULL);
        set(i, 0x80, 0, 0, bitmaps[1]);
        set(i, 0x80, 0, 0, NULL);
        set(i, 0xC0, 0, (DWORD) "new", bitmaps[1]);
        set(i, 0x10, 4, (DWORD)bitmaps[1], NULL);
        set(i, 0x10, 0x100, 0x5678, NULL);
        set(i, 1, 0, 0, NULL);
    }
    start(3);
    read_type("read.bitmap");
    start(3);
    write(0x40, 0, (DWORD) "new", NULL);
    read_type("read.bitmap.text");
    start(3);
    write(0x100, 0, 0, NULL);
    read_type("read.bitmap.plain");
    start(1);
    write(0x40, 0, (DWORD) "new", NULL);
    read_type("read.separator.text");
    start(1);
    write(0x80, 0, 0, bitmaps[1]);
    read_type("read.separator.bitmap");
    start(0);
    write(0x80, 0, 0, bitmaps[1]);
    read_type("read.text.bitmap");
    start(0);
    write(0x40, 0, (DWORD) "", NULL);
    read_type("read.empty");
    start(4);
    write(0x40, 0, (DWORD) "new", NULL);
    read_type("read.drawn.text");
    put("wrong\r\n");
    clear();
    SetLastError(MARK);
    answer("popup.null", (DWORD)AppendMenuA(menu, 0x10, 0, "x"));
    item_line(0);
    clear();
    SetLastError(MARK);
    answer("popup.value", (DWORD)AppendMenuA(menu, 0x10, 0x4321, "x"));
    item_line(0);
    clear();
    AppendMenuA(menu, 0x10, (UINT_PTR)subs[0], "old");
    SetLastError(MARK);
    answer("modify.value", (DWORD)ModifyMenuA(menu, 0, BY_POSITION | 0x10, 0x4321, "x"));
    item_line(0);
    clear();
    SetLastError(MARK);
    answer("flags.high", (DWORD)AppendMenuA(menu, 0x00018000u, 5, "x"));
    item_line(0);
    clear();
    for (i = 0; i < WORDS; i++) {
        info[i] = 0;
    }
    info[0] = 48;
    info[1] = 0x44;
    info[5] = 0x4321;
    info[9] = (DWORD) "x";
    SetLastError(MARK);
    answer("insert.value", (DWORD)InsertMenuItemA(menu, 0, 1, info));
    item_line(0);
    info[5] = 0;
    info[1] = 0x112;
    refused("wrong.mask");
    info[1] = 0x40;
    info[0] = 40;
    refused("wrong.size");
    info[0] = 48;
    info[1] = 0x100;
    info[2] = 1;
    refused("wrong.type");
    info[2] = 0;
    refused("right");
    put("menuchange: exit\r\n");
    ExitProcess(42);
}
