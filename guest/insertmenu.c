/*
 * メニューに項目を差し込む縦断シナリオ (user32 の InsertMenuItemA と GetMenuStringA)。NScripter の体験版は
 * EnumFontFamiliesExA の呼び戻しで、TrueType の横書きの固定幅でないフォントごとに
 * InsertMenuItemA(メニュー, 40004, FALSE, {cbSize 0x2C, MIIM_ID | MIIM_TYPE, MFT_STRING, wID 連番, 名前, 名前の長さ})
 * を呼び、「フォント」のポップアップの「デフォルト」の前に名前の項目を足す。
 *
 * 資源は guest/insertmenu.rc。各呼び出しの前に最後のエラーを 1234 にし、答えと最後のエラーを書き、差し込んだ後の
 * ポップアップの項目 (数、各項目の番号・GetMenuState・GetMenuStringA の名前のバイト) を書く:
 * - NScripter と同じ形 (wID 0・1・2、ASCII と CP932 のバイトの名前)。cch が名前より短い・0 の場合。
 * - 位置で差し込む (0、項目の数、範囲の外、-1)。無い番号、メニューでないハンドル、cbSize の 48 と 40。
 * - メニューつきの隠れたウィンドウのポップアップに差し込む間に手続きへ来るメッセージ (ウィンドウは NScripter と同じく
 *   差し込む前に作る)。
 * - GetMenuStringA: NULL の入れ物 (大きさ 0)、短い入れ物、0 の大きさ、番号と位置、無い番号。NULL の入れ物と 0 でない
 *   大きさは実機で例外になる (測って止まった) ので書かない。
 */
#include "out.h"
#include "user.h"

typedef struct {
    UINT size;
    UINT mask;
    UINT type;
    UINT state;
    UINT id;
    HMENU sub;
    void *checked;
    void *unchecked;
    DWORD data;
    const char *text;
    UINT text_length;
    void *bitmap;
} MENUITEMINFOA;

IMPORT HMENU WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT HMENU WINAPI GetSubMenu(HMENU menu, int position);
IMPORT HMENU WINAPI GetMenu(HWND hwnd);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT UINT WINAPI GetMenuItemID(HMENU menu, int position);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);
IMPORT BOOL WINAPI InsertMenuItemA(HMENU menu, UINT item, BOOL by_position, const MENUITEMINFOA *info);
IMPORT HMENU WINAPI CreateMenu(void);
IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT BOOL WINAPI InsertMenuA(HMENU menu, UINT item, UINT flags, UINT id, LPCSTR name);
IMPORT int WINAPI GetMenuStringA(HMENU menu, UINT item, char *text, int size, UINT flags);

#define WS_NSCRIPTER 0x02CA0000u
#define MARK 1234u
#define MF_BYCOMMAND 0x0000u
#define MF_BYPOSITION 0x0400u
#define MIIM_ID 0x0002u
#define MIIM_TYPE 0x0010u

static const char japanese[] = "\x82\x6c\x82\x72\x20\x83\x53\x83\x56\x83\x62\x83\x4e";
static int recording;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (recording) {
        put("  got msg=");
        put_hex(msg);
        put("\r\n");
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void value(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void insert_sized(const char *name, HMENU menu, UINT item, BOOL by_position, UINT size, UINT id, const char *text, UINT length) {
    MENUITEMINFOA info;
    unsigned char *bytes = (unsigned char *)&info;
    UINT i;
    for (i = 0; i < sizeof info; i++) {
        bytes[i] = 0;
    }
    info.size = size;
    info.mask = MIIM_ID | MIIM_TYPE;
    info.type = 0;
    info.id = id;
    info.text = text;
    info.text_length = length;
    SetLastError(MARK);
    value(name, (DWORD)InsertMenuItemA(menu, item, by_position, &info));
}

static void insert(const char *name, HMENU menu, UINT item, BOOL by_position, UINT id, const char *text, UINT length) {
    insert_sized(name, menu, item, by_position, 0x2Cu, id, text, length);
}

/* ポップアップの項目を全て書く。 */
static void dump(const char *name, HMENU menu) {
    char text[64];
    int count = GetMenuItemCount(menu);
    int i;
    put(name);
    put(" count=");
    put_hex((DWORD)count);
    put("\r\n");
    for (i = 0; i < count; i++) {
        int got;
        int j;
        put("  id=");
        put_hex(GetMenuItemID(menu, i));
        put(" state=");
        put_hex(GetMenuState(menu, (UINT)i, MF_BYPOSITION));
        for (j = 0; j < 64; j++) {
            text[j] = (char)0xEE;
        }
        got = GetMenuStringA(menu, (UINT)i, text, 64, MF_BYPOSITION);
        put(" len=");
        put_hex((DWORD)got);
        put(" text:");
        for (j = 0; j < 64 && j <= got; j++) {
            put(" ");
            put_hex((DWORD)(unsigned char)text[j]);
        }
        put("\r\n");
    }
}

static void string(const char *name, HMENU menu, UINT item, int size, UINT flags, int with_buffer) {
    char text[16];
    int j;
    int got;
    for (j = 0; j < 16; j++) {
        text[j] = (char)0xEE;
    }
    SetLastError(MARK);
    got = GetMenuStringA(menu, item, with_buffer ? text : NULL, size, flags);
    value(name, (DWORD)got);
    if (with_buffer) {
        put("  bytes:");
        for (j = 0; j < 16; j++) {
            put(" ");
            put_hex((DWORD)(unsigned char)text[j]);
        }
        put("\r\n");
    }
}

void entry(void) {
    const char *command = GetCommandLineA();
    DWORD n = 0;
    char mode;
    WNDCLASSA wc;
    HINSTANCE instance;
    HMENU menu;
    HMENU fonts;
    HMENU other;
    HWND window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    instance = GetModuleHandleA(NULL);
    while (command[n] != 0) {
        n++;
    }
    mode = n >= 2 && command[n - 2] == ' ' ? command[n - 1] : 0;

    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeInsert";
    line("class.ok", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeInsert", "window", WS_NSCRIPTER, 0, 0, 320, 240, NULL, LoadMenuA(instance, "SAKEINS"), instance, NULL);
    line("window.ok", window != NULL);
    /* sake の試験だけが使う手順: メニューの行そのものへ差し込む (並べ方を測っていないので sake は扱わない)。 */
    if (mode == 'b') {
        insert("bar", GetMenu(window), 0, TRUE, 9, "Bar", 3);
        ExitProcess(46);
    }
    recording = 1;
    insert("window.insert", GetMenu(window), 40004, FALSE, 0, "Arial", 5);
    recording = 0;
    dump("window.fonts", GetSubMenu(GetMenu(window), 1));
    line("destroy", (DWORD)DestroyWindow(window));

    menu = LoadMenuA(instance, "SAKEINS");
    fonts = GetSubMenu(menu, 1);
    insert("nscripter.0", menu, 40004, FALSE, 0, "Arial", 5);
    insert("nscripter.1", menu, 40004, FALSE, 1, "Courier New", 11);
    insert("nscripter.2", menu, 40004, FALSE, 2, japanese, 13);
    dump("nscripter.fonts", fonts);
    insert("cch.short", fonts, 40004, FALSE, 3, "Verdana", 3);
    insert("cch.zero", fonts, 40004, FALSE, 4, "Tahoma", 0);
    dump("cch.fonts", fonts);

    other = LoadMenuA(instance, "SAKEINS");
    fonts = GetSubMenu(other, 1);
    insert("pos.0", fonts, 0, TRUE, 10, "P0", 2);
    insert("pos.count", fonts, 2, TRUE, 11, "Pcount", 6);
    insert("pos.far", fonts, 100, TRUE, 12, "Pfar", 4);
    insert("pos.minus", fonts, 0xFFFFFFFFu, TRUE, 13, "Pminus", 6);
    dump("pos.fonts", fonts);
    insert("missing", other, 9999, FALSE, 20, "Missing", 7);
    dump("missing.top", other);
    insert("bad", (HMENU)0x1234, 40004, FALSE, 21, "Bad", 3);
    insert_sized("size.48", fonts, 40004, FALSE, 0x30u, 22, "S48", 3);
    insert_sized("size.40", fonts, 40004, FALSE, 0x28u, 23, "S40", 3);
    insert_sized("size.0", fonts, 40004, FALSE, 0, 24, "S0", 2);
    dump("size.fonts", fonts);

    string("string.null", fonts, 40004, 0, MF_BYCOMMAND, 0);
    string("string.full", fonts, 40004, 16, MF_BYCOMMAND, 1);
    string("string.short", fonts, 40004, 4, MF_BYCOMMAND, 1);
    string("string.one", fonts, 40004, 1, MF_BYCOMMAND, 1);
    string("string.zero", fonts, 40004, 0, MF_BYCOMMAND, 1);
    string("string.position", fonts, 0, 16, MF_BYPOSITION, 1);
    string("string.nested", other, 40004, 16, MF_BYCOMMAND, 1);
    string("string.missing", fonts, 9999, 16, MF_BYCOMMAND, 1);
    string("string.outside", fonts, 50, 16, MF_BYPOSITION, 1);

    /* CreateMenu と InsertMenuA (古い形) */
    {
        HMENU fresh = CreateMenu();
        HMENU popup = CreatePopupMenu();
        put("createmenu.ok=");
        put_hex(fresh != NULL);
        put("\r\n");
        put("createpopup.ok=");
        put_hex(popup != NULL);
        put("\r\n");
        SetLastError(MARK);
        value("im.plain", (DWORD)InsertMenuA(fresh, 0, MF_BYPOSITION, 100, "Alpha"));
        SetLastError(MARK);
        value("im.second", (DWORD)InsertMenuA(fresh, 1, MF_BYPOSITION, 101, "Beta"));
        SetLastError(MARK);
        value("im.nullname", (DWORD)InsertMenuA(fresh, 2, MF_BYPOSITION, 102, NULL));
        SetLastError(MARK);
        value("im.checked", (DWORD)InsertMenuA(fresh, 3, MF_BYPOSITION | 8, 103, "Checked"));
        SetLastError(MARK);
        value("im.badmenu", (DWORD)InsertMenuA((HMENU)0x1234, 0, MF_BYPOSITION, 104, "Bad"));
        dump("im.items", fresh);
    }

    put("insertmenu: exit\r\n");
    ExitProcess(42);
}
