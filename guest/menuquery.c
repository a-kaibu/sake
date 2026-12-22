/*
 * メニューの項目の欄を読む関数 (user32 の GetMenuItemInfoA・GetMenuItemInfoW) が書く語・答え・最後のエラー。
 *
 * 項目: 名前と印とデータのある項目 (text)、番号の無いサブメニュー (popup)、番号のあるサブメニュー (linked)、区切り (separator)、NULL の名前 (null)。
 * - fields: 欄の旗を一つずつ (MIIM_STATE・ID・SUBMENU・CHECKMARKS・TYPE・DATA・STRING・BITMAP・FTYPE) と組で読み、前もって 0xA5A5A5A5 で埋めた
 *   MENUITEMINFO の後の全ての語を書く。ハンドルの語はサブメニューなら sub1・sub2、名前の番地の語は入れ物なら buf と書く。
 * - text: 名前を読む入れ物の大きさ (0・1・2・ちょうど・余り) と NULL の入れ物。
 * - wrong: 大きさの誤り (0・40・44・48・52)、無い番号、範囲の外の位置、メニューでない値、読めない番地。
 */
#include "out.h"
#include "user.h"

typedef unsigned short WCHAR;

#define WORDS 12
#define PAINT 0xA5A5A5A5u
#define MARK 1234u

IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT BOOL WINAPI DestroyMenu(HMENU menu);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR id, LPCSTR name);
IMPORT BOOL WINAPI InsertMenuItemA(HMENU menu, UINT item, BOOL by_position, const DWORD *info);
IMPORT BOOL WINAPI GetMenuItemInfoA(HMENU menu, UINT item, BOOL by_position, DWORD *info);
IMPORT BOOL WINAPI GetMenuItemInfoW(HMENU menu, UINT item, BOOL by_position, DWORD *info);

static HMENU subs[2];
static union {
    char narrow[64];
    WCHAR wide[32];
} buffer;

static void fill(void) {
    int i;
    for (i = 0; i < 64; i++) {
        buffer.narrow[i] = 0x5A;
    }
}

/* 欄の旗 mask・入れ物 text・大きさ length で読み、答えと語と入れ物の初めの 16 バイトを書く。 */
static void read_info(const char *name, int wide, HMENU menu, UINT item, BOOL by_position, DWORD size, UINT mask, void *text, UINT length) {
    DWORD info[WORDS];
    BOOL got;
    DWORD error;
    int i;
    for (i = 0; i < WORDS; i++) {
        info[i] = PAINT;
    }
    info[0] = size;
    info[1] = mask;
    info[9] = (DWORD)text;
    info[10] = length;
    fill();
    SetLastError(MARK);
    got = wide ? GetMenuItemInfoW(menu, item, by_position, info) : GetMenuItemInfoA(menu, item, by_position, info);
    error = GetLastError();
    put(name);
    put(wide ? ".w=" : ".a=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
    put("\r\n  words=");
    for (i = 0; i < WORDS; i++) {
        put(i == 0 ? "" : ",");
        if (info[i] != 0 && info[i] == (DWORD)subs[0]) {
            put("sub1");
        } else if (info[i] != 0 && info[i] == (DWORD)subs[1]) {
            put("sub2");
        } else if (info[i] == (DWORD)&buffer) {
            put("buf");
        } else {
            put_hex(info[i]);
        }
    }
    put("\r\n  bytes=");
    for (i = 0; i < 16; i++) {
        put(i == 0 ? "" : ",");
        put_hex((unsigned char)buffer.narrow[i]);
    }
    put("\r\n");
}

static void both(const char *name, HMENU menu, UINT item, UINT mask, UINT length) {
    put(name);
    put("\r\n");
    read_info("fields", 0, menu, item, 1, 48, mask, &buffer, length);
    read_info("fields", 1, menu, item, 1, 48, mask, &buffer, length);
}

void entry(void) {
    static const UINT masks[] = {0, 1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0x100, 0x3F, 0x1EF, 0x150, 0x200};
    static const char *const names[] = {"text", "popup", "linked", "separator", "null"};
    static const DWORD sizes[] = {0, 40, 44, 48, 52};
    DWORD info[WORDS - 1];
    HMENU menu;
    HMENU gone;
    int i;
    int j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    menu = CreatePopupMenu();
    subs[0] = CreatePopupMenu();
    subs[1] = CreatePopupMenu();
    gone = CreatePopupMenu();
    DestroyMenu(gone);
    info[0] = 44;
    info[1] = 0x3F;
    info[2] = 0;
    info[3] = 0x0Bu;
    info[4] = 10;
    info[5] = 0;
    info[6] = 0;
    info[7] = 0;
    info[8] = 0x1234u;
    info[9] = (DWORD) "Te\xE9t";
    info[10] = 0;
    line("made.text", (DWORD)InsertMenuItemA(menu, 0, 1, info));
    line("made.popup", (DWORD)AppendMenuA(menu, 0x10u, (UINT_PTR)subs[0], "Pop"));
    info[3] = 0;
    info[4] = 11;
    info[5] = (DWORD)subs[1];
    line("made.linked", (DWORD)InsertMenuItemA(menu, 2, 1, info));
    line("made.separator", (DWORD)AppendMenuA(menu, 0x0800u, 12, "ignored"));
    line("made.null", (DWORD)AppendMenuA(menu, 0, 13, NULL));
    for (i = 0; i < 5; i++) {
        for (j = 0; j < 14; j++) {
            line("mask", masks[j]);
            both(names[i], menu, (UINT)i, masks[j], 20);
        }
    }
    for (i = 0; i < 7; i++) {
        line("text.length", (DWORD)i);
        both("text", menu, 0, 0x40, (UINT)i);
        both("type", menu, 0, 0x10, (UINT)i);
    }
    read_info("text.null", 0, menu, 0, 1, 48, 0x40, NULL, 20);
    read_info("text.null", 1, menu, 0, 1, 48, 0x40, NULL, 20);
    read_info("type.null", 0, menu, 0, 1, 48, 0x10, NULL, 0);
    read_info("type.null", 1, menu, 0, 1, 48, 0x10, NULL, 0);
    for (i = 0; i < 5; i++) {
        line("wrong.size", sizes[i]);
        read_info("wrong.size", 0, menu, 0, 1, sizes[i], 0x142, &buffer, 20);
        read_info("wrong.size", 1, menu, 0, 1, sizes[i], 0x142, &buffer, 20);
        read_info("wrong.size.gone", 0, gone, 0, 1, sizes[i], 0x142, &buffer, 20);
    }
    for (i = 0; i < 2; i++) {
        read_info("command", i, menu, 11, 0, 48, 0x142, &buffer, 20);
        read_info("command.none", i, menu, 999, 0, 48, 0x142, &buffer, 20);
        read_info("position.outside", i, menu, 9, 1, 48, 0x142, &buffer, 20);
        read_info("position.minus", i, menu, 0xFFFFFFFFu, 1, 48, 0x142, &buffer, 20);
        read_info("menu.gone", i, gone, 0, 1, 48, 0x142, &buffer, 20);
        read_info("menu.null", i, NULL, 0, 1, 48, 0x142, &buffer, 20);
    }
    put("menuquery: exit\r\n");
    ExitProcess(42);
}
