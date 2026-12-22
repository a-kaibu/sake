/*
 * 白黒のビットマップと色の面の間の転送の縦断シナリオ (gdi32 の BitBlt・StretchBlt・MaskBlt)。
 *
 * - 白黒から色: 0 と 1 の画素が、転送先と転送元の DC の文字と背景の色のどれになるか。面の形式と ROP ごと。
 * - 色から白黒: 転送元の DC の背景の色と、転送先の DC の色のどれで白か黒かが決まるか。
 * - CBM_INIT の 32 ビットと 16 ビットの DIB の、色に使わないビットの立った真っ白の画素。
 */
#include "answer.h"
#include "paint.h"

IMPORT HBITMAP WINAPI CreateBitmap(int width, int height, UINT planes, UINT bits, const void *data);
IMPORT HBITMAP WINAPI CreateDIBitmap(HDC dc, const BITMAPINFOHEADER *header, DWORD init, const void *bits, const void *info, UINT usage);
IMPORT LONG WINAPI GetBitmapBits(HBITMAP bitmap, LONG count, void *bits);
IMPORT COLORREF WINAPI SetTextColor(HDC dc, COLORREF color);
IMPORT COLORREF WINAPI SetBkColor(HDC dc, COLORREF color);
IMPORT int WINAPI SetStretchBltMode(HDC dc, int mode);
IMPORT BOOL WINAPI StretchBlt(HDC to, int x, int y, int cx, int cy, HDC from, int sx, int sy, int scx, int scy, DWORD rop);
IMPORT BOOL WINAPI MaskBlt(HDC to, int x, int y, int cx, int cy, HDC from, int sx, int sy, HBITMAP mask, int mx, int my, DWORD rop);

#define WIDE 8
#define HIGH 2
#define COUNT (WIDE * HIGH)

static const DWORD table[16] = {
    0x00000000u, 0x00FFFFFFu, 0x00FF0000u, 0x0000FF00u, 0x000000FFu, 0x00112233u, 0x00445566u, 0x00778899u,
    0x00C0C0C0u, 0x00808080u, 0x00A05070u, 0x00302010u, 0x00FFFF00u, 0x0000FFFFu, 0x00FF00FFu, 0x00FEFFFFu,
};

static BITMAPINFO256 info;
static DWORD seen[COUNT];
static HDC mono;
static HBITMAP mono_bitmap;

/* 幅 8・高さ 2 の、上の行からの DIB セクションを選んだ DC。 */
static HDC section(WORD bits, DWORD **data) {
    HDC dc = CreateCompatibleDC(NULL);
    LPVOID made;
    DWORD i;
    info.header.size = 40;
    info.header.width = WIDE;
    info.header.height = -HIGH;
    info.header.planes = 1;
    info.header.bit_count = bits;
    for (i = 0; i < 16; i++) {
        ((DWORD *)&info)[10 + i] = table[i];
    }
    info.header.clr_used = bits == 8 ? 16 : 0;
    SelectObject(dc, CreateDIBSection(NULL, &info, 0, &made, NULL, 0));
    *data = made;
    return dc;
}

/* 白黒から色。 */
static void colored(const char *name, HDC dc, DWORD *data, HBITMAP bitmap, DWORD count) {
    static const DWORD rops[] = {SRCCOPY, 0x008800C6u, 0x00660046u, 0x00EE0086u, 0x00330008u, 0x00B8074Au};
    static const DWORD colors[][2] = {
        {0x00000000u, 0x00FFFFFFu}, {0x00332211u, 0x0000FF00u}, {0x000000FFu, 0x00998877u}, {0x00123456u, 0x00123456u}, {0x00FFFFFFu, 0x00000000u},
    };
    DWORD i;
    DWORD j;
    DWORD k;
    SelectObject(dc, CreateSolidBrush(0x00A05070u));
    SetTextColor(mono, 0x00665544u);
    SetBkColor(mono, 0x000000FFu);
    put(name);
    put("\r\n");
    for (i = 0; i < 5; i++) {
        SetTextColor(dc, colors[i][0]);
        SetBkColor(dc, colors[i][1]);
        for (j = 0; j < 6; j++) {
            for (k = 0; k < WIDE; k++) {
                SetPixel(dc, (int)k, 0, table[k] & 0x00FFFFFFu);
                SetPixel(dc, (int)k, 1, table[k + 8] & 0x00FFFFFFu);
            }
            SetLastError(MARK);
            line(" blt", BitBlt(dc, 1, 0, 6, 2, mono, 1, 0, rops[j]));
            GdiFlush();
            if (bitmap) {
                GetBitmapBits(bitmap, sizeof seen, seen);
            }
            words(" row", bitmap ? seen : data, count);
        }
        SetStretchBltMode(dc, 3);
        line(" stretch", StretchBlt(dc, 0, 0, 8, 2, mono, 1, 0, 4, 1, SRCCOPY));
        GdiFlush();
        if (bitmap) {
            GetBitmapBits(bitmap, sizeof seen, seen);
        }
        words(" row", bitmap ? seen : data, count);
    }
    line(" mask", MaskBlt(dc, 0, 0, 8, 2, mono, 0, 0, mono_bitmap, 0, 0, 0xAACC0020u));
    GdiFlush();
    if (bitmap) {
        GetBitmapBits(bitmap, sizeof seen, seen);
    }
    words(" row", bitmap ? seen : data, count);
}

/* 色から白黒。`dc` の画素は表の 16 色。 */
static void reduced(const char *name, HDC dc) {
    static const DWORD backs[] = {0x00FFFFFFu, 0x00000000u, 0x000000FFu, 0x00332211u, 0x00705AA0u, 0x007050A0u, 0x00C0C0C0u, 0x00332210u};
    HDC to = CreateCompatibleDC(NULL);
    HBITMAP bitmap = CreateBitmap(WIDE, HIGH, 1, 1, NULL);
    DWORD i;
    DWORD k;
    WORD rows[2];
    SelectObject(to, bitmap);
    SetTextColor(to, 0x00FFFFFFu);
    SetBkColor(to, 0x000000FFu);
    put(name);
    put("\r\n");
    for (k = 0; k < WIDE; k++) {
        DWORD top = table[k];
        DWORD low = table[k + 8];
        SetPixel(dc, (int)k, 0, (top & 0xFFu) << 16 | (top & 0xFF00u) | (top >> 16 & 0xFFu));
        SetPixel(dc, (int)k, 1, (low & 0xFFu) << 16 | (low & 0xFF00u) | (low >> 16 & 0xFFu));
    }
    for (i = 0; i < 8; i++) {
        SetBkColor(dc, backs[i]);
        put_hex(backs[i]);
        PatBlt(to, 0, 0, 8, 2, BLACKNESS);
        line(" blt", BitBlt(to, 0, 0, 8, 2, dc, 0, 0, SRCCOPY));
        GetBitmapBits(bitmap, sizeof rows, rows);
        line(" rows", (DWORD)rows[0] << 16 | rows[1]);
        BitBlt(to, 0, 0, 8, 2, dc, 0, 0, 0x00330008u);
        GetBitmapBits(bitmap, sizeof rows, rows);
        line(" not", (DWORD)rows[0] << 16 | rows[1]);
        SetStretchBltMode(to, 3);
        StretchBlt(to, 0, 0, 8, 2, dc, 0, 0, 4, 1, SRCCOPY);
        GetBitmapBits(bitmap, sizeof rows, rows);
        line(" stretch", (DWORD)rows[0] << 16 | rows[1]);
    }
    DeleteDC(to);
    DeleteObject(bitmap);
}

/* 色に使わないビットの立った真っ白の画素を白黒へ。 */
static void unused(void) {
    static struct {
        BITMAPINFOHEADER header;
        DWORD rest[8];
    } dib;
    WORD row = 0;
    HBITMAP bitmap;
    dib.header.size = 40;
    dib.header.width = 4;
    dib.header.height = 1;
    dib.header.planes = 1;
    dib.header.bit_count = 32;
    dib.rest[0] = 0x00FFFFFFu;
    dib.rest[1] = 0xFFFFFFFFu;
    dib.rest[2] = 0x01FFFFFFu;
    dib.rest[3] = 0x80FFFFFFu;
    bitmap = CreateDIBitmap(NULL, &dib.header, 4, dib.rest, &dib, 0);
    GetBitmapBits(bitmap, 2, &row);
    line("unused.32", row);
    dib.header.compression = 3;
    dib.rest[0] = 0x00FF0000u;
    dib.rest[1] = 0x0000FF00u;
    dib.rest[2] = 0x000000FFu;
    dib.rest[3] = 0x00FFFFFFu;
    dib.rest[4] = 0xFFFFFFFFu;
    dib.rest[5] = 0x01FFFFFFu;
    dib.rest[6] = 0x80FFFFFFu;
    bitmap = CreateDIBitmap(NULL, &dib.header, 4, dib.rest + 3, &dib, 0);
    GetBitmapBits(bitmap, 2, &row);
    line("unused.fields32", row);
    dib.header.bit_count = 16;
    dib.rest[0] = 0x7C00u;
    dib.rest[1] = 0x03E0u;
    dib.rest[2] = 0x001Fu;
    dib.rest[3] = 0xFFFF7FFFu;
    dib.rest[4] = 0x7FFFFFFFu;
    bitmap = CreateDIBitmap(NULL, &dib.header, 4, dib.rest + 3, &dib, 0);
    GetBitmapBits(bitmap, 2, &row);
    line("unused.fields555", row);
    dib.rest[0] = 0xF800u;
    dib.rest[1] = 0x07E0u;
    bitmap = CreateDIBitmap(NULL, &dib.header, 4, dib.rest + 3, &dib, 0);
    GetBitmapBits(bitmap, 2, &row);
    line("unused.fields565", row);
}

void entry(void) {
    static const WORD bits[HIGH] = {0x0035u, 0x00CAu};
    static const WORD depths[] = {32, 24, 16, 8};
    static const char *names[] = {"dib32", "dib24", "dib16", "dib8"};
    static const DWORD counts[] = {16, 12, 8, 4};
    HBITMAP bitmap;
    HDC device = CreateCompatibleDC(NULL);
    DWORD *data;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    mono = CreateCompatibleDC(NULL);
    mono_bitmap = CreateBitmap(WIDE, HIGH, 1, 1, bits);
    SelectObject(mono, mono_bitmap);
    /* MaskBlt のマスクは、どの DC にも選んでいない別のビットマップ。 */
    mono_bitmap = CreateBitmap(WIDE, HIGH, 1, 1, bits);
    bitmap = CreateBitmap(WIDE, HIGH, 1, 32, NULL);
    SelectObject(device, bitmap);
    for (i = 0; i < 4; i++) {
        HDC dc = section(depths[i], &data);
        colored(names[i], dc, data, NULL, counts[i]);
        reduced(names[i], dc);
    }
    {
        HDC dc = section(32, &data);
        HDC to = CreateCompatibleDC(NULL);
        WORD rows[2];
        bitmap = CreateBitmap(WIDE, HIGH, 1, 1, NULL);
        SelectObject(to, bitmap);
        SetBkColor(dc, 0x00FFFFFFu);
        data[0] = 0x00FFFFFFu;
        data[1] = 0xFFFFFFFFu;
        data[2] = 0x01FFFFFFu;
        line("unused.blt", BitBlt(to, 0, 0, 8, 2, dc, 0, 0, SRCCOPY));
        GetBitmapBits(bitmap, sizeof rows, rows);
        line(" rows", (DWORD)rows[0] << 16 | rows[1]);
        bitmap = CreateBitmap(WIDE, HIGH, 1, 32, NULL);
        SelectObject(device, bitmap);
    }
    colored("device", device, NULL, bitmap, COUNT);
    reduced("device", device);
    unused();
    ExitProcess(42);
}
