/*
 * 資源とメモリの雛形からメニューを読む関数 (user32 の LoadMenuW・LoadMenuA・LoadMenuIndirectA・LoadMenuIndirectW) の答え・最後のエラーと、
 * 読んだメニューの全ての項目 (番号・GetMenuState・GetMenuItemInfoA の fType と fState・名前)。資源は guest/menuload.rc。
 *
 * - load: 古い形と拡張の形を、名前 (大文字と小文字を変えて)・番号・"#7"・無い名前で。
 * - indirect: 資源の内容の番地をそのまま渡したものと、知らない版・見出しの後を飛ばす雛形。
 * - find: サブメニューの項目と 16 ビットを超える番号を、番号で GetMenuState。
 * - drawn: 持ち主が描く項目のデータ (資源の内容の初めからの距離)。
 */
#include "out.h"
#include "user.h"

typedef unsigned short WCHAR;

#define MARK 1234u
#define BY_POSITION 0x0400u
#define RT_MENU ((LPCSTR)4)

IMPORT HANDLE WINAPI FindResourceA(HINSTANCE module, LPCSTR name, LPCSTR type);
IMPORT HANDLE WINAPI LoadResource(HINSTANCE module, HANDLE found);
IMPORT void *WINAPI LockResource(HANDLE loaded);
IMPORT HMENU WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT HMENU WINAPI LoadMenuW(HINSTANCE instance, const WCHAR *name);
IMPORT HMENU WINAPI LoadMenuIndirectA(const void *bytes);
IMPORT HMENU WINAPI LoadMenuIndirectW(const void *bytes);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT UINT WINAPI GetMenuItemID(HMENU menu, int position);
IMPORT HMENU WINAPI GetSubMenu(HMENU menu, int position);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);
IMPORT int WINAPI GetMenuStringA(HMENU menu, UINT item, char *text, int size, UINT flags);
IMPORT BOOL WINAPI GetMenuItemInfoA(HMENU menu, UINT item, BOOL by_position, DWORD *info);

static HINSTANCE instance;

static void dump(HMENU menu, int depth) {
    char text[32];
    DWORD info[12];
    int count = GetMenuItemCount(menu);
    int i;
    int j;
    for (i = 0; i < count; i++) {
        HMENU sub = GetSubMenu(menu, i);
        for (j = 0; j < depth; j++) {
            put("  ");
        }
        info[0] = 48;
        info[1] = 0x103;
        info[2] = 0;
        info[3] = 0;
        info[4] = 0;
        GetMenuItemInfoA(menu, (UINT)i, 1, info);
        put("id=");
        put_hex(GetMenuItemID(menu, i));
        put(" state=");
        put_hex(GetMenuState(menu, (UINT)i, BY_POSITION));
        put(" type=");
        put_hex(info[2]);
        put(" fstate=");
        put_hex(info[3]);
        put(" wid=");
        put_hex(sub == NULL || info[4] != (DWORD)sub ? info[4] : 0xFFFFFFFFu);
        text[0] = 0;
        put(" len=");
        put_hex((DWORD)GetMenuStringA(menu, (UINT)i, text, 32, BY_POSITION));
        put(" text=");
        for (j = 0; text[j] != 0; j++) {
            put(j == 0 ? "" : ",");
            put_hex((unsigned char)text[j]);
        }
        put("\r\n");
        if (sub != NULL) {
            dump(sub, depth + 1);
        }
    }
}

static void loaded(const char *name, HMENU menu) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(menu != NULL);
    put(" error=");
    put_hex(error);
    put("\r\n");
    if (menu != NULL) {
        dump(menu, 1);
    }
}

static const void *bytes_of(LPCSTR name) {
    return LockResource(LoadResource(instance, FindResourceA(instance, name, RT_MENU)));
}

void entry(void) {
    static const WCHAR lower[] = {'o', 'l', 'd', 'm', 'e', 'n', 'u', 0};
    static const WCHAR fresh[] = {'N', 'E', 'W', 'M', 'E', 'N', 'U', 0};
    static const WCHAR hash[] = {'#', '7', 0};
    static const WCHAR none[] = {'n', 'o', 'n', 'e', 0};
    static const WCHAR unknown[] = {2, 0, 0, 0, 0x80, 1, 'a', 0};
    static const WCHAR skipped[] = {0, 4, 0xFFFF, 0xFFFF, 0x80, 55, 'z', 0};
    const void *old;
    DWORD drawn[12];
    const void *extended;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    instance = GetModuleHandleA(NULL);
    SetLastError(MARK);
    loaded("load.a.old", LoadMenuA(instance, "OLDMENU"));
    SetLastError(MARK);
    loaded("load.a.new", LoadMenuA(instance, "NEWMENU"));
    SetLastError(MARK);
    loaded("load.w.lower", LoadMenuW(instance, lower));
    SetLastError(MARK);
    loaded("load.w.new", LoadMenuW(instance, fresh));
    SetLastError(MARK);
    loaded("load.w.number", LoadMenuW(instance, (const WCHAR *)7));
    SetLastError(MARK);
    loaded("load.w.hash", LoadMenuW(instance, hash));
    SetLastError(MARK);
    loaded("load.w.null", LoadMenuW(NULL, hash));
    SetLastError(MARK);
    loaded("load.w.none", LoadMenuW(instance, none));
    old = bytes_of("OLDMENU");
    extended = bytes_of("NEWMENU");
    SetLastError(MARK);
    loaded("indirect.a.old", LoadMenuIndirectA(old));
    SetLastError(MARK);
    loaded("indirect.w.old", LoadMenuIndirectW(old));
    SetLastError(MARK);
    loaded("indirect.a.new", LoadMenuIndirectA(extended));
    SetLastError(MARK);
    loaded("indirect.w.new", LoadMenuIndirectW(extended));
    SetLastError(MARK);
    loaded("indirect.unknown", LoadMenuIndirectW(unknown));
    SetLastError(MARK);
    loaded("indirect.skipped", LoadMenuIndirectW(skipped));
    SetLastError(MARK);
    line("find.old.popup", GetMenuState(LoadMenuA(instance, "OLDMENU"), 0xFFFFFFFFu, 0));
    line("find.new.popup", GetMenuState(LoadMenuA(instance, "NEWMENU"), 106, 0));
    line("find.new.deep", GetMenuState(LoadMenuA(instance, "NEWMENU"), 201, 0));
    line("find.new.wide", GetMenuState(LoadMenuA(instance, "NEWMENU"), 0x12345u, 0));
    line("find.new.low", GetMenuState(LoadMenuA(instance, "NEWMENU"), 0x2345u, 0));
    /* 持ち主が描く項目のデータは、資源の中の名前の番地。 */
    drawn[0] = 48;
    drawn[1] = 0x20;
    drawn[8] = 0;
    GetMenuItemInfoA(LoadMenuA(instance, "NEWMENU"), 108, 0, drawn);
    line("drawn.data", drawn[8] == 0 ? 0 : drawn[8] - (DWORD)extended);
    put("menuload: exit\r\n");
    ExitProcess(42);
}
