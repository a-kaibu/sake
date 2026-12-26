/*
 * 伸縮か裏返しのある写像の下の化粧のペン (幅 0 と 1) の Polyline・PolylineTo・PolyPolyline と SetPixel・GetPixel。16bit の
 * Hyperoid は MM_ISOTROPIC の y を裏返した縮小の写像で、物体を Polyline と SetPixel で描く。
 *
 * 出力には、実行のたびに変わる値 (ハンドル、アドレス) を含めない。
 */
#include "out.h"
#include "gdi.h"

IMPORT int WINAPI SetMapMode(HDC dc, int mode);
IMPORT BOOL WINAPI SetWindowExtEx(HDC dc, int x, int y, void *out);
IMPORT BOOL WINAPI SetViewportExtEx(HDC dc, int x, int y, void *out);

IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, void *old);
IMPORT BOOL WINAPI LineTo(HDC dc, int x, int y);
IMPORT BOOL WINAPI Polyline(HDC dc, const POINT *points, int count);
IMPORT BOOL WINAPI PolylineTo(HDC dc, const POINT *points, DWORD count);
IMPORT BOOL WINAPI PolyPolyline(HDC dc, const POINT *points, const DWORD *counts, DWORD lines);
IMPORT DWORD WINAPI SetPixel(HDC dc, int x, int y, DWORD color);
IMPORT DWORD WINAPI GetPixel(HDC dc, int x, int y);
IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, DWORD color);
#define SIDE 24

static BITMAPINFO256 info;

static HBITMAP dib(LONG width, LONG height, BYTE **out) {
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = height;
    info.header.planes = 1;
    info.header.bit_count = 32;
    info.header.compression = BI_RGB;
    info.header.size_image = 0;
    info.header.x_per_meter = 0;
    info.header.y_per_meter = 0;
    info.header.clr_used = 0;
    info.header.clr_important = 0;
    return CreateDIBSection(NULL, &info, 0, (void **)out, NULL, 0);
}

static DWORD *pixels;

static void clear(void) {
    int i;
    for (i = 0; i < SIDE * SIDE; i++) {
        pixels[i] = 0x00FFFFFFu;
    }
}

/* 黒は #、白は .、他は ?。DIB は下から上なので上の行から書く。 */
static void dump(const char *tag) {
    int y;
    int x;
    put(tag);
    put("\r\n");
    for (y = SIDE - 1; y >= 0; y--) {
        for (x = 0; x < SIDE; x++) {
            DWORD v = pixels[y * SIDE + x] & 0xFFFFFFu;
            put(v == 0 ? "#" : v == 0xFFFFFFu ? "." : "?");
        }
        put("\r\n");
    }
}


static const POINT SHIP[5] = {{0, 3000}, {2000, -2500}, {0, -1000}, {-2000, -2500}, {0, 3000}};
static const POINT ROCKS[6] = {{-4000, 4000}, {-1500, 3500}, {-3000, 1000}, {3900, -300}, {1200, -3900}, {3100, -3600}};
static const DWORD COUNTS[2] = {3, 3};

/* 写像を置いて、幅 `width` の黒いペンで描く。座標は `scale` で割る (写像の単位の大きさを合わせる)。 */
static void draw(HDC dc, const char *tag, int mode, int extent, int view_x, int view_y, int org_x, int org_y, int scale, int width) {
    POINT points[6];
    HGDIOBJ pen;
    HGDIOBJ old;
    int i;
    SetMapMode(dc, mode);
    SetWindowExtEx(dc, extent, extent, NULL);
    SetViewportExtEx(dc, view_x, view_y, NULL);
    SetViewportOrgEx(dc, org_x, org_y, NULL);
    pen = CreatePen(0, width, 0);
    old = SelectObject(dc, pen);
    put(tag);
    line(" width", (DWORD)width);
    clear();
    for (i = 0; i < 5; i++) {
        points[i].x = SHIP[i].x / scale;
        points[i].y = SHIP[i].y / scale;
    }
    line("polyline", (DWORD)Polyline(dc, points, 5));
    dump("");
    clear();
    for (i = 0; i < 6; i++) {
        points[i].x = ROCKS[i].x / scale;
        points[i].y = ROCKS[i].y / scale;
    }
    line("polypolyline", (DWORD)PolyPolyline(dc, points, COUNTS, 2));
    dump("");
    clear();
    MoveToEx(dc, points[0].x, points[0].y, NULL);
    line("polylineto", (DWORD)PolylineTo(dc, points + 1, 4));
    line("lineto", (DWORD)LineTo(dc, points[5].x, points[5].y));
    dump("");
    clear();
    for (i = 0; i < 6; i++) {
        line("setpixel", SetPixel(dc, points[i].x, points[i].y, 0));
        line("getpixel", GetPixel(dc, points[i].x, points[i].y));
    }
    line("outside", SetPixel(dc, 9000 / scale, 0, 0));
    dump("");
    SelectObject(dc, old);
    DeleteObject(pen);
}

void entry(void) {
    BYTE *bits = NULL;
    HDC dc;
    HBITMAP bitmap;
    int width;
    out = GetStdHandle((DWORD)-11);
    put("mappoly: start\r\n");
    dc = CreateCompatibleDC(NULL);
    bitmap = dib(SIDE, SIDE, &bits);
    pixels = (DWORD *)bits;
    SelectObject(dc, bitmap);
    for (width = 0; width <= 1; width++) {
        draw(dc, "isotropic", 7, 4096, 12, -12, 12, 12, 1, width);
        draw(dc, "fraction", 7, 4096, 11, -9, 11, 13, 1, width);
    }
    draw(dc, "doubled", 8, 1, 2, 2, 12, 12, 700, 0);
    draw(dc, "mirrored", 8, 1, -1, 1, 12, 12, 400, 0);
    DeleteDC(dc);
    DeleteObject(bitmap);
    put("mappoly: end\r\n");
    ExitProcess(42);
}
