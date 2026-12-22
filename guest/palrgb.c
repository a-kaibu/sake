/*
 * 上の 8 ビットに印のある COLORREF (PALETTERGB の 0x02、PALETTEINDEX の 0x01、DIBINDEX の 0x10FF、他) の縦断シナリオ。体験版 b502b06fe9f1
 * (QLIE、Delphi) は、BeginPaint の後に CreateBrushIndirect へ PALETTERGB(0, 0, 0) の色を渡す。
 *
 * 色ごとに、32・24・8 ビットの DIB を選んだメモリの DC で、単色のブラシ (CreateBrushIndirect と CreateSolidBrush) の PatBlt、網かけの
 * ブラシ、ペンの LineTo、SetPixel の画素と答え、GetObjectA の答える色、SetTextColor・SetBkColor の覚える色を書く。8 ビットの DIB の色表は
 * 赤 3・緑 3・青 2 ビット。
 */
#include "out.h"
#include "gdi.h"

typedef struct {
    UINT style;
    COLORREF color;
    DWORD hatch;
} LOGBRUSH;

typedef struct {
    UINT style;
    POINT width;
    COLORREF color;
} LOGPEN;

IMPORT HBRUSH WINAPI CreateBrushIndirect(const LOGBRUSH *brush);
IMPORT HBRUSH WINAPI CreateHatchBrush(int style, COLORREF color);
IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, COLORREF color);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI LineTo(HDC dc, int x, int y);
IMPORT COLORREF WINAPI SetTextColor(HDC dc, COLORREF color);
IMPORT COLORREF WINAPI SetBkColor(HDC dc, COLORREF color);

#define MARK 1234u

static BITMAPINFO256 info;

static void field(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    if (error != MARK) {
        put(" error=");
        put_hex(error);
    }
    SetLastError(MARK);
}

/* 消してから選んだブラシで塗り、左上の画素を書く。 */
static void fill(const char *name, HDC dc, HBRUSH brush) {
    HGDIOBJ old;
    if (brush == NULL) {
        field(name, 0xEEEEEEEEu);
        return;
    }
    PatBlt(dc, 0, 0, 8, 8, WHITENESS);
    old = SelectObject(dc, brush);
    PatBlt(dc, 0, 0, 8, 8, PATCOPY);
    SelectObject(dc, old);
    field(name, GetPixel(dc, 0, 0));
}

static void one(HDC dc, COLORREF color) {
    LOGBRUSH form;
    LOGBRUSH read;
    LOGPEN pen_form;
    HBRUSH brush;
    HGDIOBJ pen;
    HGDIOBJ old;
    put_hex(color);
    SetLastError(MARK);
    form.style = 0;
    form.color = color;
    form.hatch = 0;
    brush = CreateBrushIndirect(&form);
    fill(" indirect", dc, brush);
    read.color = 0;
    GetObjectA(brush, sizeof read, &read);
    field(" object", read.color);
    DeleteObject(brush);
    brush = CreateSolidBrush(color);
    fill(" solid", dc, brush);
    DeleteObject(brush);
    brush = CreateHatchBrush(0, color);
    PatBlt(dc, 0, 0, 8, 8, WHITENESS);
    old = SelectObject(dc, brush);
    PatBlt(dc, 0, 0, 8, 8, PATCOPY);
    SelectObject(dc, old);
    field(" hatch", GetPixel(dc, 0, 3));
    DeleteObject(brush);
    pen = CreatePen(0, 1, color);
    PatBlt(dc, 0, 0, 8, 8, WHITENESS);
    old = SelectObject(dc, pen);
    MoveToEx(dc, 0, 1, NULL);
    LineTo(dc, 6, 1);
    SelectObject(dc, old);
    field(" pen", GetPixel(dc, 2, 1));
    pen_form.color = 0;
    GetObjectA(pen, sizeof pen_form, &pen_form);
    field(" pen_object", pen_form.color);
    DeleteObject(pen);
    PatBlt(dc, 0, 0, 8, 8, WHITENESS);
    field(" set", SetPixel(dc, 1, 1, color));
    field(" pixel", GetPixel(dc, 1, 1));
    SetTextColor(dc, color);
    field(" text", SetTextColor(dc, 0));
    SetBkColor(dc, color);
    field(" back", SetBkColor(dc, 0xFFFFFFu));
    put("\r\n");
}

static void depth(WORD bits) {
    static const COLORREF colors[] = {
        0x00000000u, 0x00123456u, 0x02000000u, 0x02123456u, 0x02FF8040u, 0x020080FFu, 0x02C0C0C0u, 0x02010203u, 0x01000000u,
        0x01000001u, 0x01000007u, 0x01000009u, 0x01000013u, 0x01000014u, 0x010000FFu, 0x01000100u, 0x01120003u, 0x03123456u, 0x04123456u,
        0x10FF0005u, 0x10123456u, 0x80123456u, 0xFE123456u,
    };
    void *pixels;
    HDC dc = CreateCompatibleDC(NULL);
    HBITMAP bitmap;
    HGDIOBJ old;
    unsigned i;
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = 8;
    info.header.height = -8;
    info.header.planes = 1;
    info.header.bit_count = bits;
    for (i = 0; i < 256; i++) {
        info.colors[i].red = (BYTE)((i >> 5) * 255u / 7u);
        info.colors[i].green = (BYTE)((i >> 2 & 7u) * 255u / 7u);
        info.colors[i].blue = (BYTE)((i & 3u) * 85u);
    }
    bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &pixels, NULL, 0);
    old = SelectObject(dc, bitmap);
    put("depth ");
    put_hex(bits);
    put("\r\n");
    for (i = 0; i < sizeof colors / sizeof *colors; i++) {
        one(dc, colors[i]);
    }
    SelectObject(dc, old);
    DeleteObject(bitmap);
    DeleteDC(dc);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("palrgb: start\r\n");
    depth(32);
    depth(24);
    depth(8);
    put("palrgb: exit\r\n");
    ExitProcess(42);
}
