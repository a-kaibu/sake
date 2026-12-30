/*
 * comctl32 の画像の並びの、番地の幅で呼び方か構造体の形が変わる関数の縦断シナリオ: ImageList_Add・ImageList_AddMasked・
 * ImageList_DrawEx・ImageList_GetBkColor・ImageList_GetImageCount・ImageList_GetImageInfo・ImageList_SetBkColor。
 *
 * ハンドルの値は出さない。IMAGEINFO は使わない二つの欄を先に埋めて、書き換えないことも見る。
 */
#include "out.h"
#include "gdi.h"

typedef void *HIMAGELIST;
typedef struct {
    HBITMAP image;
    HBITMAP mask;
    int unused1;
    int unused2;
    RECT rect;
} IMAGEINFO;
_Static_assert(sizeof(IMAGEINFO) == (sizeof(void *) == 8 ? 40 : 32), "IMAGEINFO");

IMPORT HIMAGELIST WINAPI ImageList_Create(int width, int height, UINT flags, int initial, int grow);
IMPORT BOOL WINAPI ImageList_Destroy(HIMAGELIST list);
IMPORT int WINAPI ImageList_Add(HIMAGELIST list, HBITMAP image, HBITMAP mask);
IMPORT int WINAPI ImageList_AddMasked(HIMAGELIST list, HBITMAP image, COLORREF mask);
IMPORT BOOL WINAPI ImageList_DrawEx(HIMAGELIST list, int index, HDC dc, int x, int y, int dx, int dy, COLORREF back, COLORREF fore, UINT style);
IMPORT COLORREF WINAPI ImageList_GetBkColor(HIMAGELIST list);
IMPORT COLORREF WINAPI ImageList_SetBkColor(HIMAGELIST list, COLORREF color);
IMPORT int WINAPI ImageList_GetImageCount(HIMAGELIST list);
IMPORT BOOL WINAPI ImageList_GetImageInfo(HIMAGELIST list, int index, IMAGEINFO *info);

#define ILC_MASK 0x1u
#define ILC_COLOR32 0x20u
#define SIDE 4
#define CANVAS 8

typedef struct {
    DWORD size;
    LONG width;
    LONG height;
    unsigned short planes;
    unsigned short bits;
    DWORD compression;
    DWORD image_size;
    LONG x_per_meter;
    LONG y_per_meter;
    DWORD used;
    DWORD important;
} HEADER;

/* 上から下の 32 ビットの DIB。 */
static HBITMAP section(int width, int height, DWORD **pixels) {
    HEADER header = {sizeof(HEADER), width, -height, 1, 32, 0, 0, 0, 0, 0, 0};
    return CreateDIBSection(NULL, &header, 0, (LPVOID *)pixels, NULL, 0);
}

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void info_line(const char *name, HIMAGELIST list, int index) {
    IMAGEINFO info;
    info.unused1 = 0x1111;
    info.unused2 = 0x2222;
    info.rect.left = -1;
    info.rect.top = -1;
    info.rect.right = -1;
    info.rect.bottom = -1;
    info.image = NULL;
    info.mask = NULL;
    put(name);
    put_value(" got", (DWORD)ImageList_GetImageInfo(list, index, &info));
    put_value(" image", info.image != NULL);
    put_value(" mask", info.mask != NULL);
    put_value(" unused1", (DWORD)info.unused1);
    put_value(" unused2", (DWORD)info.unused2);
    put_value(" left", (DWORD)info.rect.left);
    put_value(" top", (DWORD)info.rect.top);
    put_value(" right", (DWORD)info.rect.right);
    put_value(" bottom", (DWORD)info.rect.bottom);
    put("\r\n");
}

void entry(void) {
    DWORD *red, *keyed, *canvas;
    HBITMAP image, masked, target;
    HIMAGELIST list;
    HDC dc;
    int at;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    image = section(SIDE, SIDE, &red);
    masked = section(SIDE, SIDE, &keyed);
    target = section(CANVAS, CANVAS, &canvas);
    for (at = 0; at < SIDE * SIDE; at++) {
        red[at] = 0x00ff0000u;
        keyed[at] = at % SIDE == 0 ? 0x00ff00ffu : 0x0000ff00u;
    }

    list = ImageList_Create(SIDE, SIDE, ILC_COLOR32 | ILC_MASK, 1, 1);
    line("create", list != NULL);
    line("count.empty", (DWORD)ImageList_GetImageCount(list));
    line("background", ImageList_GetBkColor(list));
    line("set", ImageList_SetBkColor(list, 0x00804020u));
    line("background.set", ImageList_GetBkColor(list));
    line("add", (DWORD)ImageList_Add(list, image, NULL));
    line("add.masked", (DWORD)ImageList_AddMasked(list, masked, 0x00ff00ffu));
    line("count", (DWORD)ImageList_GetImageCount(list));
    info_line("info.first", list, 0);
    info_line("info.second", list, 1);
    info_line("info.past", list, 2);

    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, target);
    line("draw", (DWORD)ImageList_DrawEx(list, 1, dc, 2, 2, 0, 0, 0xffffffffu, 0xff000000u, 0));
    GdiFlush();
    line("left", canvas[2 * CANVAS + 2]);
    line("inside", canvas[2 * CANVAS + 3]);
    line("outside", canvas[2 * CANVAS + 6]);
    line("destroy", (DWORD)ImageList_Destroy(list));
    ExitProcess(42);
}
