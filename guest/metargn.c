/*
 * SetMetaRgn・GetMetaRgn・GetRandomRgn の答えと、その後の切り抜き。16x12 の面を塗って確かめる。
 * 領域は GetRgnBox の答えと箱と、GetRegionData の長方形の列を書く。画素は . 地、# 塗り。
 */
#include "answer.h"
#include "gdi.h"

IMPORT int WINAPI SetMetaRgn(HDC dc);
IMPORT int WINAPI GetMetaRgn(HDC dc, HRGN region);
IMPORT int WINAPI GetRandomRgn(HDC dc, HRGN region, int which);
IMPORT HRGN WINAPI CreateRectRgn(int left, int top, int right, int bottom);
IMPORT BOOL WINAPI SetRectRgn(HRGN region, int left, int top, int right, int bottom);
IMPORT int WINAPI CombineRgn(HRGN out, HRGN one, HRGN two, int mode);
IMPORT int WINAPI GetRgnBox(HRGN region, RECT *box);
IMPORT DWORD WINAPI GetRegionData(HRGN region, DWORD size, void *data);
IMPORT int WINAPI GetClipBox(HDC dc, RECT *box);
IMPORT int WINAPI GetClipRgn(HDC dc, HRGN region);
IMPORT int WINAPI ExtSelectClipRgn(HDC dc, HRGN region, int mode);
IMPORT int WINAPI OffsetClipRgn(HDC dc, int x, int y);
IMPORT int WINAPI ExcludeClipRect(HDC dc, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI PtVisible(HDC dc, int x, int y);
IMPORT int WINAPI SaveDC(HDC dc);
IMPORT BOOL WINAPI RestoreDC(HDC dc, int saved);

#define WIDE 16
#define TALL 12

static BITMAPINFO256 info;
static HDC dc;
static DWORD *pixels;
static HRGN got;

static void region(const char *name, HRGN from) {
    static DWORD data[64];
    RECT box = {-9, -9, -9, -9};
    DWORD words_count, bytes;
    int kind = GetRgnBox(from, &box);
    put(name);
    put("\r\n");
    words(" box", &box, 4);
    line(" kind", (DWORD)kind);
    bytes = GetRegionData(from, sizeof(data), data);
    words_count = bytes / 4;
    words(" data", data, words_count);
}

/* 三つの番号の GetRandomRgn と GetMetaRgn、GetClipRgn、GetClipBox、塗った面。 */
static void state(const char *name) {
    RECT box = {-9, -9, -9, -9};
    int which, x, y, i;
    put("== ");
    put(name);
    put("\r\n");
    for (which = 1; which <= 3; which++) {
        SetRectRgn(got, 1, 1, 2, 2);
        line("random", (DWORD)which);
        ANSWER(" answer", GetRandomRgn(dc, got, which));
        region(" region", got);
    }
    SetRectRgn(got, 1, 1, 2, 2);
    ANSWER("meta", GetMetaRgn(dc, got));
    region(" region", got);
    ANSWER("clip", GetClipRgn(dc, got));
    ANSWER("clipbox", GetClipBox(dc, &box));
    words(" box", &box, 4);
    ANSWER("visible.3.3", PtVisible(dc, 3, 3));
    ANSWER("visible.9.9", PtVisible(dc, 9, 9));
    GdiFlush();
    for (i = 0; i < WIDE * TALL; i++) {
        pixels[i] = 0x00FFFFFFu;
    }
    PatBlt(dc, -20, -20, 60, 60, BLACKNESS);
    GdiFlush();
    for (y = 0; y < TALL; y++) {
        char row[WIDE + 1];
        for (x = 0; x < WIDE; x++) {
            row[x] = (pixels[y * WIDE + x] & 0x00FFFFFFu) == 0x00FFFFFFu ? '.' : '#';
        }
        row[WIDE] = 0;
        put(row);
        put("\r\n");
    }
}

static void clip(int left, int top, int right, int bottom) {
    HRGN made = CreateRectRgn(left, top, right, bottom);
    SelectClipRgn(dc, made);
    DeleteObject(made);
}

void entry(void) {
    LPVOID at;
    HRGN two, other;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = WIDE;
    info.header.height = -TALL;
    info.header.planes = 1;
    info.header.bit_count = 32;
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, CreateDIBSection(dc, &info, DIB_RGB_COLORS, &at, NULL, 0));
    pixels = at;
    got = CreateRectRgn(0, 0, 0, 0);

    state("fresh");
    ANSWER("set.none", SetMetaRgn(dc));
    state("after.set.none");
    clip(2, 2, 12, 10);
    state("clip");
    ANSWER("save", SaveDC(dc));
    ANSWER("set.clip", SetMetaRgn(dc));
    state("after.set.clip");
    clip(5, 0, 16, 8);
    state("meta.and.clip");
    ANSWER("set.second", SetMetaRgn(dc));
    state("after.set.second");
    ANSWER("select.null", SelectClipRgn(dc, NULL));
    state("after.select.null");
    ANSWER("copy.clip", ExtSelectClipRgn(dc, got, 5));
    other = CreateRectRgn(0, 0, 16, 12);
    ANSWER("or.clip", ExtSelectClipRgn(dc, other, 2));
    state("or.after.meta");
    ANSWER("set.third", SetMetaRgn(dc));
    state("after.set.third");
    ANSWER("restore", RestoreDC(dc, -1));
    state("restored");

    /* 二つの長方形の領域と、原点を動かした後。 */
    SelectClipRgn(dc, NULL);
    ANSWER("save.two", SaveDC(dc));
    two = CreateRectRgn(1, 1, 6, 6);
    SetRectRgn(other, 8, 4, 14, 11);
    CombineRgn(two, two, other, 2);
    SelectClipRgn(dc, two);
    SetViewportOrgEx(dc, 2, 1, NULL);
    ANSWER("offset", OffsetClipRgn(dc, 1, 0));
    ANSWER("set.two", SetMetaRgn(dc));
    state("after.set.two");
    ANSWER("offset.after", OffsetClipRgn(dc, 1, 1));
    state("offset.after.meta");
    ANSWER("intersect", IntersectClipRect(dc, 0, 0, 7, 7));
    state("intersect.after.meta");
    ANSWER("exclude", ExcludeClipRect(dc, 2, 2, 4, 4));
    state("exclude.after.meta");
    ANSWER("set.fourth", SetMetaRgn(dc));
    state("after.set.fourth");
    clip(0, 0, 0, 0);
    ANSWER("set.empty", SetMetaRgn(dc));
    state("after.set.empty");
    RestoreDC(dc, -1);
    SetViewportOrgEx(dc, 0, 0, NULL);

    ANSWER("set.null", SetMetaRgn(NULL));
    ANSWER("set.brush", SetMetaRgn((HDC)GetStockObject(WHITE_BRUSH)));
    ANSWER("meta.null.dc", GetMetaRgn(NULL, got));
    ANSWER("meta.brush.dc", GetMetaRgn((HDC)GetStockObject(WHITE_BRUSH), got));
    ANSWER("meta.null.region", GetMetaRgn(dc, NULL));
    ANSWER("meta.brush.region", GetMetaRgn(dc, (HRGN)GetStockObject(WHITE_BRUSH)));
    ANSWER("random.null.dc", GetRandomRgn(NULL, got, 1));
    ANSWER("random.null.region", GetRandomRgn(dc, NULL, 1));
    ANSWER("random.zero", GetRandomRgn(dc, got, 0));
    ANSWER("random.five", GetRandomRgn(dc, got, 5));
    ANSWER("random.system.memory", GetRandomRgn(dc, got, 4));
    region(" region", got);
    ANSWER("random.big", GetRandomRgn(dc, got, 0x101));
    clip(1, 1, 3, 3);
    ANSWER("random.null.region.clip", GetRandomRgn(dc, NULL, 1));

    /* 二つの長方形の meta の下で、切り抜きを変える関数の答え。 */
    SelectClipRgn(dc, NULL);
    ANSWER("save.codes", SaveDC(dc));
    two = CreateRectRgn(1, 1, 6, 6);
    SetRectRgn(other, 8, 4, 14, 11);
    CombineRgn(two, two, other, 2);
    SelectClipRgn(dc, two);
    ANSWER("set.codes", SetMetaRgn(dc));
    SetRectRgn(other, 2, 2, 5, 5);
    ANSWER("select.inside", SelectClipRgn(dc, other));
    ANSWER("intersect.existing", IntersectClipRect(dc, 3, 3, 4, 4));
    ANSWER("offset.existing", OffsetClipRgn(dc, 1, 0));
    ANSWER("and.existing", ExtSelectClipRgn(dc, other, 1));
    SetRectRgn(other, 0, 0, 16, 12);
    ANSWER("select.whole", SelectClipRgn(dc, other));
    ANSWER("select.null.codes", SelectClipRgn(dc, NULL));
    SetRectRgn(other, 6, 0, 8, 12);
    ANSWER("select.outside", SelectClipRgn(dc, other));
    ANSWER("set.outside", SetMetaRgn(dc));
    ANSWER("select.after.empty", SelectClipRgn(dc, two));
    ANSWER("intersect.after.empty", IntersectClipRect(dc, 0, 0, 16, 12));
    ANSWER("set.after.empty", SetMetaRgn(dc));
    RestoreDC(dc, -1);
    ANSWER("save.simple", SaveDC(dc));
    clip(1, 1, 6, 6);
    SetMetaRgn(dc);
    ANSWER("select.complex.over.simple", SelectClipRgn(dc, two));
    ANSWER("offset.complex.over.simple", OffsetClipRgn(dc, 2, 0));
    ANSWER("exclude.complex.over.simple", ExcludeClipRect(dc, 0, 0, 1, 1));
    ANSWER("set.complex.over.simple", SetMetaRgn(dc));
    state("after.set.complex.over.simple");
    RestoreDC(dc, -1);

    /* 面の外にはみ出す切り抜きを meta にする。 */
    SelectClipRgn(dc, NULL);
    ANSWER("save.outside", SaveDC(dc));
    clip(100, 100, 120, 120);
    ANSWER("set.off.surface", SetMetaRgn(dc));
    state("after.set.off.surface");
    RestoreDC(dc, -1);
    ANSWER("save.partly", SaveDC(dc));
    two = CreateRectRgn(2, 2, 6, 6);
    SetRectRgn(other, 30, 30, 40, 40);
    CombineRgn(two, two, other, 2);
    SelectClipRgn(dc, two);
    ANSWER("set.partly.off", SetMetaRgn(dc));
    state("after.set.partly.off");
    RestoreDC(dc, -1);
    ExitProcess(42);
}
