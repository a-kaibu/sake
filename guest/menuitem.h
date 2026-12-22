/* メニューの項目の全ての欄を書くゲスト (menufields・menuchange) が使う、試すメニューと項目を書く関数。 */
#ifndef SAKE_GUEST_MENUITEM_H
#define SAKE_GUEST_MENUITEM_H

#include "out.h"
#include "user.h"

#define MARK 1234u
#define BY_POSITION 0x0400u
#define WORDS 12

IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT HANDLE WINAPI CreateBitmap(int width, int height, UINT planes, UINT bits, const void *data);
IMPORT BOOL WINAPI IsMenu(HMENU menu);
IMPORT BOOL WINAPI DeleteMenu(HMENU menu, UINT item, UINT flags);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT UINT WINAPI GetMenuItemID(HMENU menu, int position);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR id, LPCSTR name);
IMPORT BOOL WINAPI ModifyMenuA(HMENU menu, UINT item, UINT flags, UINT_PTR id, LPCSTR name);
IMPORT BOOL WINAPI InsertMenuItemA(HMENU menu, UINT item, BOOL by_position, const DWORD *info);
IMPORT BOOL WINAPI SetMenuItemInfoA(HMENU menu, UINT item, BOOL by_position, const DWORD *info);
IMPORT BOOL WINAPI GetMenuItemInfoA(HMENU menu, UINT item, BOOL by_position, DWORD *info);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);

static HMENU menu;
static HMENU subs[2];
static HANDLE bitmaps[2];
static DWORD info[WORDS];
/* 読ませた文字列か雛形と、その大きさ。中を指す値は、走るたびに変わる番地ではなく初めからの距離で書く。 */
static const void *given;
static DWORD given_size;
/* 今の項目のサブメニュー。雛形の作ったハンドルは走るたびに変わるので made と書く。 */
static DWORD made;

static void word(DWORD value) {
    put(" ");
    if (value != 0 && value == (DWORD)subs[0]) {
        put("sub1");
    } else if (value != 0 && value == (DWORD)subs[1]) {
        put("sub2");
    } else if (value != 0 && value == (DWORD)bitmaps[0]) {
        put("bmp1");
    } else if (value != 0 && value == (DWORD)bitmaps[1]) {
        put("bmp2");
    } else if (value != 0 && value == made) {
        put("made");
    } else if (value - (DWORD)given < given_size) {
        put("given+");
        put_hex(value - (DWORD)given);
    } else {
        put_hex(value);
    }
}

/* 位置 item の項目の全ての欄。 */
static void item_line(UINT item) {
    DWORD got[WORDS];
    char text[16];
    int i;
    for (i = 0; i < WORDS; i++) {
        got[i] = 0;
    }
    got[0] = 48;
    got[1] = 0x01EF;
    got[9] = (DWORD)text;
    got[10] = 16;
    text[0] = 0;
    if (!GetMenuItemInfoA(menu, item, 1, got)) {
        put("  none\r\n");
        return;
    }
    made = got[5];
    put(" ");
    for (i = 2; i < 9; i++) {
        word(got[i]);
    }
    word(got[11]);
    put(" len=");
    put_hex(got[10]);
    put(" text=");
    put(text);
    put(" at=");
    put_hex(GetMenuState(menu, item, BY_POSITION));
    put(" id=");
    word(GetMenuItemID(menu, (int)item));
    put("\r\n");
}

static void answer(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put(" count=");
    put_hex((DWORD)GetMenuItemCount(menu));
    put("\r\n");
}

/* メニューを空にし、一緒に壊れたサブメニューを作り直す。 */
static void clear(void) {
    while (GetMenuItemCount(menu) > 0) {
        if (!DeleteMenu(menu, 0, BY_POSITION)) {
            break;
        }
    }
    if (!IsMenu(subs[0])) {
        subs[0] = CreatePopupMenu();
    }
    if (!IsMenu(subs[1])) {
        subs[1] = CreatePopupMenu();
    }
}

/* 試すメニュー・サブメニュー・ビットマップを作る。 */
static void prepare(void) {
    menu = CreatePopupMenu();
    subs[0] = CreatePopupMenu();
    subs[1] = CreatePopupMenu();
    bitmaps[0] = CreateBitmap(4, 4, 1, 1, NULL);
    bitmaps[1] = CreateBitmap(4, 4, 1, 1, NULL);
}

#endif
