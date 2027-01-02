/*
 * ImageList_Read で読んだ画像の並びへ ImageList_Add で足すときの、帯の持てる数の伸び方を問うゲスト。
 * 見出しの増やす数 (cGrow) を変えた並びを読み、一枚ずつと三枚まとめて足すたびに、数と帯のビットマップの大きさを書く。
 */
#include "gdi.h"
#include "liststream.h"

typedef struct {
    HBITMAP image;
    HBITMAP mask;
    int unused1;
    int unused2;
    RECT rect;
} IMAGEINFO;

IMPORT HANDLE WINAPI ImageList_Read(Stream *stream);
IMPORT BOOL WINAPI ImageList_Destroy(HANDLE list);
IMPORT int WINAPI ImageList_GetImageCount(HANDLE list);
IMPORT int WINAPI ImageList_Add(HANDLE list, HBITMAP image, HBITMAP mask);
IMPORT BOOL WINAPI ImageList_GetImageInfo(HANDLE list, int index, IMAGEINFO *info);

static HBITMAP made(int width, int height) {
    BITMAPINFOHEADER head = {0};
    void *bits = NULL;
    head.size = sizeof(head);
    head.width = width;
    head.height = -height;
    head.planes = 1;
    head.bit_count = 32;
    return CreateDIBSection(NULL, &head, DIB_RGB_COLORS, &bits, NULL, 0);
}

static void strip_size(const char *name, HBITMAP bitmap) {
    BITMAP shape;
    put(name);
    shape.width = 0;
    shape.height = 0;
    GetObjectA(bitmap, sizeof(shape), &shape);
    put_value(" width", (DWORD)shape.width);
    put_value(" height", (DWORD)shape.height);
}

static void state(HANDLE list, int added) {
    IMAGEINFO info;
    put_value("  added", (DWORD)added);
    put_value(" count", (DWORD)ImageList_GetImageCount(list));
    info.image = info.mask = NULL;
    ImageList_GetImageInfo(list, 0, &info);
    strip_size(" image", info.image);
    strip_size(" mask", info.mask);
    put("\r\n");
}

static void run(DWORD grow, DWORD count, DWORD max, int step, int times) {
    Head head = SMALL;
    HANDLE list;
    int i;
    head.grow = grow;
    head.count = count;
    head.max = max;
    whole(&head, 32);
    at = 0;
    loud = FALSE;
    put_value("grow", grow);
    put_value(" count", count);
    put_value(" max", max);
    put_value(" step", (DWORD)step);
    put("\r\n");
    list = ImageList_Read(&stream);
    if (list == NULL) {
        put("  none\r\n");
        return;
    }
    state(list, -1);
    for (i = 0; i < times; i++) {
        HBITMAP image = made(12 * step, 12);
        HBITMAP mask = made(12 * step, 12);
        int index = ImageList_Add(list, image, mask);
        state(list, index);
        DeleteObject(image);
        DeleteObject(mask);
    }
    put_value("  destroy", (DWORD)ImageList_Destroy(list));
    put("\r\n");
}

void entry(void) {
    static const DWORD grows[] = {0, 1, 3, 4, 5, 12, 0xFFFF};
    unsigned i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("imagegrow: start\r\n");
    for (i = 0; i < sizeof(grows) / sizeof(grows[0]); i++) {
        run(grows[i], 8, 9, 1, 3);
    }
    run(4, 3, 4, 7, 2);
    run(12, 1, 1, 1, 2);
    run(0, 1, 2, 3, 2);
    ExitProcess(42);
}
