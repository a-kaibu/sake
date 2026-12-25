/*
 * GDI+ の線の筆 (GpPen)・領域 (GpRegion) を作る関数と消す関数、GdipAlloc と GdipFree の格子。
 *
 * 太さと単位の番号、長方形の値、NULL と起きていないときの答えを書く。
 */
#include "gdiplus.h"

IMPORT DWORD WINAPI GdipCreatePen1(DWORD color, REAL width, int unit, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeletePen(GPOBJ pen);
IMPORT DWORD WINAPI GdipCreateRegion(GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateRegionRect(const REAL *rect, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateRegionRectI(const int *rect, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteRegion(GPOBJ region);
IMPORT unsigned char *WINAPI GdipAlloc(SIZE_T size);
IMPORT void WINAPI GdipFree(void *block);

/* 作った答え。 */
static void say_made(DWORD status, GPOBJ made) {
    say("=");
    say_status(status);
    say(made == NULL ? " null" : (made == (GPOBJ)UNSET ? " unset" : " made"));
    end_line();
}

static void pens(void) {
    static const REAL WIDTHS[8] = {ONE, 0, 0x80000000, 0xbf800000, 0x00000001, 0x7fc00001, 0x7f800000, 0xff800000};
    static const int FAR[4] = {-2147483647 - 1, 2147483647, 256, 0x10000};
    int unit;
    DWORD i;
    for (unit = -2; unit < 10 + 4; unit++) {
        for (i = 0; i < 8; i++) {
            GPOBJ pen = (GPOBJ)UNSET;
            int asked = unit < 10 ? unit : FAR[unit - 10];
            DWORD status = GdipCreatePen1(0x80102030, WIDTHS[i], asked, &pen);
            say("pen ");
            say_hex(WIDTHS[i]);
            say(" ");
            say_hex((DWORD)asked);
            say_made(status, pen);
            if (pen != NULL && pen != (GPOBJ)UNSET) {
                refused("pen.delete", GdipDeletePen(pen));
            }
        }
    }
}

static void regions(void) {
    static const REAL RECTS[8][4] = {
        {0, 0, ONE, ONE},
        {ONE, ONE, 0, 0},
        {0, 0, 0xbf800000, 0xbf800000},
        {0x7fc00001, 0, ONE, ONE},
        {0, 0, 0x7f800000, ONE},
        {0x7f7fffff, 0, 0x7f7fffff, ONE},
        {0xff800000, 0, 0x7f800000, ONE},
        {0, 0, 1, 1},
    };
    static const int WHOLE[5][4] = {{0, 0, 10, 10}, {0, 0, 0, 0}, {5, 5, -5, -5}, {2147483647, 0, 2147483647, 1}, {-2147483647 - 1, 0, 1, 1}};
    DWORD i;
    for (i = 0; i < 8; i++) {
        GPOBJ region = (GPOBJ)UNSET;
        DWORD status = GdipCreateRegionRect(RECTS[i], &region);
        say("region");
        say_words(RECTS[i], 4);
        say_made(status, region);
        refused("region.delete", GdipDeleteRegion(region));
    }
    for (i = 0; i < 5; i++) {
        GPOBJ region = (GPOBJ)UNSET;
        DWORD status = GdipCreateRegionRectI(WHOLE[i], &region);
        say("region_i");
        say_words((const DWORD *)WHOLE[i], 4);
        say_made(status, region);
        refused("region_i.delete", GdipDeleteRegion(region));
    }
}

/* `size` バイトを確保して、使えるかと、8 の倍数の番地かと、最後のエラーを書く。 */
static void allocate(DWORD size) {
    unsigned char *block;
    DWORD error;
    SetLastError(MARK);
    block = GdipAlloc(size);
    error = GetLastError();
    say("alloc ");
    say_hex(size);
    say(block == NULL ? "=null " : "=made ");
    say_hex((DWORD)block & 7u);
    say(" ");
    say_hex(error);
    if (block != NULL && size != 0) {
        block[0] = 1;
        block[size - 1] = 2;
    }
    SetLastError(MARK);
    GdipFree(block);
    say(" ");
    say_hex(GetLastError());
    end_line();
    SetLastError(MARK);
}

static void blocks(void) {
    static const DWORD SIZES[8] = {0, 1, 7, 8, 9, 4096, 0x100000, 0x7fffffff};
    DWORD i;
    for (i = 0; i < 8; i++) {
        allocate(SIZES[i]);
    }
    allocate(0xffffffff);
}

static void refusals(void) {
    static const REAL RECT[4] = {0, 0, ONE, ONE};
    static const int WHOLE[4] = {0, 0, 1, 1};
    GPOBJ made = (GPOBJ)UNSET;
    refused("pen.null_out", GdipCreatePen1(0, ONE, 0, NULL));
    refused("pen.wrong_null_out", GdipCreatePen1(0, ONE, 1, NULL));
    refused("pen.delete_null", GdipDeletePen(NULL));
    refused("region.null_out", GdipCreateRegion(NULL));
    refused("region_rect.null_out", GdipCreateRegionRect(RECT, NULL));
    refused("region_rect.null_from", GdipCreateRegionRect(NULL, &made));
    refused("region_rect.nulls", GdipCreateRegionRect(NULL, NULL));
    refused("region_rect_i.null_out", GdipCreateRegionRectI(WHOLE, NULL));
    refused("region_rect_i.null_from", GdipCreateRegionRectI(NULL, &made));
    refused("region_rect_i.nulls", GdipCreateRegionRectI(NULL, NULL));
    refused("region.delete_null", GdipDeleteRegion(NULL));
    refused("made.unset", made == (GPOBJ)UNSET);
}

static void stopped(const char *when) {
    static const REAL RECT[4] = {0, 0, ONE, ONE};
    static const int WHOLE[4] = {0, 0, 1, 1};
    GPOBJ made = (GPOBJ)UNSET;
    say(when);
    end_line();
    refused("pen", GdipCreatePen1(0, ONE, 0, &made));
    refused("pen.wrong", GdipCreatePen1(0, ONE, 1, &made));
    refused("region", GdipCreateRegion(&made));
    refused("region_rect", GdipCreateRegionRect(RECT, &made));
    refused("region_rect_i", GdipCreateRegionRectI(WHOLE, &made));
    refused("made.unset", made == (GPOBJ)UNSET);
    allocate(16);
    refusals();
}

void entry(void) {
    DWORD token;
    GPOBJ region = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdippen: start\r\n");
    SetLastError(MARK);
    stopped("before_startup");
    token = gp_start();
    pens();
    regions();
    refused("region.whole", GdipCreateRegion(&region));
    refused("region.whole.delete", GdipDeleteRegion(region));
    blocks();
    say("refusals\r\n");
    refusals();
    GdiplusShutdown(token);
    SetLastError(MARK);
    stopped("after_shutdown");
    say("gdippen: end\r\n");
    gp_flush();
    ExitProcess(42);
}
