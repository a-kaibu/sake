/*
 * 大きさの違うアイコンを画像の並びに足す (ImageList_ReplaceIcon) ゲスト。
 *
 * 前半はマスクの一つの列 (行) だけを描くアイコンで、縮めたときの畳み方を問う。後半は大きさの組と色の面の形ごとに、帯の色とマスクの
 * FNV-1a を問う。
 */
#include "out.h"
#include "gdi.h"

typedef struct {
    BOOL icon;
    DWORD x;
    DWORD y;
    HBITMAP mask;
    HBITMAP color;
} ICONINFO;
typedef struct {
    HBITMAP image;
    HBITMAP mask;
    int unused1;
    int unused2;
    RECT rect;
} IMAGEINFO;

IMPORT HANDLE WINAPI ImageList_Create(int cx, int cy, UINT flags, int initial, int grow);
IMPORT BOOL WINAPI ImageList_Destroy(HANDLE list);
IMPORT int WINAPI ImageList_ReplaceIcon(HANDLE list, int index, HICON icon);
IMPORT BOOL WINAPI ImageList_GetImageInfo(HANDLE list, int index, IMAGEINFO *info);
IMPORT int WINAPI GetDIBits(HDC dc, HBITMAP bitmap, UINT start, UINT lines, void *bits, void *info, UINT usage);
IMPORT HBITMAP WINAPI CreateBitmap(int width, int height, UINT planes, UINT bpp, const void *bits);
IMPORT HICON WINAPI CreateIconIndirect(ICONINFO *info);
IMPORT BOOL WINAPI DestroyIcon(HICON icon);

static BITMAPINFO256 info;
static DWORD state;

static DWORD next(void) {
    state = state * 1103515245u + 12345u;
    return (state >> 16) ^ (state << 13);
}

static HBITMAP section(int width, int height, DWORD **bits) {
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = -height;
    info.header.planes = 1;
    info.header.bit_count = 32;
    info.header.compression = BI_RGB;
    return CreateDIBSection(NULL, &info, 0, (void **)bits, NULL, 0);
}

/* 色の面: kind 0 は位置の色 (B = 0x30 * x、G = 0x30 * y)、1 は乱数、2 は乱数と上の 8 ビット。 */
static HICON icon_of(int w, int h, int kind, int masked) {
    ICONINFO ic;
    DWORD *bits;
    static BYTE mask[64 * 64];
    int x, y, row = (w + 15) / 16 * 2;
    HICON icon;
    ic.icon = TRUE;
    ic.x = ic.y = 0;
    ic.color = section(w, h, &bits);
    for (y = 0; y < h; y++) {
        for (x = 0; x < w; x++) {
            DWORD v = next();
            bits[y * w + x] = kind == 0 ? (DWORD)((y * 0x30 + 0x10) << 8 | (x * 0x30 + 0x10)) | 0x600000u : (kind == 1 ? v & 0xffffffu : v);
        }
    }
    for (x = 0; x < (int)sizeof mask; x++) {
        mask[x] = 0;
    }
    for (y = 0; y < h; y++) {
        for (x = 0; x < w; x++) {
            if (masked && (next() & 1u)) {
                mask[y * row + x / 8] |= (BYTE)(0x80 >> x % 8);
            }
        }
    }
    ic.mask = CreateBitmap(w, h, 1, 1, mask);
    GdiFlush();
    icon = CreateIconIndirect(&ic);
    DeleteObject(ic.mask);
    DeleteObject(ic.color);
    return icon;
}


IMPORT COLORREF WINAPI ImageList_SetBkColor(HANDLE list, COLORREF color);

static DWORD pixels[256 * 128];

/* 帯を読んで、左上の dw×dh を pixels の先頭に詰める。 */
static void read_cell(HBITMAP bitmap, int dw, int dh) {
    static DWORD buffer[256 * 128];
    static BITMAPINFO256 q;
    BITMAP shape;
    HDC dc = CreateCompatibleDC(NULL);
    int x, y;
    GetObjectA(bitmap, sizeof shape, &shape);
    q.header.size = sizeof(BITMAPINFOHEADER);
    q.header.width = shape.width;
    q.header.height = -shape.height;
    q.header.planes = 1;
    q.header.bit_count = 32;
    q.header.compression = BI_RGB;
    GetDIBits(dc, bitmap, 0, (UINT)shape.height, buffer, &q, DIB_RGB_COLORS);
    DeleteDC(dc);
    for (y = 0; y < dh; y++) {
        for (x = 0; x < dw; x++) {
            pixels[y * dw + x] = buffer[y * shape.width + x];
        }
    }
}

/* マスクの画素 (x, y) だけが描くアイコン (他は透ける) の、色の面が黒の 32 ビットのアイコン。 */
static HICON dot(int w, int h, int ox, int oy) {
    static BYTE mask[64 * 64];
    ICONINFO ic;
    DWORD *bits;
    int x, y, row = (w + 15) / 16 * 2;
    HICON icon;
    ic.icon = TRUE;
    ic.x = ic.y = 0;
    ic.color = section(w, h, &bits);
    for (x = 0; x < (int)sizeof mask; x++) {
        mask[x] = 0xff;
    }
    for (y = 0; y < h; y++) {
        for (x = 0; x < w; x++) {
            bits[y * w + x] = 0;
            if (x == ox && (oy < 0 || y == oy)) {
                mask[y * row + x / 8] &= (BYTE)~(0x80 >> x % 8);
            }
            if (ox < 0 && y == oy) {
                mask[y * row + x / 8] &= (BYTE)~(0x80 >> x % 8);
            }
        }
    }
    ic.mask = CreateBitmap(w, h, 1, 1, mask);
    GdiFlush();
    icon = CreateIconIndirect(&ic);
    DeleteObject(ic.mask);
    DeleteObject(ic.color);
    return icon;
}

/* 元の列 (行) i だけを描くマスクを s → d に縮め、先のどの列 (行) が描くかを 1 行に書く。 */
static void map(int s, int d, int down) {
    int i, j;
    put(down ? "y" : "x");
    put(" ");
    put_hex((DWORD)s);
    put(" ");
    put_hex((DWORD)d);
    for (i = 0; i < s; i++) {
        HANDLE list = ImageList_Create(down ? 2 : d, down ? d : 2, 0x21u, 1, 1);
        HICON icon = down ? dot(2, s, -1, i) : dot(s, 2, i, -1);
        IMAGEINFO in;
        ImageList_ReplaceIcon(list, -1, icon);
        put(" ");
        if (ImageList_GetImageInfo(list, 0, &in)) {
            read_cell(in.mask, down ? 2 : d, down ? d : 2);
            for (j = 0; j < d; j++) {
                put((pixels[down ? j * 2 : j] & 0xffffffu) == 0 ? "1" : "0");
            }
        }
        DestroyIcon(icon);
        ImageList_Destroy(list);
    }
    put("\r\n");
}

static DWORD fnv(DWORD h, int count) {
    int i, k;
    for (i = 0; i < count; i++) {
        for (k = 0; k < 4; k++) {
            h = (h ^ (pixels[i] >> (8 * k) & 0xffu)) * 16777619u;
        }
    }
    return h;
}

/* kind 3 は白黒のアイコン (hbmColor なし、マスクは高さの 2 倍の乱数)。 */
static HICON mono(int w, int h) {
    static BYTE mask[64 * 64];
    ICONINFO ic;
    int x, y, row = (w + 15) / 16 * 2;
    HICON icon;
    for (x = 0; x < (int)sizeof mask; x++) {
        mask[x] = 0;
    }
    for (y = 0; y < 2 * h; y++) {
        for (x = 0; x < w; x++) {
            if (next() & 1u) {
                mask[y * row + x / 8] |= (BYTE)(0x80 >> x % 8);
            }
        }
    }
    ic.icon = TRUE;
    ic.x = ic.y = 0;
    ic.color = NULL;
    ic.mask = CreateBitmap(w, 2 * h, 1, 1, mask);
    icon = CreateIconIndirect(&ic);
    DeleteObject(ic.mask);
    return icon;
}

static void one(int sw, int sh, int dw, int dh, int kind, int back) {
    HANDLE list = ImageList_Create(dw, dh, 0x21u, 1, 1);
    HICON icon;
    IMAGEINFO in;
    state = 0x1234u + (DWORD)(kind * 7 + sw + sh * 3 + dw * 5 + dh * 11);
    icon = kind == 3 ? mono(sw, sh) : icon_of(sw, sh, kind, 1);
    if (back) {
        ImageList_SetBkColor(list, 0x00c0a060u);
    }
    ImageList_ReplaceIcon(list, -1, icon);
    put_hex((DWORD)sw);
    put(" ");
    put_hex((DWORD)sh);
    put(" ");
    put_hex((DWORD)dw);
    put(" ");
    put_hex((DWORD)dh);
    put(" ");
    put_hex((DWORD)kind);
    put(" ");
    put_hex((DWORD)back);
    if (ImageList_GetImageInfo(list, 0, &in)) {
        read_cell(in.image, dw, dh);
        put(" c=");
        put_hex(fnv(2166136261u, dw * dh));
        read_cell(in.mask, dw, dh);
        put(" m=");
        put_hex(fnv(2166136261u, dw * dh));
    }
    put("\r\n");
    DestroyIcon(icon);
    ImageList_Destroy(list);
}

void entry(void) {
    static const int sizes[][4] = {
        { 4, 4, 4, 1 }, { 4, 4, 1, 4 }, { 1, 4, 3, 3 }, { 4, 1, 3, 3 }, { 3, 3, 1, 1 }, { 1, 1, 4, 4 }, { 8, 8, 4, 8 }, { 8, 8, 8, 4 },
        { 8, 4, 4, 4 }, { 8, 8, 2, 2 }, { 12, 12, 4, 4 }, { 16, 16, 8, 8 }, { 5, 5, 3, 3 }, { 3, 3, 7, 7 }, { 6, 6, 3, 3 },
        { 16, 16, 32, 32 }, { 32, 32, 16, 16 }, { 48, 48, 16, 16 }, { 16, 16, 48, 48 }, { 32, 32, 24, 24 }, { 24, 24, 32, 32 },
        { 32, 32, 48, 48 }, { 48, 48, 32, 32 }, { 16, 16, 20, 20 }, { 32, 32, 20, 20 }, { 32, 32, 15, 17 }, { 17, 15, 32, 32 },
    };
    int i, s, d, kind;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("iconsize: start\r\n");
    for (s = 2; s <= 17; s++) {
        for (d = 1; d < s; d++) {
            map(s, d, 0);
            map(s, d, 1);
        }
    }
    map(32, 24, 0);
    map(32, 15, 0);
    map(48, 16, 0);
    map(48, 20, 1);
    for (i = 0; i < (int)(sizeof sizes / sizeof sizes[0]); i++) {
        for (kind = 0; kind < 4; kind++) {
            one(sizes[i][0], sizes[i][1], sizes[i][2], sizes[i][3], kind, 0);
            one(sizes[i][0], sizes[i][1], sizes[i][2], sizes[i][3], kind, 1);
        }
    }
    put("iconsize: ok\r\n");
    ExitProcess(42);
}
