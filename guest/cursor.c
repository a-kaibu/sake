/*
 * カーソルの縦断シナリオ: SDL 1.2 の WIN_CreateWMCursor が作るカーソル (SM_CXCURSOR x SM_CYCURSOR の
 * 白黒の CreateCursor) と、それを選んで消す順に user32 を呼ぶ。
 *
 * - 始めの GetCursor、32x32 と 16x16 の CreateCursor。
 * - SetCursor の前のカーソルと GetCursor、NULL の SetCursor。
 * - DestroyCursor (選んでいないもの、二度目、選んでいるもの) と、その後の GetCursor。
 *
 * - WIN_ShowWMCursor がポインタの位置を比べる PtInRect (中、辺の上、外、空の長方形、NULL)。
 *
 * カーソルのハンドルの数値は書かず、NULL か、どのカーソルと同じかだけを書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

typedef unsigned char BYTE;

IMPORT HCURSOR WINAPI CreateCursor(HINSTANCE instance, int hot_x, int hot_y, int width, int height, const void *and_plane, const void *xor_plane);
IMPORT BOOL WINAPI DestroyCursor(HCURSOR cursor);
IMPORT HCURSOR WINAPI GetCursor(void);
IMPORT HCURSOR WINAPI SetCursor(HCURSOR cursor);
IMPORT BOOL WINAPI PtInRect(const RECT *rect, POINT point);

#define MARK 1234u

static BYTE and_plane[128];
static BYTE xor_plane[128];
static HCURSOR big;
static HCURSOR small;

static void put_cursor(const char *name, HCURSOR cursor) {
    put(name);
    put(cursor == NULL ? "=null" : cursor == big ? "=big" : cursor == small ? "=small" : "=other");
    put("\r\n");
}

static void destroy(const char *name, HCURSOR cursor) {
    SetLastError(MARK);
    put(name);
    put("=");
    put_hex((DWORD)DestroyCursor(cursor));
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void inside(const char *name, const RECT *rect, LONG x, LONG y) {
    POINT point;
    point.x = x;
    point.y = y;
    line(name, (DWORD)PtInRect(rect, point));
}

static void points(void) {
    RECT rect;
    RECT empty;
    rect.left = 10;
    rect.top = 20;
    rect.right = 650;
    rect.bottom = 500;
    empty.left = 5;
    empty.top = 5;
    empty.right = 5;
    empty.bottom = 9;
    inside("pt.inside", &rect, 512, 384);
    inside("pt.left_top", &rect, 10, 20);
    inside("pt.right", &rect, 650, 30);
    inside("pt.bottom", &rect, 30, 500);
    inside("pt.left_out", &rect, 9, 30);
    inside("pt.above", &rect, 30, 19);
    inside("pt.empty", &empty, 5, 6);
    inside("pt.null", NULL, 0, 0);
}

void entry(void) {
    DWORD i;
    HINSTANCE instance;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cursor: start\r\n");
    instance = GetModuleHandleA(NULL);
    for (i = 0; i < 128; i++) {
        and_plane[i] = (BYTE)(i < 64 ? 0xFF : 0x0F);
        xor_plane[i] = (BYTE)(i % 3 == 0 ? 0xF0 : 0x00);
    }
    put_cursor("initial", GetCursor());
    SetLastError(MARK);
    big = CreateCursor(instance, 0, 0, 32, 32, and_plane, xor_plane);
    line("big", big != NULL);
    line("big.error", GetLastError());
    small = CreateCursor(instance, 3, 4, 16, 16, and_plane, xor_plane);
    line("small", small != NULL);
    line("distinct", big != small);
    put_cursor("set.big", SetCursor(big));
    put_cursor("get.big", GetCursor());
    put_cursor("set.small", SetCursor(small));
    put_cursor("get.small", GetCursor());
    put_cursor("set.null", SetCursor(NULL));
    put_cursor("get.null", GetCursor());
    destroy("destroy.big", big);
    destroy("destroy.big.again", big);
    put_cursor("set.small.again", SetCursor(small));
    destroy("destroy.current", small);
    put_cursor("get.destroyed", GetCursor());
    put_cursor("set.null.again", SetCursor(NULL));
    destroy("destroy.after", small);
    destroy("destroy.null", NULL);
    points();
    put("cursor: exit\r\n");
    ExitProcess(42);
}
