/* 画素を作り直した後の絵の印: 流れから読んだ BMP と GDI のビットマップの絵を、写して書くか回して測る。 */
#include "gdiplus.h"
#include "gdipbmp.h"
#include "gdi.h"

IMPORT DWORD WINAPI GdipCreateBitmapFromHBITMAP(HBITMAP bitmap, HANDLE palette, GPOBJ *made);
IMPORT DWORD WINAPI GdipGetImageFlags(GPOBJ image, UINT *flags);
IMPORT DWORD WINAPI GdipCloneImage(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipImageRotateFlip(GPOBJ image, int type);
IMPORT DWORD WINAPI GdipBitmapSetPixel(GPOBJ bitmap, int x, int y, DWORD color);
IMPORT DWORD WINAPI GdipCreateBitmapFromStream(void *stream, GPOBJ *image);
IMPORT long WINAPI CreateStreamOnHGlobal(void *memory, DWORD delete_on_release, void **stream);
IMPORT void *WINAPI GlobalAlloc(UINT flags, DWORD size);

static void flags(const char *name, GPOBJ image) {
    UINT value = 0;
    SetLastError(MARK);
    say(name);
    say_status(GdipGetImageFlags(image, &value));
    say_words(&value, 1);
    end_line();
}

static void changes(const char *name, GPOBJ image) {
    GPOBJ copy = NULL;
    say(name);
    end_line();
    flags("made", image);
    GdipCloneImage(image, &copy);
    flags("clone", copy);
    say_dec(GdipBitmapSetPixel(copy, 0, 0, 0xff102030u));
    flags("clone_written", copy);
    flags("kept", image);
    say_dec(GdipImageRotateFlip(image, 1));
    flags("turned", image);
    say_dec(GdipImageRotateFlip(image, 4));
    flags("flipped", image);
    GdipDisposeImage(copy);
    GdipDisposeImage(image);
}

static GPOBJ bmp(int bits) {
    static unsigned char file[14 + 40 + 1024 + 64];
    unsigned char *block;
    void *stream = NULL;
    GPOBJ image = NULL;
    DWORD i, colors = bits == 8 ? 256u : 0u, offset = 14 + 40 + colors * 4, stride = ((4u * (DWORD)bits + 31) / 32) * 4, size = offset + stride * 2;
    for (i = 0; i < sizeof file; i++) {
        file[i] = (unsigned char)(i * 7u);
    }
    for (i = 0; i < 14 + 40; i++) {
        file[i] = 0;
    }
    file[0] = 'B';
    file[1] = 'M';
    *(DWORD *)(file + 2) = size;
    *(DWORD *)(file + 10) = offset;
    *(DWORD *)(file + 14) = 40;
    *(DWORD *)(file + 18) = 4;
    *(DWORD *)(file + 22) = 2;
    *(WORD *)(file + 26) = 1;
    *(WORD *)(file + 28) = (WORD)bits;
    block = GlobalAlloc(0, size);
    for (i = 0; i < size; i++) {
        block[i] = file[i];
    }
    CreateStreamOnHGlobal(block, 1, &stream);
    say_dec(GdipCreateBitmapFromStream(stream, &image));
    return image;
}

static GPOBJ handle(int bits) {
    static BITMAPINFO256 info;
    unsigned char *pixels = NULL;
    HBITMAP made;
    GPOBJ image = NULL;
    info.header.size = sizeof info.header;
    info.header.width = 4;
    info.header.height = 2;
    info.header.planes = 1;
    info.header.bit_count = (WORD)bits;
    made = CreateDIBSection(NULL, &info, 0, (LPVOID *)&pixels, NULL, 0);
    GdipCreateBitmapFromHBITMAP(made, NULL, &image);
    DeleteObject(made);
    return image;
}

void entry(void) {
    DWORD token;
    static const int DEPTH[] = {8, 24, 32};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    for (i = 0; i < 3; i++) {
        say_dec((DWORD)DEPTH[i]);
        changes(".file", bmp(DEPTH[i]));
        say_dec((DWORD)DEPTH[i]);
        changes(".handle", handle(DEPTH[i]));
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
