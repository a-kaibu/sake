/*
 * 伸縮か裏返しのある写像の下の GDI の描画: LineTo・Rectangle・PatBlt がどの画素を塗るかを書く。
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
IMPORT BOOL WINAPI Rectangle(HDC dc, int left, int top, int right, int bottom);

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

/* 原点 (`vx`, `vy`)、ウィンドウの伸幅 (`wx`, `wy`)、ビューポートの伸幅 (`ex`, `ey`) の MM_ANISOTROPIC にする。 */
static void mapped(HDC dc, int wx, int wy, int ex, int ey, int vx, int vy) {
    SetMapMode(dc, 8);
    SetWindowExtEx(dc, wx, wy, NULL);
    SetViewportExtEx(dc, ex, ey, NULL);
    SetViewportOrgEx(dc, vx, vy, NULL);
}

static void draw(HDC dc, const char *tag, int wx, int wy, int ex, int ey, int vx, int vy) {
    mapped(dc, wx, wy, ex, ey, vx, vy);
    put(tag);
    put("\r\n");
    clear();
    MoveToEx(dc, 1, 1, NULL);
    LineTo(dc, 9, 4);
    LineTo(dc, 2, 7);
    dump("line");
    clear();
    Rectangle(dc, 1, 1, 8, 6);
    dump("rectangle");
    clear();
    PatBlt(dc, 2, 2, 5, 3, 0x00000042u); /* BLACKNESS */
    dump("patblt");
}

void entry(void) {
    BYTE *bits = NULL;
    HDC dc;
    HBITMAP bitmap;
    out = GetStdHandle((DWORD)-11);
    dc = CreateCompatibleDC(NULL);
    bitmap = dib(SIDE, SIDE, &bits);
    pixels = (DWORD *)bits;
    SelectObject(dc, bitmap);
    draw(dc, "double", 1, 1, 2, 2, 0, 0);
    draw(dc, "fraction", 2, 3, 5, 7, 1, 2);
    draw(dc, "flipped", 1, 1, 2, -2, 0, 22);
    DeleteDC(dc);
    DeleteObject(bitmap);
    put("mapdraw: end\r\n");
    ExitProcess(42);
}
