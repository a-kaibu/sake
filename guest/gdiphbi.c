/* GdipCreateHICONFromBitmap の測定: 絵の種類ごとに、できるアイコンの欄と二つの面の画素を書く。 */
#include "gdiplus.h"
#include "gdipbmp.h"
#include "gdi.h"

typedef struct {
    BOOL icon;
    DWORD x, y;
    HBITMAP mask, color;
} ICONDATA;

IMPORT DWORD WINAPI GdipCreateHICONFromBitmap(GPOBJ bitmap, HANDLE *icon);
IMPORT DWORD WINAPI GdipCreateBitmapFromHICON(HANDLE icon, GPOBJ *made);
IMPORT DWORD WINAPI GdipGetImageWidth(GPOBJ image, UINT *width);
IMPORT DWORD WINAPI GdipGetImageHeight(GPOBJ image, UINT *height);
IMPORT BOOL WINAPI GetIconInfo(HANDLE icon, ICONDATA *data);
IMPORT BOOL WINAPI DestroyIcon(HANDLE icon);
IMPORT int WINAPI GetDIBits(HDC dc, HBITMAP bitmap, UINT start, UINT lines, void *bits, void *info, UINT usage);
IMPORT HDC WINAPI GetDC(HANDLE window);

typedef struct {
    LONG type, width, height, width_bytes;
    WORD planes, bpp;
    void *bits;
} SHAPE;

static DWORD pixels[40 * 40];

static void bitmap_of(const char *name, HBITMAP made, int top) {
    SHAPE shape;
    static BITMAPINFO256 info;
    int y, x, rows;
    say(name);
    if (made == NULL) {
        say(" none");
        end_line();
        return;
    }
    say_dec((DWORD)GetObjectA(made, sizeof shape, &shape));
    say(" ");
    say_words((const DWORD *)&shape.width, 3);
    say(" ");
    say_dec(shape.planes);
    say(" ");
    say_dec(shape.bpp);
    info.header.size = sizeof info.header;
    info.header.width = shape.width;
    info.header.height = -shape.height;
    info.header.planes = 1;
    info.header.bit_count = 32;
    rows = GetDIBits(GetDC(NULL), made, 0, (UINT)shape.height, pixels, &info, 0);
    say(" rows");
    say_dec((DWORD)rows);
    end_line();
    for (y = 0; y < rows && y < top; y++) {
        for (x = 0; x < shape.width && x < 8; x++) {
            say_words(&pixels[y * shape.width + x], 1);
        }
        end_line();
    }
}

static void icon_of(HANDLE icon) {
    ICONDATA data;
    GPOBJ back = NULL;
    say("info");
    say_dec((DWORD)GetIconInfo(icon, &data));
    say(" ");
    say_dec((DWORD)data.icon);
    say(" ");
    say_dec(data.x);
    say(" ");
    say_dec(data.y);
    end_line();
    bitmap_of("mask", data.mask, 8);
    bitmap_of("color", data.color, 5);
    SetLastError(MARK);
    say("back");
    say_status(GdipCreateBitmapFromHICON(icon, &back));
    if (back != NULL) {
        int x, y;
        UINT w = 0, h = 0;
        GdipGetImageWidth(back, &w);
        GdipGetImageHeight(back, &h);
        for (y = 0; y < 3 && y < (int)h; y++) {
            for (x = 0; x < 4 && x < (int)w; x++) {
                DWORD color = 0;
                GdipBitmapGetPixel(back, x, y, &color);
                say_words(&color, 1);
            }
        }
        GdipDisposeImage(back);
    }
    end_line();
}

static void from(const char *name, int w, int h, DWORD format, int alpha) {
    static unsigned char data[40 * 40 * 4];
    GPOBJ image = NULL;
    HANDLE icon = (HANDLE)(DWORD)UNSET;
    int i, stride = ((w * (int)((format >> 8) & 0xff) + 31) / 32) * 4;
    DWORD status;
    for (i = 0; i < (int)sizeof data; i++) {
        data[i] = (unsigned char)(i * 37 + 11);
    }
    if (format == 0x26200a || format == 0xe200b) {
        for (i = 3; i < stride * h; i += 4) {
            data[i] = alpha == 1 ? 255 : alpha == 2 ? 0 : alpha == 3 ? (unsigned char)(i / 4 % 3 == 0 ? 0 : 255) : (unsigned char)(i * 5);
        }
    }
    GdipCreateBitmapFromScan0(w, h, stride, format, data, &image);
    say(name);
    end_line();
    SetLastError(MARK);
    status = GdipCreateHICONFromBitmap(image, &icon);
    say_status(status);
    say(" ");
    say_dec(icon == NULL ? 0u : icon == (HANDLE)(DWORD)UNSET ? 1u : 2u);
    end_line();
    if (status == 0) {
        icon_of(icon);
        DestroyIcon(icon);
    }
    GdipDisposeImage(image);
}

void entry(void) {
    DWORD token;
    HANDLE icon = (HANDLE)(DWORD)UNSET;
    GPOBJ image = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    from("argb", 4, 4, 0x26200a, 0);
    from("argb_opaque", 4, 4, 0x26200a, 1);
    from("argb_clear", 4, 4, 0x26200a, 2);
    from("argb_binary", 5, 3, 0x26200a, 3);
    from("pargb", 4, 4, 0xe200b, 0);
    from("rgb32", 4, 4, 0x22009, 0);
    from("rgb24", 5, 3, 0x21808, 0);
    from("rgb565", 4, 4, 0x21006, 0);
    from("indexed8", 4, 4, 0x30803, 0);
    from("indexed1", 5, 3, 0x30101, 0);
    from("indexed4", 5, 3, 0x30402, 0);
    from("rgb555", 4, 4, 0x21005, 0);
    from("argb1555", 4, 4, 0x61007, 0);
    from("argb64", 4, 4, 0x34400d, 0);
    {
        static DWORD edge[4] = {0x01ffffffu, 0x80808080u, 0xfeff8040u, 0xffff8040u};
        GPOBJ made = NULL;
        HANDLE got = NULL;
        BITMAPDATA locked;
        GdipCreateBitmapFromScan0(4, 1, 16, 0x26200a, (PIXEL_BYTE *)edge, &made);
        SetLastError(MARK);
        say("edge");
        say_status(GdipCreateHICONFromBitmap(made, &got));
        end_line();
        icon_of(got);
        DestroyIcon(got);
        GdipBitmapLockBits(made, NULL, 1, 0x26200a, &locked);
        got = (HANDLE)(DWORD)UNSET;
        SetLastError(MARK);
        say("locked");
        say_status(GdipCreateHICONFromBitmap(made, &got));
        say(" ");
        say_dec(got == NULL ? 0u : got == (HANDLE)(DWORD)UNSET ? 1u : 2u);
        end_line();
        GdipBitmapUnlockBits(made, &locked);
        GdipDisposeImage(made);
    }
    from("large", 32, 33, 0x26200a, 3);
    SetLastError(MARK);
    say("null_image");
    say_status(GdipCreateHICONFromBitmap(NULL, &icon));
    say(" ");
    say_dec(icon == (HANDLE)(DWORD)UNSET ? 1u : 2u);
    end_line();
    GdipCreateBitmapFromScan0(2, 2, 0, 0x26200a, NULL, &image);
    SetLastError(MARK);
    say("null_out");
    say_status(GdipCreateHICONFromBitmap(image, NULL));
    end_line();
    GdiplusShutdown(token);
    say_dec(GdipCreateHICONFromBitmap(image, &icon));
    end_line();
    gp_flush();
    ExitProcess(42);
}
