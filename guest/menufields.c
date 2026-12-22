/*
 * メニューの項目の欄ごとの差し込みと書き換え (user32 の InsertMenuItemA・SetMenuItemInfoA・InsertMenuA・ModifyMenuA・SetMenuItemBitmaps) と、
 * 番号での探し方 (GetMenuState の MF_BYCOMMAND)。一つの操作ごとに、答え・最後のエラーと、その項目の全ての欄 (GetMenuItemInfoA の
 * 種類・状態・番号・サブメニュー・印のビットマップ二つ・データ・項目のビットマップ・名前) と GetMenuState (位置) を一行に書く。
 *
 * ハンドルの欄はサブメニューを sub1・sub2、ビットマップを bmp1・bmp2 と書く。
 *
 * - insert: InsertMenuItemA の欄の旗を一つずつと組で、種類と状態の値を替えて。
 * - set: 名前と番号とデータのある項目を、SetMenuItemInfoA の欄の旗を一つずつと組で。初めに毎回同じ項目を作り直す。
 * - popup: サブメニューの項目への SetMenuItemInfoA (外す・替える・番号・種類)。
 * - flags: InsertMenuA と ModifyMenuA の旗 (改段・改行・右寄せ・選べない・ビットマップ・区切りの組)。
 * - marks: SetMenuItemBitmaps のビットマップの組。
 * - find: 16 ビットを超える番号と、サブメニューの項目の番号での探し方。
 */
#include "menuitem.h"

IMPORT BOOL WINAPI InsertMenuA(HMENU menu, UINT item, UINT flags, UINT_PTR id, LPCSTR name);
IMPORT BOOL WINAPI SetMenuItemBitmaps(HMENU menu, UINT item, UINT flags, HANDLE unchecked, HANDLE checked);

static void fields(UINT mask, UINT type, UINT state) {
    info[0] = 48;
    info[1] = mask;
    info[2] = type;
    info[3] = state;
    info[4] = 77;
    info[5] = 0;
    info[6] = (DWORD)bitmaps[0];
    info[7] = (DWORD)bitmaps[1];
    info[8] = 0x5678u;
    info[9] = (DWORD) "new";
    info[10] = 0;
    info[11] = 0;
}

static void inserted(UINT mask, UINT type, UINT state, int sub, DWORD text) {
    BOOL done;
    clear();
    fields(mask, type, state);
    info[5] = sub == 0 ? 0 : (DWORD)subs[sub - 1];
    if (text == 0) {
        info[9] = 0;
    }
    put("mask=");
    put_hex(mask);
    put(" type=");
    put_hex(type);
    put(" state=");
    put_hex(state);
    put("\r\n");
    SetLastError(MARK);
    done = InsertMenuItemA(menu, 0, 1, info);
    answer("insert", (DWORD)done);
    item_line(0);
}

/* from と to は、0 なら無し、1 なら sub1、2 なら sub2 (作り直した後のハンドル)。 */
static void changed(UINT mask, UINT type, UINT state, int from_sub, int to_sub, DWORD text) {
    BOOL done;
    HMENU from;
    HMENU to;
    clear();
    from = from_sub == 0 ? NULL : subs[from_sub - 1];
    to = to_sub == 0 ? NULL : subs[to_sub - 1];
    if (from != NULL) {
        AppendMenuA(menu, 0x10u, (UINT_PTR)from, "old");
    } else {
        fields(0x3F, 0, 8);
        info[4] = 10;
        info[6] = 0;
        info[7] = 0;
        info[8] = 0x1234u;
        info[9] = (DWORD) "old";
        InsertMenuItemA(menu, 0, 1, info);
    }
    fields(mask, type, state);
    info[5] = (DWORD)to;
    if (text == 0) {
        info[9] = 0;
    }
    put("mask=");
    put_hex(mask);
    put(" type=");
    put_hex(type);
    put(" state=");
    put_hex(state);
    put("\r\n");
    SetLastError(MARK);
    done = SetMenuItemInfoA(menu, 0, 1, info);
    answer(from != NULL ? "popup" : "set", (DWORD)done);
    item_line(0);
    line("  sub1.lives", (DWORD)IsMenu(subs[0]));
}

/* 番号 id が 0 なら、作り直した後のサブメニュー sub1 のハンドルを番号の欄に渡す。 */
static void flagged(UINT flags, UINT_PTR id, LPCSTR name) {
    BOOL done;
    clear();
    put("flags=");
    put_hex(flags);
    put("\r\n");
    SetLastError(MARK);
    done = InsertMenuA(menu, 0xFFFFFFFFu, BY_POSITION | flags, id != 0 ? id : (UINT_PTR)subs[0], name);
    answer("insert", (DWORD)done);
    item_line(0);
    clear();
    fields(0x3F, 0, 8);
    info[4] = 10;
    info[9] = (DWORD) "old";
    InsertMenuItemA(menu, 0, 1, info);
    SetLastError(MARK);
    done = ModifyMenuA(menu, 0, BY_POSITION | flags, id != 0 ? id : (UINT_PTR)subs[0], name);
    answer("modify", (DWORD)done);
    item_line(0);
}

static void found(const char *name, UINT id) {
    UINT state;
    SetLastError(MARK);
    state = GetMenuState(menu, id, 0);
    answer(name, state);
}

void entry(void) {
    static const UINT masks[] = {0, 1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0x100, 0x42, 0x43, 0x146, 0x112, 0x3F, 0x1EF};
    static const UINT types[] = {0x20u, 0x40u, 0x100u, 0x200u, 0x800u, 0x4000u, 0x4060u, 0xA00u, 0x1u};
    static const UINT states[] = {1, 2, 4, 8, 0x80, 0x1000, 0x108B, 0x40, 0x100};
    static const UINT flags[] = {2, 3, 0x20, 0x40, 0x4000, 0x200, 0x800, 0x820, 0x801, 0x80, 0x1000, 0x4};
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    prepare();
    for (i = 0; i < 16; i++) {
        inserted(masks[i], 0, 0, 0, 1);
        changed(masks[i], 0, 0, 0, 0, 1);
        changed(masks[i], 0, 0, 0, 1, 1);
        changed(masks[i], 0, 0, 1, 0, 1);
        changed(masks[i], 0, 0, 1, 2, 1);
    }
    put("types\r\n");
    for (i = 0; i < 9; i++) {
        inserted(0x100, types[i], 0, 0, 1);
        inserted(0x142, types[i], 0, 0, 1);
        inserted(0x12, types[i], 0, 0, 1);
        changed(0x100, types[i], 0, 0, 0, 1);
        changed(0x10, types[i], 0, 0, 0, 1);
        changed(0x100, types[i], 0, 1, 0, 1);
    }
    put("states\r\n");
    for (i = 0; i < 9; i++) {
        inserted(0x43, 0, states[i], 0, 1);
        changed(1, 0, states[i], 0, 0, 1);
        inserted(0x101, 0x800, states[i], 0, 1);
    }
    put("nulls\r\n");
    inserted(0x42, 0, 0, 0, 0);
    inserted(0x12, 0, 0, 0, 0);
    inserted(0x46, 0, 0, 1, 1);
    inserted(0x16, 0x800, 0, 1, 1);
    changed(0x40, 0, 0, 0, 0, 0);
    changed(0x10, 0, 0, 0, 0, 0);
    changed(0x40, 0, 0, 1, 0, 0);
    put("flags\r\n");
    for (i = 0; i < 12; i++) {
        flagged(flags[i], 33, flags[i] == 4 ? (LPCSTR)bitmaps[0] : "flag");
    }
    flagged(0, 0x12345u, "wide");
    flagged(0x10, 0, "pop");
    flagged(0x11, 0, "pop");
    flagged(0x18, 0, NULL);
    flagged(0x10, 0, "");
    put("marks\r\n");
    clear();
    AppendMenuA(menu, 0, 5, "five");
    for (i = 0; i < 4; i++) {
        BOOL done;
        SetLastError(MARK);
        done = SetMenuItemBitmaps(menu, 5, 0, (i & 1) != 0 ? bitmaps[0] : NULL, (i & 2) != 0 ? bitmaps[1] : NULL);
        answer("bitmaps", (DWORD)done);
        item_line(0);
    }
    put("find\r\n");
    clear();
    AppendMenuA(menu, 0, 0x12345u, "wide");
    AppendMenuA(menu, 0x10u, (UINT_PTR)subs[0], "pop");
    AppendMenuA(menu, 0x800u, 9, NULL);
    AppendMenuA(subs[0], 0, 0x2345u, "low");
    fields(0x46, 0, 0);
    info[5] = (DWORD)subs[1];
    InsertMenuItemA(menu, 3, 1, info);
    AppendMenuA(subs[1], 1, 77, "same");
    found("find.wide", 0x12345u);
    found("find.low", 0x2345u);
    found("find.popup", (UINT)subs[0]);
    found("find.linked", 77);
    found("find.separator", 9);
    found("find.minus", 0xFFFFFFFFu);
    put("menufields: exit\r\n");
    ExitProcess(42);
}
