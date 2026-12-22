/*
 * 画像の並びへアイコンを足す関数 (ImageList_ReplaceIcon) を問うゲスト。足す画像と帯の書き方は guest/imageops.c と同じ。
 *
 * 同じ大きさ・倍の大きさ・半分の幅のアイコンを CreateIconIndirect で作り、終わりに足す・置き換える・外の番号・NULL を問う。
 */
#include "out.h"
#include "gdi.h"
#include "rows.h"

typedef struct {
    HBITMAP image;
    HBITMAP mask;
    int unused1;
    int unused2;
    RECT rect;
} IMAGEINFO;
typedef struct {
    BOOL icon;
    DWORD x;
    DWORD y;
    HBITMAP mask;
    HBITMAP color;
} ICONINFO;

IMPORT HANDLE WINAPI ImageList_Create(int cx, int cy, UINT flags, int initial, int grow);
IMPORT BOOL WINAPI ImageList_Destroy(HANDLE list);
IMPORT int WINAPI ImageList_Add(HANDLE list, HBITMAP image, HBITMAP mask);
IMPORT int WINAPI ImageList_ReplaceIcon(HANDLE list, int index, HICON icon);
IMPORT COLORREF WINAPI ImageList_GetBkColor(HANDLE list);
IMPORT BOOL WINAPI ImageList_GetIconSize(HANDLE list, int *cx, int *cy);
IMPORT int WINAPI ImageList_GetImageCount(HANDLE list);
IMPORT BOOL WINAPI ImageList_GetImageInfo(HANDLE list, int index, IMAGEINFO *info);
IMPORT int WINAPI GetDIBits(HDC dc, HBITMAP bitmap, UINT start, UINT lines, void *bits, void *info, UINT usage);
IMPORT HBITMAP WINAPI CreateBitmap(int width, int height, UINT planes, UINT bpp, const void *bits);
IMPORT HICON WINAPI CreateIconIndirect(ICONINFO *info);
IMPORT BOOL WINAPI DestroyIcon(HICON icon);

#define MARK 1234u
#define CX 4
#define CY 3
#define ILC_MASK 0x0001u


static void value(const char *name, DWORD v) {
    put(" ");
    put(name);
    put("=");
    put_hex(v);
}

static void newline(void) {
    put("\r\n");
}

/* 答えと最後のエラー。 */
static void answer(const char *name, DWORD v) {
    DWORD error = GetLastError();
    put(name);
    value("answer", v);
    if (error != MARK) {
        value("error", error);
    }
    newline();
    SetLastError(MARK);
}

static HBITMAP section(int width, int height, DWORD **bits) {
    BITMAPINFOHEADER header = {sizeof(BITMAPINFOHEADER), 0, 0, 1, 32, BI_RGB, 0, 0, 0, 0, 0};
    header.width = width;
    header.height = -height;
    return CreateDIBSection(NULL, &header, DIB_RGB_COLORS, (LPVOID *)bits, NULL, 0);
}

/* `images` 枚分の色のビットマップ。`alpha` は画素の上の 8 ビットの作り方 (0 なら 0、1 なら 0xFF、2 なら位置で変わる)。 */
static HBITMAP colors(int width, int height, int first, int alpha) {
    DWORD *bits;
    HBITMAP bitmap = section(width, height, &bits);
    int x;
    int y;
    for (y = 0; y < height; y++) {
        for (x = 0; x < width; x++) {
            DWORD image = (DWORD)(first + x / CX);
            DWORD high = alpha == 0 ? 0 : alpha == 1 ? 0xFFu : (DWORD)((x + y) % 4) * 0x55u;
            DWORD color = 0x400000u + image * 0x101000u + (DWORD)y * 0x2000u + (DWORD)(x % CX) * 0x30u;
            if (alpha == 2) {
                /* 混ぜる画素は前もって掛けておく。 */
                color = ((color >> 16 & 0xFFu) * high / 255u) << 16 | ((color >> 8 & 0xFFu) * high / 255u) << 8 | (color & 0xFFu) * high / 255u;
            }
            bits[y * width + x] = high << 24 | color;
        }
    }
    GdiFlush();
    return bitmap;
}

/* 市松のマスク (1 が透ける)。 */
static HBITMAP checker(int width, int height) {
    static BYTE bits[2 * 64];
    int x;
    int y;
    int row = (width + 15) / 16 * 2;
    for (y = 0; y < 2 * 64; y++) {
        bits[y] = 0;
    }
    for (y = 0; y < height; y++) {
        for (x = 0; x < width; x++) {
            if ((x + y) % 2 != 0) {
                bits[y * row + x / 8] |= (BYTE)(0x80 >> x % 8);
            }
        }
    }
    return CreateBitmap(width, height, 1, 1, bits);
}

static void show_strip(const char *name, HBITMAP bitmap, BOOL pixels) {
    static DWORD buffer[64 * 64];
    static BITMAPINFO256 info;
    unsigned char *raw = (unsigned char *)&info;
    BITMAP shape;
    HDC dc;
    DWORD i;
    put(name);
    if (bitmap == NULL) {
        put(" none\r\n");
        return;
    }
    shape.width = shape.height = 0;
    value("got", (DWORD)GetObjectA(bitmap, sizeof(shape), &shape));
    value("w", (DWORD)shape.width);
    value("h", (DWORD)shape.height);
    value("bytes", (DWORD)shape.width_bytes);
    value("bpp", shape.bits_pixel);
    value("bits", shape.bits != NULL);
    newline();
    if (!pixels || shape.width > 64 || shape.height > 64) {
        return;
    }
    for (i = 0; i < sizeof(info); i++) {
        raw[i] = 0;
    }
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = shape.width;
    info.header.height = -shape.height;
    info.header.planes = 1;
    info.header.bit_count = 32;
    dc = CreateCompatibleDC(NULL);
    GetDIBits(dc, bitmap, 0, (UINT)shape.height, buffer, &info, DIB_RGB_COLORS);
    DeleteDC(dc);
    rows(name, buffer, shape.width, shape.width, shape.height);
}

static void show_list(HANDLE list, BOOL pixels) {
    IMAGEINFO info;
    int cx = 0x77;
    int cy = 0x77;
    info.image = info.mask = NULL;
    ImageList_GetIconSize(list, &cx, &cy);
    value("count", (DWORD)ImageList_GetImageCount(list));
    value("cx", (DWORD)cx);
    value("cy", (DWORD)cy);
    value("back", ImageList_GetBkColor(list));
    newline();
    if (ImageList_GetImageInfo(list, 0, &info)) {
        show_strip("  image", info.image, pixels);
        show_strip("  mask", info.mask, pixels);
    }
    SetLastError(MARK);
}

static HANDLE three(UINT flags, int alpha, BOOL with_mask) {
    HANDLE list = ImageList_Create(CX, CY, flags, 3, 2);
    HBITMAP image = colors(CX * 3, CY, 0, alpha);
    HBITMAP mask = with_mask ? checker(CX * 3, CY) : NULL;
    SetLastError(MARK);
    answer(" add", (DWORD)ImageList_Add(list, image, mask));
    DeleteObject(image);
    if (mask != NULL) {
        DeleteObject(mask);
    }
    return list;
}

static HICON icon_of(int width, int height, int alpha) {
    ICONINFO info;
    HICON icon;
    info.icon = TRUE;
    info.x = info.y = 0;
    info.mask = checker(width, height);
    info.color = colors(width, height, 6, alpha);
    icon = CreateIconIndirect(&info);
    DeleteObject(info.mask);
    DeleteObject(info.color);
    return icon;
}

static void icons(UINT flags) {
    static const int INDICES[] = {-1, 0, 2, -1, 9, -2};
    HICON same = icon_of(CX, CY, 0);
    HICON opaque = icon_of(CX, CY, 1);
    HICON big = icon_of(CX * 2, CY * 2, 0);
    HICON small = icon_of(CX / 2, CY, 0);
    HANDLE list;
    DWORD i;
    put("icons");
    value("flags", flags);
    newline();
    list = three(flags, 0, (flags & ILC_MASK) != 0);
    for (i = 0; i < sizeof(INDICES) / sizeof(INDICES[0]); i++) {
        value("index", (DWORD)INDICES[i]);
        SetLastError(MARK);
        answer("", (DWORD)ImageList_ReplaceIcon(list, INDICES[i], i == 3u ? opaque : same));
        show_list(list, TRUE);
    }
    answer(" big", (DWORD)ImageList_ReplaceIcon(list, 0, big));
    show_list(list, TRUE);
    answer(" small", (DWORD)ImageList_ReplaceIcon(list, 1, small));
    show_list(list, TRUE);
    answer(" null", (DWORD)ImageList_ReplaceIcon(list, 0, NULL));
    answer(" nullnew", (DWORD)ImageList_ReplaceIcon(list, -1, NULL));
    show_list(list, FALSE);
    ImageList_Destroy(list);
    DestroyIcon(same);
    DestroyIcon(opaque);
    DestroyIcon(big);
    DestroyIcon(small);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("imageicon: start\r\n");
    SetLastError(MARK);
    icons(0x21u);
    icons(0x20u);
    icons(0xFFu);
    put("imageicon: end\r\n");
    ExitProcess(42);
}
