/*
 * 2 バイトの文字の途中までしか入らない入れ物へ、項目の名前を読む GetMenuStringA と GetMenuItemInfoA (MIIM_STRING と MIIM_TYPE)。
 * 名前は「x と、かな 2 文字」「かな 1 文字」。コードページ 1252 では、どちらも 1 バイトずつの文字。
 */
#include "out.h"
#include "user.h"
#define MARK 1234u
#define BY_POSITION 0x0400u
#define WORDS 12
IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR id, const char *name);
IMPORT BOOL WINAPI GetMenuItemInfoA(HMENU menu, UINT item, BOOL by_position, DWORD *info);
IMPORT int WINAPI GetMenuStringA(HMENU menu, UINT item, char *text, int size, UINT flags);

static unsigned char buffer[8];

static void fill(void) {
    int i;
    for (i = 0; i < 8; i++) {
        buffer[i] = 'Z';
    }
}

static void shown(const char *name, DWORD got, DWORD error) {
    int i;
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put(" bytes=");
    for (i = 0; i < 8; i++) {
        put(i == 0 ? "" : ",");
        put_hex(buffer[i]);
    }
}

static void read_info(const char *name, HMENU menu, UINT item, UINT mask, UINT room) {
    DWORD info[WORDS];
    DWORD got;
    DWORD error;
    int i;
    for (i = 0; i < WORDS; i++) {
        info[i] = 0;
    }
    info[0] = 48;
    info[1] = mask;
    info[9] = (DWORD)buffer;
    info[10] = room;
    fill();
    SetLastError(MARK);
    got = (DWORD)GetMenuItemInfoA(menu, item, 1, info);
    error = GetLastError();
    shown(name, got, error);
    put(info[9] == (DWORD)buffer ? " text=buf length=" : info[9] == 0 ? " text=null length=" : " text=other length=");
    put_hex(info[10]);
    put("\r\n");
}

void entry(void) {
    HMENU menu;
    UINT item;
    UINT room;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    menu = CreatePopupMenu();
    AppendMenuA(menu, 0, 1, "x\x82\xA0\x82\xA0");
    AppendMenuA(menu, 0, 2, "\x82\xA0");
    for (item = 0; item < 2; item++) {
        line("item", item);
        for (room = 0; room < 8; room++) {
            DWORD got;
            line("room", room);
            fill();
            SetLastError(MARK);
            got = (DWORD)GetMenuStringA(menu, item, (char *)buffer, (int)room, BY_POSITION);
            shown("string", got, GetLastError());
            put("\r\n");
            read_info("info.string", menu, item, 0x40, room);
            read_info("info.type", menu, item, 0x10, room);
        }
    }
    put("menusplit: exit\r\n");
    ExitProcess(42);
}
