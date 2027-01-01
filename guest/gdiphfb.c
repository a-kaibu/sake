/*
 * GdipCreateBitmapFromHBITMAP の測定: GDI のビットマップの種類ごとに、できる絵の大きさ・色の並び・画素・色表を書く。
 */
#include "gdiplus.h"
#include "gdipbmp.h"
#include "gdi.h"

IMPORT DWORD WINAPI GdipCreateBitmapFromHBITMAP(HBITMAP bitmap, HANDLE palette, GPOBJ *made);
IMPORT DWORD WINAPI GdipGetImagePixelFormat(GPOBJ image, DWORD *format);
IMPORT DWORD WINAPI GdipGetImageWidth(GPOBJ image, UINT *width);
IMPORT DWORD WINAPI GdipGetImageHeight(GPOBJ image, UINT *height);
IMPORT DWORD WINAPI GdipGetImageFlags(GPOBJ image, UINT *flags);
IMPORT DWORD WINAPI GdipGetImageHorizontalResolution(GPOBJ image, DWORD *dpi);
IMPORT DWORD WINAPI GdipGetImageVerticalResolution(GPOBJ image, DWORD *dpi);
IMPORT DWORD WINAPI GdipGetImagePaletteSize(GPOBJ image, int *size);
IMPORT HBITMAP WINAPI CreateBitmap(int w, int h, UINT planes, UINT bits, const void *data);
IMPORT HBITMAP WINAPI CreateCompatibleBitmap(HDC dc, int w, int h);
IMPORT HDC WINAPI GetDC(HANDLE window);

static DWORD palette_words[262];
/* 写しや回転で作った画素の行の余りは、GDI+ が値を決めないので 0 として書く。 */
static BOOL masked;

IMPORT DWORD WINAPI GdipCloneImage(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipImageRotateFlip(GPOBJ image, int type);

static void image_shape(GPOBJ image) {
    UINT w = 0, h = 0, flags = 0;
    DWORD format = 0, dx = 0, dy = 0;
    int size = -1;
    int x, y;
    GdipGetImageWidth(image, &w);
    GdipGetImageHeight(image, &h);
    GdipGetImagePixelFormat(image, &format);
    GdipGetImageFlags(image, &flags);
    GdipGetImageHorizontalResolution(image, &dx);
    GdipGetImageVerticalResolution(image, &dy);
    say_words(&w, 1);
    say_words(&h, 1);
    say_words(&format, 1);
    say_words(&flags, 1);
    say_words(&dx, 1);
    say_words(&dy, 1);
    say_status(GdipGetImagePaletteSize(image, &size));
    say(" ");
    say_dec((DWORD)size);
    if (size > 0 && size <= (int)sizeof palette_words) {
        say_status(GdipGetImagePalette(image, palette_words, size));
        say_words(palette_words, 10);
        say_words(palette_words + size / 4 - 4, 4);
    }
    end_line();
    say("pixels");
    for (y = 0; y < (int)h && y < 3; y++) {
        for (x = 0; x < (int)w && x < 5; x++) {
            DWORD color = 0;
            GdipBitmapGetPixel(image, x, y, &color);
            say_words(&color, 1);
        }
    }
    end_line();
    {
        BITMAPDATA data;
        say("lock");
        if (GdipBitmapLockBits(image, NULL, 1, format, &data) == 0) {
            UINT bits = (format >> 8) & 0xff;
            say_words((const DWORD *)&data.stride, 1);
            for (y = 0; y < (int)h && y < 3; y++) {
                static unsigned char row[64];
                const unsigned char *from_row = (const unsigned char *)data.scan0 + y * data.stride;
                UINT i, size = (w * bits + 31) / 32 * 4, used = masked ? (w * bits + 7) / 8 : size;
                for (i = 0; i < size && i < sizeof row; i++) {
                    row[i] = i < used ? from_row[i] : 0;
                }
                say_words((const DWORD *)row, size / 4);
            }
            GdipBitmapUnlockBits(image, &data);
        }
        end_line();
    }
}

static void from(const char *name, HBITMAP bitmap, HANDLE palette) {
    GPOBJ image = (GPOBJ)UNSET;
    DWORD status = GdipCreateBitmapFromHBITMAP(bitmap, palette, &image);
    say(name);
    say("=");
    say_status(status);
    say(image == (GPOBJ)UNSET ? " unset" : image == NULL ? " null" : " made");
    if (status == 0) {
        image_shape(image);
        GdipDisposeImage(image);
    } else {
        end_line();
    }
}

static BITMAPINFO256 info;

static HBITMAP section(int w, int h, int bits, DWORD compression, DWORD used) {
    unsigned char *pixels = NULL;
    HBITMAP made;
    DWORD i;
    info.header.size = sizeof info.header;
    info.header.width = w;
    info.header.height = h;
    info.header.planes = 1;
    info.header.bit_count = (WORD)bits;
    info.header.compression = compression;
    info.header.clr_used = used;
    for (i = 0; i < 256; i++) {
        info.colors[i].blue = (BYTE)(i * 7u);
        info.colors[i].green = (BYTE)(i * 5u);
        info.colors[i].red = (BYTE)(i * 3u);
        info.colors[i].reserved = 0;
    }
    if (compression == 3) {
        DWORD *masks = (DWORD *)info.colors;
        masks[0] = 0xf800;
        masks[1] = 0x07e0;
        masks[2] = 0x001f;
    }
    made = CreateDIBSection(NULL, &info, 0, (LPVOID *)&pixels, NULL, 0);
    for (i = 0; pixels != NULL && i < (DWORD)(((w * bits + 31) / 32) * 4 * (h < 0 ? -h : h)); i++) {
        pixels[i] = (unsigned char)(i * 37u + 11u);
    }
    return made;
}

static void sections(void) {
    static const int DEPTH[] = {1, 4, 8, 16, 24, 32};
    DWORD i;
    for (i = 0; i < 6; i++) {
        HBITMAP b = section(5, 3, DEPTH[i], 0, 0);
        say_dec((DWORD)DEPTH[i]);
        from(".bottom_up", b, NULL);
        DeleteObject(b);
        b = section(5, -3, DEPTH[i], 0, 0);
        say_dec((DWORD)DEPTH[i]);
        from(".top_down", b, NULL);
        DeleteObject(b);
    }
    from("565", section(5, 3, 16, 3, 0), NULL);
    from("8used4", section(5, 3, 8, 0, 4), NULL);
}

static void devices(void) {
    static const unsigned char BITS[64] = {0xa5, 0x3c, 0x0f, 0xf0, 0x55, 0xaa, 0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc};
    static const DWORD WORDS[6] = {0x11223344u, 0x80ff8040u, 0x00000000u, 0xffffffffu, 0x01020304u, 0x7f8090a0u};
    HDC screen = GetDC(NULL), memory = CreateCompatibleDC(screen);
    HBITMAP b = CreateBitmap(5, 3, 1, 1, BITS);
    from("mono", b, NULL);
    DeleteObject(b);
    b = CreateBitmap(3, 2, 1, 32, WORDS);
    from("ddb32", b, NULL);
    DeleteObject(b);
    b = CreateBitmap(3, 2, 1, 32, NULL);
    from("ddb32_null", b, NULL);
    DeleteObject(b);
    b = CreateCompatibleBitmap(screen, 3, 2);
    from("compatible", b, NULL);
    SelectObject(memory, b);
    SetPixel(memory, 1, 1, 0x00336699u);
    from("compatible_selected", b, NULL);
    DeleteObject(b);
    DeleteDC(memory);
}

static void refusals(const char *when) {
    GPOBJ image = (GPOBJ)UNSET;
    HBITMAP b = CreateBitmap(2, 2, 1, 32, NULL);
    say(when);
    from(".null", NULL, NULL);
    say(when);
    from(".junk", (HBITMAP)0x1234, NULL);
    say(when);
    from(".brush", (HBITMAP)GetStockObject(0), NULL);
    say(when);
    from(".palette", (HBITMAP)GetStockObject(15), NULL);
    say(when);
    say(".null_out=");
    say_status(GdipCreateBitmapFromHBITMAP(b, NULL, NULL));
    say_status(GdipCreateBitmapFromHBITMAP(NULL, NULL, &image));
    end_line();
    DeleteObject(b);
    say(when);
    from(".deleted", b, NULL);
}

/* 作った後に元を書き換えたとき。 */
static void extras(void) {
    GPOBJ image = NULL;
    HBITMAP b;
    unsigned char *pixels = NULL;
    info.header.width = 2;
    info.header.height = -1;
    info.header.bit_count = 32;
    info.header.compression = 0;
    b = CreateDIBSection(NULL, &info, 0, (LPVOID *)&pixels, NULL, 0);
    pixels[0] = 1;
    GdipCreateBitmapFromHBITMAP(b, NULL, &image);
    pixels[0] = 200;
    say("copy");
    DeleteObject(b);
    image_shape(image);
    GdipDisposeImage(image);
}

/* 写してから書いた絵と、回した絵の画素の並び。 */
static void changes(void) {
    static const int TYPES[] = {0, 1, 2, 4, 6};
    DWORD i;
    GPOBJ image = NULL, other = NULL;
    HBITMAP b = section(5, 3, 24, 0, 0);
    GdipCreateBitmapFromHBITMAP(b, NULL, &image);
    masked = TRUE;
    GdipCloneImage(image, &other);
    GdipBitmapSetPixel(other, 1, 1, 0xff102030u);
    say("clone_written=");
    image_shape(other);
    say("clone_kept=");
    image_shape(image);
    GdipDisposeImage(other);
    GdipBitmapSetPixel(image, 0, 0, 0xff102030u);
    say("written=");
    image_shape(image);
    GdipDisposeImage(image);
    for (i = 0; i < 5; i++) {
        GdipCreateBitmapFromHBITMAP(b, NULL, &image);
        say("turn");
        say_dec((DWORD)TYPES[i]);
        say_status(GdipImageRotateFlip(image, TYPES[i]));
        say(" ");
        image_shape(image);
        GdipDisposeImage(image);
    }
    DeleteObject(b);
}

void entry(void) {
    DWORD token;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    refusals("stopped");
    token = gp_start();
    refusals("started");
    sections();
    devices();
    extras();
    changes();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
