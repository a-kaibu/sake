/*
 * CreateIconIndirect が作るアイコンとカーソルを、GetIconInfo で読み戻して問うゲスト。
 *
 * - `made.<色の形>`: 色の面の形 (画面と同じ・32・24・16・8・1 ビット) と上の 8 ビットごとの、読み戻した面と熱点。
 * - `mono`: 色の面の無いアイコンとカーソル (マスクの高さが二倍、奇数の高さ)。
 * - `sizes`: 色の面とマスクの大きさが違うとき。
 * - `bad`: 無いハンドルと NULL の組。
 * - `ends`: DestroyIcon・DestroyCursor の答えと、消した後のハンドル。
 */
#include "out.h"
#include "gdi.h"
#include "rows.h"

typedef struct {
    BOOL icon;
    DWORD x;
    DWORD y;
    HBITMAP mask;
    HBITMAP color;
} ICONINFO;

IMPORT int WINAPI GetDIBits(HDC dc, HBITMAP bitmap, UINT start, UINT lines, void *bits, void *info, UINT usage);
IMPORT HBITMAP WINAPI CreateBitmap(int width, int height, UINT planes, UINT bpp, const void *bits);
IMPORT HICON WINAPI CreateIconIndirect(ICONINFO *info);
IMPORT BOOL WINAPI GetIconInfo(HICON icon, ICONINFO *info);
IMPORT BOOL WINAPI DestroyIcon(HICON icon);
IMPORT BOOL WINAPI DestroyCursor(HICON icon);

#define MARK 1234u

static void value(const char *name, DWORD v) {
    put(" ");
    put(name);
    put("=");
    put_hex(v);
}

static void error(void) {
    DWORD e = GetLastError();
    if (e != MARK) {
        value("error", e);
    }
    put("\r\n");
    SetLastError(MARK);
}

static void show(const char *name, HBITMAP bitmap) {
    static DWORD buffer[64 * 64];
    static BITMAPINFO256 info;
    BITMAP shape;
    HDC dc;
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
    put("\r\n");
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

static void read_back(HICON icon) {
    ICONINFO info;
    BOOL answer;
    info.icon = 0x77;
    info.x = info.y = 0x77;
    info.mask = info.color = NULL;
    SetLastError(MARK);
    answer = GetIconInfo(icon, &info);
    put("  read");
    value("answer", (DWORD)answer);
    value("icon", (DWORD)info.icon);
    value("x", info.x);
    value("y", info.y);
    error();
    if (answer) {
        show("  mask", info.mask);
        show("  color", info.color);
        DeleteObject(info.mask);
        if (info.color != NULL) {
            DeleteObject(info.color);
        }
    }
}

/* 作って、読み戻して、消す。使った面も消す。 */
static void made(const char *name, BOOL icon, DWORD x, DWORD y, HBITMAP mask, HBITMAP color) {
    ICONINFO info;
    HICON handle;
    info.icon = icon;
    info.x = x;
    info.y = y;
    info.mask = mask;
    info.color = color;
    put(name);
    SetLastError(MARK);
    handle = CreateIconIndirect(&info);
    value("made", handle != NULL);
    error();
    /* 面は写されるので、元を消してから読む。 */
    if (mask != NULL) {
        DeleteObject(mask);
    }
    if (color != NULL) {
        DeleteObject(color);
    }
    if (handle != NULL) {
        read_back(handle);
        SetLastError(MARK);
        put("  destroy");
        value("answer", (DWORD)DestroyIcon(handle));
        error();
    }
}

static HBITMAP dib(int width, int height, int bpp, int alpha) {
    static BITMAPINFO256 info;
    static DWORD fill[16 * 16];
    HBITMAP bitmap;
    LPVOID bits;
    HDC dc;
    int i;
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = -height;
    info.header.planes = 1;
    info.header.bit_count = (WORD)bpp;
    for (i = 0; i < 256; i++) {
        ((DWORD *)((BYTE *)&info + sizeof(BITMAPINFOHEADER)))[i] = (DWORD)i * 0x010203u & 0xFFFFFFu;
    }
    bitmap = CreateDIBSection(NULL, &info, DIB_RGB_COLORS, &bits, NULL, 0);
    for (i = 0; i < width * height; i++) {
        DWORD high = alpha == 0 ? 0 : alpha == 1 ? 0xFFu : (DWORD)(i % 4) * 0x55u;
        fill[i] = high << 24 | (0x402010u + (DWORD)i * 0x0B0705u & 0xFFFFFFu);
    }
    if (bpp == 32) {
        for (i = 0; i < width * height; i++) {
            ((DWORD *)bits)[i] = fill[i];
        }
    } else {
        dc = CreateCompatibleDC(NULL);
        HGDIOBJ old = SelectObject(dc, bitmap);
        for (i = 0; i < width * height; i++) {
            SetPixel(dc, i % width, i / width, (fill[i] & 0xFFu) << 16 | (fill[i] & 0xFF00u) | (fill[i] >> 16 & 0xFFu));
        }
        SelectObject(dc, old);
        DeleteDC(dc);
    }
    GdiFlush();
    return bitmap;
}

static HBITMAP checker(int width, int height) {
    static BYTE bits[2 * 64];
    int i;
    for (i = 0; i < 2 * 64; i++) {
        bits[i] = (BYTE)(i / 2 % 2 != 0 ? 0xAA : i / 2 % 3 != 0 ? 0x55 : 0xF0);
    }
    return CreateBitmap(width, height, 1, 1, bits);
}

static HBITMAP device(int width, int height, UINT bpp) {
    static DWORD bits[16 * 16];
    int i;
    for (i = 0; i < 16 * 16; i++) {
        bits[i] = 0x11223344u + (DWORD)i * 0x07050301u;
    }
    return CreateBitmap(width, height, 1, bpp, bits);
}

void entry(void) {
    ICONINFO info;
    HICON icon;
    HBITMAP gone;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("iconmade: start\r\n");
    made("made.32", TRUE, 1, 2, checker(5, 4), dib(5, 4, 32, 0));
    made("made.32full", TRUE, 1, 2, checker(5, 4), dib(5, 4, 32, 1));
    made("made.32mixed", TRUE, 1, 2, checker(5, 4), dib(5, 4, 32, 2));
    made("made.24", TRUE, 0, 0, checker(5, 4), dib(5, 4, 24, 0));
    made("made.16", TRUE, 0, 0, checker(5, 4), dib(5, 4, 16, 0));
    made("made.8", TRUE, 0, 0, checker(5, 4), dib(5, 4, 8, 0));
    made("made.4", TRUE, 0, 0, checker(5, 4), dib(5, 4, 4, 0));
    made("made.1", TRUE, 0, 0, checker(5, 4), dib(5, 4, 1, 0));
    made("made.device", TRUE, 0, 0, checker(5, 4), device(5, 4, 32));
    made("made.white", TRUE, 0, 0, checker(5, 4), device(5, 4, 1));
    made("made.cursor", FALSE, 1, 2, checker(5, 4), dib(5, 4, 32, 2));
    made("made.far", FALSE, 9, 0xFFFFFFFEu, checker(5, 4), dib(5, 4, 32, 0));
    made("made.true2", 2, 1, 2, checker(5, 4), dib(5, 4, 32, 0));
    made("mask.32", TRUE, 0, 0, dib(5, 4, 32, 0), dib(5, 4, 32, 0));
    made("mask.white32", TRUE, 0, 0, device(5, 4, 32), dib(5, 4, 32, 0));
    made("mono.icon", TRUE, 1, 2, checker(5, 8), NULL);
    made("mono.cursor", FALSE, 1, 2, checker(5, 8), NULL);
    made("mono.odd", TRUE, 1, 2, checker(5, 7), NULL);
    made("mono.one", TRUE, 1, 2, checker(5, 1), NULL);
    made("mono.32", TRUE, 1, 2, dib(5, 8, 32, 0), NULL);
    made("sizes.bigcolor", TRUE, 0, 0, checker(5, 4), dib(7, 6, 32, 0));
    made("sizes.smallcolor", TRUE, 0, 0, checker(7, 6), dib(5, 4, 32, 0));
    made("sizes.tallmask", TRUE, 0, 0, checker(5, 8), dib(5, 4, 32, 0));
    made("bad.nomask", TRUE, 0, 0, NULL, dib(5, 4, 32, 0));
    made("bad.none", TRUE, 0, 0, NULL, NULL);
    gone = checker(5, 4);
    DeleteObject(gone);
    info.icon = TRUE;
    info.x = info.y = 0;
    info.mask = gone;
    info.color = dib(5, 4, 32, 0);
    put("bad.gonemask");
    SetLastError(MARK);
    value("made", CreateIconIndirect(&info) != NULL);
    error();
    info.mask = checker(5, 4);
    gone = dib(5, 4, 32, 0);
    DeleteObject(gone);
    info.color = gone;
    put("bad.gonecolor");
    SetLastError(MARK);
    value("made", CreateIconIndirect(&info) != NULL);
    error();
    /* DC に選んである面。 */
    info.color = dib(5, 4, 32, 0);
    {
        HDC dc = CreateCompatibleDC(NULL);
        HGDIOBJ old = SelectObject(dc, info.color);
        put("held.color");
        SetLastError(MARK);
        icon = CreateIconIndirect(&info);
        value("made", icon != NULL);
        error();
        if (icon != NULL) {
            read_back(icon);
        }
        SelectObject(dc, info.mask);
        put("held.mask");
        SetLastError(MARK);
        icon = CreateIconIndirect(&info);
        value("made", icon != NULL);
        error();
        if (icon != NULL) {
            read_back(icon);
        }
        SelectObject(dc, old);
        DeleteDC(dc);
    }
    info.icon = TRUE;
    icon = CreateIconIndirect(&info);
    SetLastError(MARK);
    put("ends.icon");
    value("cursor", (DWORD)DestroyCursor(icon));
    error();
    put("ends.icon");
    value("again", (DWORD)DestroyIcon(icon));
    error();
    read_back(icon);
    info.icon = FALSE;
    icon = CreateIconIndirect(&info);
    SetLastError(MARK);
    put("ends.cursor");
    value("icon", (DWORD)DestroyIcon(icon));
    error();
    put("ends.cursor");
    value("again", (DWORD)DestroyCursor(icon));
    error();
    put("iconmade: end\r\n");
    ExitProcess(42);
}
