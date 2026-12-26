/*
 * 系のビットマップ (LoadBitmapA(NULL, …)) の OBM_CLOSE・OBM_REDUCE・OBM_ZOOM・OBM_RESTORE の BITMAP と画素を測るシナリオ。
 * 16bit の Hyperoid は自分で描くタイトルバーにこの絵を写す。画素は行ごとに 32 ビットを 8 桁の 16 進で並べて書く。
 * 各呼び出しの前に最後のエラーを 1234 にする。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "paint.h"
#include "gdi.h"
#include "out.h"

IMPORT HBITMAP WINAPI LoadBitmapA(HINSTANCE instance, LPCSTR name);
IMPORT int WINAPI GetDIBits(HDC dc, HGDIOBJ bmp, UINT start, UINT lines, void *bits, void *info, UINT usage);

#define MARK 1234u
#define MOST_WIDE 256
#define MOST_HIGH 128

static DWORD pixels[MOST_WIDE * MOST_HIGH];
static char row[MOST_WIDE * 8 + 1];

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_error(void) {
    DWORD error = GetLastError();
    put_value(" error", error);
    put("\r\n");
}

/* 画素の 32 ビットを 8 桁の 16 進にする。 */
static void put_color(DWORD value, char *to) {
    int i;
    for (i = 0; i < 8; i++) {
        DWORD nibble = (value >> (28 - 4 * i)) & 0xFu;
        to[i] = (char)(nibble < 10 ? '0' + nibble : 'a' + (nibble - 10));
    }
}

static void image(HDC dc, const char *name, UINT id) {
    BITMAPINFOHEADER info;
    BITMAP shape;
    HBITMAP bitmap;
    DWORD got;
    int x, y;
    SetLastError(MARK);
    bitmap = LoadBitmapA(NULL, (LPCSTR)id);
    put(name);
    put(":\r\n");
    put_value("loaded", bitmap != NULL);
    put_error();
    SetLastError(MARK);
    got = (DWORD)GetObjectA(bitmap, sizeof(shape), &shape);
    put_value("object", got);
    put_value(" type", (DWORD)shape.type);
    put_value(" width", (DWORD)shape.width);
    put_value(" height", (DWORD)shape.height);
    put_value(" width_bytes", (DWORD)shape.width_bytes);
    put_value(" planes", shape.planes);
    put_value(" bits", shape.bits_pixel);
    put_value(" null", shape.bits == NULL);
    put_error();
    if (shape.width > MOST_WIDE || shape.height > MOST_HIGH) {
        return;
    }
    info.size = sizeof(info);
    info.width = shape.width;
    info.height = -shape.height;
    info.planes = 1;
    info.bit_count = 32;
    info.compression = BI_RGB;
    info.size_image = 0;
    info.x_per_meter = info.y_per_meter = 0;
    info.clr_used = info.clr_important = 0;
    SetLastError(MARK);
    got = (DWORD)GetDIBits(dc, bitmap, 0, (UINT)shape.height, pixels, &info, DIB_RGB_COLORS);
    put_value("pixels", got);
    put_error();
    for (y = 0; y < shape.height; y++) {
        for (x = 0; x < shape.width; x++) {
            put_color(pixels[y * shape.width + x], row + x * 8);
        }
        row[shape.width * 8] = 0;
        put(row);
        put("\r\n");
    }
    put_value("deleted", (DWORD)DeleteObject(bitmap));
    put("\r\n");
}

void entry(void) {
    HDC screen;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("oembmp: start\r\n");
    screen = GetDC(NULL);
    image(screen, "close", 32754u);
    image(screen, "reduce", 32749u);
    image(screen, "zoom", 32748u);
    image(screen, "restore", 32747u);
    ReleaseDC(NULL, screen);
    put("oembmp: end\r\n");
    ExitProcess(42);
}
