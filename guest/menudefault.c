/*
 * メニューの既定の項目と、メニュー全体の欄 (user32 の SetMenuDefaultItem・GetMenuDefaultItem・GetMenuInfo・SetMenuInfo)。
 *
 * - default: 番号と位置で決めた既定の項目、灰色とサブメニューの項目を辿る印 (GMDI_USEDISABLED・GMDI_GOINTOPOPUPS)、各項目の状態。
 * - info: 欄の印ごとに読んだ値と、書いた後の値。大きさと印の誤り、NULL、壊したメニュー、サブメニューへ及ぶ印 (MIM_APPLYTOSUBMENUS)。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI SetMenuDefaultItem(HMENU menu, UINT item, UINT by_position);
IMPORT UINT WINAPI GetMenuDefaultItem(HMENU menu, UINT by_position, UINT flags);
IMPORT BOOL WINAPI GetMenuInfo(HMENU menu, DWORD *info);
IMPORT BOOL WINAPI SetMenuInfo(HMENU menu, const DWORD *info);
IMPORT BOOL WINAPI DestroyMenu(HMENU menu);
IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT BOOL WINAPI DeleteMenu(HMENU menu, UINT item, UINT flags);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR id, LPCSTR name);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);

#define MARK 1234u

static HMENU menu;
static HMENU child;
static HMENU deep;
static HMENU gone;

static void answer(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    if (got != 0 && got == (DWORD)child) {
        put("child");
    } else {
        put_hex(got);
    }
    put(" error=");
    put_hex(error);
    SetLastError(MARK);
}

static void states(const char *name, HMENU of) {
    int i;
    int count = GetMenuItemCount(of);
    put(name);
    put(" states");
    for (i = 0; i < count; i++) {
        put(" ");
        put_hex(GetMenuState(of, (UINT)i, 0x400));
    }
    put("\r\n");
}

static void defaults(const char *name) {
    UINT flags;
    put(name);
    put("\r\n");
    SetLastError(MARK);
    for (flags = 0; flags < 5; flags++) {
        put("  flags=");
        put_hex(flags);
        answer(" id", GetMenuDefaultItem(menu, 0, flags));
        answer(" position", GetMenuDefaultItem(menu, 1, flags));
        put("\r\n");
    }
    states("  menu", menu);
    states("  child", child);
}

static void set(const char *name, HMENU of, UINT item, UINT by_position) {
    SetLastError(MARK);
    put(name);
    answer(" set", (DWORD)SetMenuDefaultItem(of, item, by_position));
    put("\r\n");
    defaults(name);
}

static void info(const char *name, HMENU of, DWORD size, DWORD mask) {
    DWORD fields[8];
    int i;
    for (i = 0; i < 8; i++) {
        fields[i] = 0xCCCCCCCCu;
    }
    fields[0] = size;
    fields[1] = mask;
    SetLastError(MARK);
    put(name);
    put(" size=");
    put_hex(size);
    put(" mask=");
    put_hex(mask);
    answer(" get", (DWORD)GetMenuInfo(of, fields));
    for (i = 0; i < 8; i++) {
        put(" ");
        put_hex(fields[i]);
    }
    put("\r\n");
}

static void write(const char *name, HMENU of, DWORD size, DWORD mask, DWORD style) {
    DWORD fields[7];
    fields[0] = size;
    fields[1] = mask;
    fields[2] = style;
    fields[3] = 0x123;
    fields[4] = 6;
    fields[5] = 0x777;
    fields[6] = 0x888;
    SetLastError(MARK);
    put(name);
    put(" size=");
    put_hex(size);
    put(" mask=");
    put_hex(mask);
    put(" style=");
    put_hex(style);
    answer(" set", (DWORD)SetMenuInfo(of, fields));
    put("\r\n");
    info("  menu", menu, 28, 0x1F);
    info("  child", child, 28, 0x1F);
    info("  deep", deep, 28, 0x1F);
}

static void clear(HMENU of) {
    DWORD fields[7] = {28, 0x1F, 0, 0, 0, 0, 0};
    SetMenuInfo(of, fields);
}

void entry(void) {
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("menudefault: start\r\n");
    menu = CreatePopupMenu();
    child = CreatePopupMenu();
    deep = CreatePopupMenu();
    gone = CreatePopupMenu();
    DestroyMenu(gone);
    AppendMenuA(deep, 0, 0x301, "deep");
    AppendMenuA(child, 0, 0x201, "first");
    AppendMenuA(child, 0, 0x202, "second");
    AppendMenuA(child, 0x10, (UINT_PTR)deep, "deeper");
    AppendMenuA(menu, 0, 0x101, "one");
    AppendMenuA(menu, 0x3, 0x102, "gray");
    AppendMenuA(menu, 0x10, (UINT_PTR)child, "child");
    AppendMenuA(menu, 0x800, 0, NULL);
    AppendMenuA(menu, 0, 0x101, "same");
    AppendMenuA(menu, 0x8, 0x103, "checked");
    defaults("none");
    set("id.first", menu, 0x101, 0);
    set("position.last", menu, 5, 1);
    set("gray", menu, 0x102, 0);
    set("child.second", child, 1, 1);
    set("popup", menu, 2, 1);
    set("child.none", child, 0xFFFFFFFFu, 0);
    set("nested.id", menu, 0x201, 0);
    set("separator", menu, 3, 1);
    set("missing.id", menu, 0x999, 0);
    set("missing.position", menu, 9, 1);
    set("clear.position", menu, 0xFFFFFFFFu, 1);
    set("again", menu, 0, 1);
    set("clear.id", menu, 0xFFFFFFFFu, 0);
    set("by.other", menu, 0, 7);
    AppendMenuA(menu, 0x1, 0x104, "grayed");
    AppendMenuA(menu, 0x2, 0x105, "disabled");
    set("only.gray", menu, 0x104, 0);
    set("only.disabled", menu, 0x105, 0);
    set("deep.none", deep, 0, 1);
    set("deeper", child, 2, 1);
    set("deepest", menu, 2, 1);
    DeleteMenu(menu, 7, 0x400);
    set("last", menu, 6, 1);
    DeleteMenu(menu, 6, 0x400);
    defaults("deleted");
    SetLastError(MARK);
    answer("bad.set", (DWORD)SetMenuDefaultItem(NULL, 0, 1));
    put("\r\n");
    answer("gone.set", (DWORD)SetMenuDefaultItem(gone, 0, 1));
    put("\r\n");
    answer("bad.get", GetMenuDefaultItem(NULL, 0, 0));
    put("\r\n");
    answer("gone.get", GetMenuDefaultItem(gone, 0, 0));
    put("\r\n");

    for (i = 0; i < 6; i++) {
        info("one", menu, 28, 1u << i);
    }
    info("all", menu, 28, 0x1F);
    info("none", menu, 28, 0);
    info("high", menu, 28, 0x80000000u);
    info("high.all", menu, 28, 0x8000001Fu);
    info("size", menu, 24, 0x1F);
    info("size", menu, 32, 0x1F);
    info("size", menu, 0, 0x1F);
    info("null", NULL, 28, 0x1F);
    info("gone", gone, 28, 0x1F);
    SetLastError(MARK);
    answer("null.info", (DWORD)GetMenuInfo(menu, NULL));
    put("\r\n");
    answer("null.write", (DWORD)SetMenuInfo(menu, NULL));
    put("\r\n");
    for (i = 0; i < 6; i++) {
        write("write.one", menu, 28, 1u << i, 0x04000000);
        clear(menu);
    }
    write("write.deep", menu, 28, 0x8000001Fu, 0x04000000);
    clear(menu);
    clear(child);
    clear(deep);
    for (i = 0; i < 32; i++) {
        DWORD fields[7] = {28, 0x10, 0, 0, 0, 0, 0};
        fields[2] = 1u << i;
        SetLastError(MARK);
        put("style ");
        put_hex(fields[2]);
        answer(" set", (DWORD)SetMenuInfo(menu, fields));
        fields[2] = 0xCCCCCCCCu;
        answer(" get", (DWORD)GetMenuInfo(menu, fields));
        put(" ");
        put_hex(fields[2]);
        put("\r\n");
        clear(menu);
    }
    write("write.size", menu, 24, 0x1F, 0);
    write("write.none", menu, 28, 0, 0);
    write("write.unknown", menu, 28, 0x40, 0);
    write("write.null", NULL, 28, 0x1F, 0);
    write("write.gone", gone, 28, 0x1F, 0);
    put("menudefault: end\r\n");
    ExitProcess(42);
}
