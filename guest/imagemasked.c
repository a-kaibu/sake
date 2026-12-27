/*
 * comctl32 の ImageList_AddMasked: 渡した色の画素を透かして足す (7-Zip の 7zFM がツールバーの絵に使う)。
 *
 * 答え・最後のエラー・並びの帯の画素と、呼んだ後の元のビットマップの画素を書く。
 */
#include "imagelist.h"

IMPORT int WINAPI ImageList_AddMasked(HANDLE list, HBITMAP image, COLORREF mask);

#define KEY 0x00FF00FFu
/* 画素の並び (0x00RRGGBB) の KEY の色。 */
#define KEY_PIXEL 0x00FF00FFu

/* 2 枚分の幅のビットマップ: 市松の位置が KEY の色で、他は colors の色。`high` は上の 8 ビット。左上は KEY。 */
static HBITMAP keyed(int depth, DWORD high) {
    BITMAPINFOHEADER header = {sizeof(BITMAPINFOHEADER), 0, 0, 1, 32, BI_RGB, 0, 0, 0, 0, 0};
    BYTE *bits;
    HBITMAP bitmap;
    int stride = (CX * 2 * depth / 8 + 3) / 4 * 4;
    int x, y;
    header.width = CX * 2;
    header.height = -CY;
    header.bit_count = (WORD)depth;
    bitmap = CreateDIBSection(NULL, &header, DIB_RGB_COLORS, (LPVOID *)&bits, NULL, 0);
    for (y = 0; y < CY; y++) {
        for (x = 0; x < CX * 2; x++) {
            DWORD color = (x + y) % 2 == 0 ? KEY_PIXEL : 0x402010u + (DWORD)y * 0x2000u + (DWORD)x * 0x30u;
            BYTE *at = bits + y * stride + x * depth / 8;
            at[0] = (BYTE)color;
            at[1] = (BYTE)(color >> 8);
            at[2] = (BYTE)(color >> 16);
            if (depth == 32) {
                at[3] = (BYTE)high;
            }
        }
    }
    GdiFlush();
    return bitmap;
}

static void added(const char *name, UINT flags, int depth, DWORD high, COLORREF key, COLORREF back) {
    HANDLE list = ImageList_Create(CX, CY, flags, 1, 1);
    HBITMAP image = keyed(depth, high);
    IMAGEINFO info;
    put(name);
    value("flags", flags);
    value("depth", (DWORD)depth);
    value("high", high);
    value("key", key);
    value("back", back);
    newline();
    ImageList_SetBkColor(list, back);
    SetLastError(MARK);
    answer(" add", (DWORD)ImageList_AddMasked(list, image, key));
    GdiFlush();
    answer(" count", (DWORD)ImageList_GetImageCount(list));
    if (ImageList_GetImageInfo(list, 0, &info)) {
        show_strip("  image", info.image, TRUE);
        show_strip("  mask", info.mask, TRUE);
    }
    show_strip("  source", image, TRUE);
    DeleteObject(image);
    ImageList_Destroy(list);
}

void entry(void) {
    static const UINT FLAGS[] = {0x21u, 0x19u, 0x01u, 0xFFu, 0x20u};
    DWORD i;
    HANDLE list;
    HBITMAP image;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("imagemasked: start\r\n");
    for (i = 0; i < sizeof(FLAGS) / sizeof(FLAGS[0]); i++) {
        added("key", FLAGS[i], 32, 0, KEY, CLR_NONE);
    }
    added("back", 0x21u, 32, 0, KEY, CLR_BACK);
    added("alpha", 0x21u, 32, 0xFFu, KEY, CLR_NONE);
    added("narrow", 0x21u, 24, 0, KEY, CLR_NONE);
    added("default", 0x21u, 32, 0, CLR_DEFAULT, CLR_NONE);
    added("absent", 0x21u, 32, 0, 0x00123456u, CLR_NONE);
    added("none", 0x21u, 32, 0, CLR_NONE, CLR_NONE);
    list = ImageList_Create(CX, CY, 0x21u, 1, 1);
    image = keyed(32, 0);
    SetLastError(MARK);
    answer("null_list", (DWORD)ImageList_AddMasked(NULL, image, KEY));
    answer("null_image", (DWORD)ImageList_AddMasked(list, NULL, KEY));
    DeleteObject(image);
    ImageList_Destroy(list);
    put("imagemasked: end\r\n");
    ExitProcess(42);
}
