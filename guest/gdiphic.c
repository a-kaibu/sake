/* GdipCreateBitmapFromHICON の測定: アイコンの種類ごとに、できる絵の形と画素を書く。 */
#include "gdiplus.h"
#include "gdipbmp.h"
#include "gdi.h"

typedef struct {
    BOOL icon;
    DWORD x, y;
    HBITMAP mask, color;
} ICONDATA;

IMPORT DWORD WINAPI GdipCreateBitmapFromHICON(HANDLE icon, GPOBJ *made);
IMPORT DWORD WINAPI GdipGetImagePixelFormat(GPOBJ image, DWORD *format);
IMPORT DWORD WINAPI GdipGetImageWidth(GPOBJ image, UINT *width);
IMPORT DWORD WINAPI GdipGetImageHeight(GPOBJ image, UINT *height);
IMPORT DWORD WINAPI GdipGetImageFlags(GPOBJ image, UINT *flags);
IMPORT DWORD WINAPI GdipGetImageHorizontalResolution(GPOBJ image, DWORD *dpi);
IMPORT DWORD WINAPI GdipGetImagePaletteSize(GPOBJ image, int *size);
IMPORT HBITMAP WINAPI CreateBitmap(int w, int h, UINT planes, UINT bits, const void *data);
IMPORT HANDLE WINAPI CreateIconIndirect(ICONDATA *data);
IMPORT BOOL WINAPI DestroyIcon(HANDLE icon);
IMPORT HANDLE WINAPI LoadCursorA(HANDLE module, const char *name);
IMPORT DWORD WINAPI GdipCloneImage(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipBitmapSetPixel(GPOBJ bitmap, int x, int y, DWORD color);
IMPORT DWORD WINAPI GdipImageRotateFlip(GPOBJ image, int type);
IMPORT HANDLE WINAPI CreateIconFromResourceEx(const BYTE *bits, DWORD size, BOOL icon, DWORD version, int w, int h, UINT flags);
IMPORT HANDLE WINAPI CreateIcon(HANDLE instance, int w, int h, BYTE planes, BYTE bits, const void *and_bits, const void *xor_bits);

static void shape(GPOBJ image) {
    UINT w = 0, h = 0, flags = 0;
    DWORD format = 0, dx = 0;
    int size = -1, x, y;
    BITMAPDATA data;
    GdipGetImageWidth(image, &w);
    GdipGetImageHeight(image, &h);
    GdipGetImagePixelFormat(image, &format);
    GdipGetImageFlags(image, &flags);
    GdipGetImageHorizontalResolution(image, &dx);
    GdipGetImagePaletteSize(image, &size);
    say_words(&w, 1);
    say_words(&h, 1);
    say_words(&format, 1);
    say_words(&flags, 1);
    say_words(&dx, 1);
    say_dec((DWORD)size);
    end_line();
    say("pixels");
    for (y = 0; y < (int)h && y < 4; y++) {
        for (x = 0; x < (int)w && x < 4; x++) {
            DWORD color = 0;
            GdipBitmapGetPixel(image, x, y, &color);
            say_words(&color, 1);
        }
    }
    end_line();
    {
        GPOBJ copy = NULL;
        UINT after[3] = {0, 0, 0};
        say("flags");
        SetLastError(MARK);
        say_status(GdipCloneImage(image, &copy));
        GdipGetImageFlags(copy, &after[0]);
        say_status(GdipBitmapSetPixel(copy, 0, 0, 0x80102030u));
        GdipGetImageFlags(copy, &after[1]);
        say_status(GdipImageRotateFlip(image, 1));
        GdipGetImageFlags(image, &after[2]);
        say_words(after, 3);
        GdipDisposeImage(copy);
        end_line();
    }
    say("lock");
    if (GdipBitmapLockBits(image, NULL, 1, format, &data) == 0) {
        say_words((const DWORD *)&data.stride, 1);
        GdipBitmapUnlockBits(image, &data);
    }
    end_line();
}

static void from(const char *name, HANDLE icon, int destroy) {
    GPOBJ image = (GPOBJ)(DWORD)UNSET;
    DWORD status;
    say(name);
    say_dec(icon == NULL ? 0u : 1u);
    end_line();
    SetLastError(MARK);
    status = GdipCreateBitmapFromHICON(icon, &image);
    say_status(status);
    say(" ");
    say_dec(image == NULL ? 0u : image == (GPOBJ)(DWORD)UNSET ? 1u : 2u);
    end_line();
    if (destroy) {
        DestroyIcon(icon);
    }
    if (status == 0) {
        shape(image);
        GdipDisposeImage(image);
    }
}

static HBITMAP mono(int w, int h, unsigned char first) {
    static unsigned char bits[64];
    int i;
    for (i = 0; i < (int)sizeof bits; i++) {
        bits[i] = (unsigned char)(first + i * 0x55);
    }
    return CreateBitmap(w, h, 1, 1, bits);
}

static HBITMAP dib(int w, int h, int depth, int alpha) {
    static BITMAPINFO256 info;
    unsigned char *pixels = NULL;
    HBITMAP made;
    DWORD i, stride = (((DWORD)w * (DWORD)depth + 31) / 32) * 4;
    info.header.size = sizeof info.header;
    info.header.width = w;
    info.header.height = -h;
    info.header.planes = 1;
    info.header.bit_count = (WORD)depth;
    for (i = 0; i < 256; i++) {
        ((DWORD *)&info.colors)[i] = i * 0x030507u & 0xffffffu;
    }
    made = CreateDIBSection(NULL, &info, 0, (LPVOID *)&pixels, NULL, 0);
    for (i = 0; i < stride * (DWORD)h; i++) {
        pixels[i] = (unsigned char)(i * 37u + 11u);
    }
    if (depth == 32) {
        for (i = 3; i < stride * (DWORD)h; i += 4) {
            pixels[i] = alpha == 0 ? 0 : alpha == 255 ? 255 : (unsigned char)(i * 16u);
        }
    }
    return made;
}

static HANDLE make(BOOL icon, HBITMAP mask, HBITMAP color) {
    ICONDATA data;
    HANDLE made;
    data.icon = icon;
    data.x = 1;
    data.y = 2;
    data.mask = mask;
    data.color = color;
    made = CreateIconIndirect(&data);
    DeleteObject(mask);
    if (color != NULL) {
        DeleteObject(color);
    }
    return made;
}

static HANDLE resource(int depth, int alpha, BOOL icon) {
    static unsigned char data[4 + 40 + 64 + 16];
    unsigned char *image = data + 4;
    DWORD i, stride = ((4u * (DWORD)depth + 31) / 32) * 4, size = 40 + stride * 4 + 16;
    for (i = 0; i < sizeof data; i++) {
        data[i] = 0;
    }
    *(WORD *)data = 1;
    *(WORD *)(data + 2) = 2;
    *(DWORD *)image = 40;
    *(DWORD *)(image + 4) = 4;
    *(DWORD *)(image + 8) = 8;
    *(WORD *)(image + 12) = 1;
    *(WORD *)(image + 14) = (WORD)depth;
    for (i = 0; i < stride * 4; i++) {
        image[40 + i] = (unsigned char)(i * 37u + 11u);
    }
    if (depth == 32) {
        for (i = 3; i < stride * 4; i += 4) {
            image[40 + i] = (unsigned char)(alpha != 0 ? i * 16u : 0u);
        }
    }
    for (i = 0; i < 16; i += 4) {
        image[40 + stride * 4 + i] = (unsigned char)(0x30u + i);
    }
    return CreateIconFromResourceEx(icon ? image : data, icon ? size : size + 4, icon, 0x30000, 4, 4, 0);
}

void entry(void) {
    DWORD token;
    HANDLE icon;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    from("argb", make(TRUE, mono(4, 4, 0x33), dib(4, 4, 32, 1)), 1);
    from("argb_opaque", make(TRUE, mono(4, 4, 0x33), dib(4, 4, 32, 255)), 0);
    from("argb_no_alpha", make(TRUE, mono(4, 4, 0x33), dib(4, 4, 32, 0)), 1);
    from("rgb24", make(TRUE, mono(4, 4, 0x33), dib(4, 4, 24, 0)), 1);
    from("indexed8", make(TRUE, mono(4, 4, 0x33), dib(4, 4, 8, 0)), 1);
    from("mono", make(TRUE, mono(4, 8, 0x33), NULL), 1);
    from("cursor", make(FALSE, mono(4, 4, 0x0f), dib(4, 4, 24, 0)), 1);
    from("cursor32", make(FALSE, mono(4, 4, 0x33), dib(4, 4, 32, 1)), 1);
    from("mono8", make(TRUE, mono(8, 16, 0x33), NULL), 1);
    from("mono_cursor", make(FALSE, mono(8, 16, 0x33), NULL), 1);
    from("arrow_cursor", LoadCursorA(NULL, (const char *)32512), 0);
    from("res32", resource(32, 1, TRUE), 1);
    from("res32_no_alpha", resource(32, 0, TRUE), 1);
    from("res24", resource(24, 0, TRUE), 1);
    from("res_cursor", resource(32, 1, FALSE), 1);
    {
        static const unsigned char plane[16] = {0x30, 0, 0x50, 0, 0x90, 0, 0xf0, 0, 0x30, 0, 0x50, 0, 0x90, 0, 0xf0, 0};
        from("create_icon", CreateIcon(NULL, 4, 4, 1, 1, plane, plane + 8), 1);
    }
    from("wide", make(TRUE, mono(5, 3, 0x33), dib(5, 3, 32, 1)), 1);
    from("null", NULL, 0);
    from("bad", (HANDLE)(DWORD)0x12345678, 0);
    icon = make(TRUE, mono(4, 4, 0x33), dib(4, 4, 24, 0));
    SetLastError(MARK);
    say("null_out");
    say_status(GdipCreateBitmapFromHICON(NULL, NULL));
    end_line();
    SetLastError(MARK);
    say("icon_null_out");
    say_status(GdipCreateBitmapFromHICON(icon, NULL));
    end_line();
    DestroyIcon(icon);
    from("destroyed", icon, 0);
    GdiplusShutdown(token);
    say_dec(GdipCreateBitmapFromHICON(NULL, NULL));
    end_line();
    gp_flush();
    ExitProcess(42);
}
