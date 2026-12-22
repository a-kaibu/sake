/*
 * UTF-16 の名前でメニューの項目を足す・替える・読む関数 (user32 の AppendMenuW・InsertMenuW・ModifyMenuW・InsertMenuItemW・SetMenuItemInfoW・
 * GetMenuStringW) と、同じ項目を ANSI で読む GetMenuStringA。
 *
 * 名前は 1252 と 932 の両方で違う形になる文字 (é・€・あ・似た文字のある Ā・組の絵文字・片方だけのサロゲート) と、空・NULL・300 文字。
 * 名前の文字は、どちらの関数で読んだものも 16 進で書く。
 *
 * - append・insert・modify・item・info: 足すか替えた答えと最後のエラー、続けてその項目の W と A の名前と状態。
 * - read: GetMenuStringW と GetMenuStringA の、入れ物の大きさ (0・1・2・ちょうど・足りない・負・NULL の入れ物)、無い項目、メニューでない値。
 */
#include "out.h"
#include "user.h"

typedef unsigned short WCHAR;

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
    WCHAR *text;
    UINT length;
} MENUITEMINFOW;

IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT BOOL WINAPI DestroyMenu(HMENU menu);
IMPORT BOOL WINAPI AppendMenuW(HMENU menu, UINT flags, UINT_PTR id, const WCHAR *name);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR id, LPCSTR name);
IMPORT BOOL WINAPI InsertMenuW(HMENU menu, UINT item, UINT flags, UINT_PTR id, const WCHAR *name);
IMPORT BOOL WINAPI ModifyMenuW(HMENU menu, UINT item, UINT flags, UINT_PTR id, const WCHAR *name);
IMPORT BOOL WINAPI InsertMenuItemW(HMENU menu, UINT item, BOOL by_position, const MENUITEMINFOW *info);
IMPORT BOOL WINAPI SetMenuItemInfoW(HMENU menu, UINT item, BOOL by_position, const MENUITEMINFOW *info);
IMPORT int WINAPI GetMenuStringW(HMENU menu, UINT item, WCHAR *text, int size, UINT flags);
IMPORT int WINAPI GetMenuStringA(HMENU menu, UINT item, char *text, int size, UINT flags);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);

#define MARK 1234u
#define BY_POSITION 0x0400u
#define FILL 0x5Au

static const WCHAR plain[] = {'o', 'n', 'e', 0};
static const WCHAR latin[] = {0x00E9, 0x20AC, 0x0100, 0};
static const WCHAR kana[] = {0x3042, 0xFF71, 'x', 0};
static const WCHAR pair[] = {0xD83D, 0xDE00, 0};
static const WCHAR lone[] = {'a', 0xD83D, 'b', 0};
static const WCHAR empty[] = {0};
static WCHAR longest[301];

static void put_units(const WCHAR *text, int count) {
    int i;
    for (i = 0; i < count; i++) {
        put(i == 0 ? "" : ",");
        put_hex(text[i]);
    }
}

static void put_bytes(const char *text, int count) {
    int i;
    for (i = 0; i < count; i++) {
        put(i == 0 ? "" : ",");
        put_hex((unsigned char)text[i]);
    }
}

static void answer(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

/* 入れ物の大きさ size で読み、答えと、書かれたところから 2 つ先までを書く。 */
static void read_wide(const char *name, HMENU menu, UINT item, int size, UINT flags) {
    WCHAR text[320];
    int got;
    int i;
    for (i = 0; i < 320; i++) {
        text[i] = FILL;
    }
    SetLastError(MARK);
    got = GetMenuStringW(menu, item, text, size, flags);
    answer(name, (DWORD)got);
    put("  wide=");
    put_units(text, got < 8 ? got + 2 : 8);
    put("\r\n");
}

static void read_ansi(const char *name, HMENU menu, UINT item, int size, UINT flags) {
    char text[640];
    int got;
    int i;
    for (i = 0; i < 640; i++) {
        text[i] = (char)FILL;
    }
    SetLastError(MARK);
    got = GetMenuStringA(menu, item, text, size, flags);
    answer(name, (DWORD)got);
    put("  ansi=");
    put_bytes(text, got < 12 ? got + 2 : 12);
    put("\r\n");
}

static void show(HMENU menu, UINT item) {
    read_wide("  w", menu, item, 320, BY_POSITION);
    read_ansi("  a", menu, item, 640, BY_POSITION);
    line("  state", GetMenuState(menu, item, BY_POSITION));
}

static void append(const char *name, HMENU menu, UINT flags, UINT_PTR id, const WCHAR *text) {
    BOOL done;
    SetLastError(MARK);
    done = AppendMenuW(menu, flags, id, text);
    answer(name, (DWORD)done);
    if (done) {
        show(menu, (UINT)GetMenuItemCount(menu) - 1);
    }
}

static void info_of(MENUITEMINFOW *info, UINT mask, UINT id, const WCHAR *text) {
    info->size = sizeof *info;
    info->mask = mask;
    info->type = 0;
    info->state = 0;
    info->id = id;
    info->submenu = NULL;
    info->checked = NULL;
    info->unchecked = NULL;
    info->data = 0;
    info->text = (WCHAR *)text;
    info->length = 0;
}

void entry(void) {
    MENUITEMINFOW info;
    HMENU menu;
    HMENU sub;
    HMENU gone;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < 300; i++) {
        longest[i] = (WCHAR)('a' + i % 26);
    }
    menu = CreatePopupMenu();
    sub = CreatePopupMenu();
    gone = CreatePopupMenu();
    DestroyMenu(gone);

    append("append.plain", menu, 0, 10, plain);
    append("append.latin", menu, 0, 11, latin);
    append("append.kana", menu, 0, 12, kana);
    append("append.pair", menu, 0, 13, pair);
    append("append.lone", menu, 0, 14, lone);
    append("append.empty", menu, 0, 15, empty);
    append("append.null", menu, 0, 16, NULL);
    append("append.long", menu, 0, 17, longest);
    append("append.gray", menu, 1, 18, plain);
    append("append.checked", menu, 8, 19, plain);
    append("append.separator", menu, 0x0800u, 20, plain);
    append("append.popup", menu, 0x0010u, (UINT_PTR)sub, kana);
    append("append.gone", gone, 0, 21, plain);

    SetLastError(MARK);
    answer("ansi.latin", (DWORD)AppendMenuA(menu, 0, 22, "\xE9\x80"));
    show(menu, (UINT)GetMenuItemCount(menu) - 1);
    SetLastError(MARK);
    answer("ansi.kana", (DWORD)AppendMenuA(menu, 0, 23, "\x82\xA0\xB1"));
    show(menu, (UINT)GetMenuItemCount(menu) - 1);

    SetLastError(MARK);
    answer("insert.position", (DWORD)InsertMenuW(menu, 1, BY_POSITION, 30, kana));
    show(menu, 1);
    SetLastError(MARK);
    answer("insert.command", (DWORD)InsertMenuW(menu, 10, 0, 31, latin));
    show(menu, 0);
    SetLastError(MARK);
    answer("insert.gone", (DWORD)InsertMenuW(gone, 0, BY_POSITION, 32, plain));

    SetLastError(MARK);
    answer("modify.position", (DWORD)ModifyMenuW(menu, 1, BY_POSITION, 33, pair));
    show(menu, 1);
    SetLastError(MARK);
    answer("modify.command", (DWORD)ModifyMenuW(menu, 11, 0, 11, plain));
    SetLastError(MARK);
    answer("modify.none", (DWORD)ModifyMenuW(menu, 999, 0, 11, plain));
    SetLastError(MARK);
    answer("modify.gone", (DWORD)ModifyMenuW(gone, 0, BY_POSITION, 11, plain));

    info_of(&info, 0x12, 40, kana);
    SetLastError(MARK);
    answer("item.position", (DWORD)InsertMenuItemW(menu, 0, 1, &info));
    show(menu, 0);
    info_of(&info, 0x3F, 41, latin);
    SetLastError(MARK);
    answer("item.full", (DWORD)InsertMenuItemW(menu, 0, 1, &info));
    show(menu, 0);
    info.size = 40;
    SetLastError(MARK);
    answer("item.size", (DWORD)InsertMenuItemW(menu, 0, 1, &info));
    info.size = sizeof info;
    SetLastError(MARK);
    answer("item.gone", (DWORD)InsertMenuItemW(gone, 0, 1, &info));

    info_of(&info, 0x10, 0, pair);
    SetLastError(MARK);
    answer("info.name", (DWORD)SetMenuItemInfoW(menu, 0, 1, &info));
    show(menu, 0);
    info_of(&info, 0x40, 0, lone);
    SetLastError(MARK);
    answer("info.string", (DWORD)SetMenuItemInfoW(menu, 40, 0, &info));
    show(menu, 1);
    SetLastError(MARK);
    answer("info.none", (DWORD)SetMenuItemInfoW(menu, 999, 0, &info));

    read_wide("read.w.zero", menu, 40, 0, 0);
    read_wide("read.w.one", menu, 40, 1, 0);
    read_wide("read.w.two", menu, 40, 2, 0);
    read_wide("read.w.exact", menu, 40, 4, 0);
    read_wide("read.w.less", menu, 40, 3, 0);
    read_wide("read.w.none", menu, 999, 320, 0);
    read_wide("read.w.outside", menu, 99, 320, BY_POSITION);
    read_wide("read.w.gone", gone, 0, 320, BY_POSITION);
    read_wide("read.w.negative", menu, 40, -1, 0);
    read_wide("read.w.flags", menu, 1, 320, BY_POSITION | 0x800Fu);
    SetLastError(MARK);
    answer("read.w.null", (DWORD)GetMenuStringW(menu, 40, NULL, 0, 0));
    read_ansi("read.a.zero", menu, 40, 0, 0);
    read_ansi("read.a.one", menu, 40, 1, 0);
    read_ansi("read.a.two", menu, 40, 2, 0);
    read_ansi("read.a.less", menu, 40, 3, 0);
    read_ansi("read.a.none", menu, 999, 640, 0);
    read_ansi("read.a.gone", gone, 0, 640, BY_POSITION);
    read_ansi("read.a.negative", menu, 40, -1, 0);
    SetLastError(MARK);
    answer("read.a.null", (DWORD)GetMenuStringA(menu, 12, NULL, 0, 0));
    put("menuwide: exit\r\n");
    ExitProcess(42);
}
