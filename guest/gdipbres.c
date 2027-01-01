/* GdipCreateBitmapFromResource の測定: 資源のビットマップの種類ごとに、できる絵の形と画素を書く。 */
#include "gdiplus.h"
#include "gdipbmp.h"
#include "gdi.h"
typedef unsigned short WCHAR;

IMPORT DWORD WINAPI GdipCreateBitmapFromResource(HANDLE instance, const WCHAR *name, GPOBJ *made);
IMPORT DWORD WINAPI GdipGetImagePixelFormat(GPOBJ image, DWORD *format);
IMPORT DWORD WINAPI GdipGetImageWidth(GPOBJ image, UINT *width);
IMPORT DWORD WINAPI GdipGetImageHeight(GPOBJ image, UINT *height);
IMPORT DWORD WINAPI GdipGetImageFlags(GPOBJ image, UINT *flags);
IMPORT DWORD WINAPI GdipGetImageHorizontalResolution(GPOBJ image, DWORD *dpi);
IMPORT DWORD WINAPI GdipGetImageVerticalResolution(GPOBJ image, DWORD *dpi);
IMPORT DWORD WINAPI GdipGetImagePaletteSize(GPOBJ image, int *size);
IMPORT void *WINAPI GetModuleHandleA(const char *name);

static DWORD palette_words[262];

static void shape(GPOBJ image) {
    UINT w = 0, h = 0, flags = 0;
    DWORD format = 0, dx = 0, dy = 0;
    int size = -1, x, y;
    BITMAPDATA data;
    for (x = 0; x < 262; x++) {
        palette_words[x] = 0;
    }
    GdipGetImageWidth(image, &w);
    GdipGetImageHeight(image, &h);
    GdipGetImagePixelFormat(image, &format);
    GdipGetImageFlags(image, &flags);
    GdipGetImageHorizontalResolution(image, &dx);
    GdipGetImageVerticalResolution(image, &dy);
    GdipGetImagePaletteSize(image, &size);
    say_words(&w, 1);
    say_words(&h, 1);
    say_words(&format, 1);
    say_words(&flags, 1);
    say_words(&dx, 1);
    say_words(&dy, 1);
    say(" ");
    say_dec((DWORD)size);
    if (size > 0 && size <= (int)sizeof palette_words && GdipGetImagePalette(image, palette_words, size) == 0) {
        say_words(palette_words, 10);
        if (palette_words[1] == 256) {
            say_words(palette_words + 60, 6);
            say_words(palette_words + 256, 2);
        }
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
    say("lock");
    if (GdipBitmapLockBits(image, NULL, 1, format, &data) == 0) {
        say_words((const DWORD *)&data.stride, 1);
        GdipBitmapUnlockBits(image, &data);
    }
    end_line();
}

static void from(const char *label, HANDLE instance, const WCHAR *name, GPOBJ *out_value) {
    GPOBJ image = (GPOBJ)(DWORD)UNSET;
    DWORD status;
    say(label);
    end_line();
    SetLastError(MARK);
    status = GdipCreateBitmapFromResource(instance, name, out_value == NULL ? NULL : &image);
    say_status(status);
    say(" ");
    say_dec(image == NULL ? 0u : image == (GPOBJ)(DWORD)UNSET ? 1u : 2u);
    end_line();
    if (status == 0) {
        shape(image);
        GdipDisposeImage(image);
    }
}

void entry(void) {
    static const char *NAMES[] = {"b1", "b4", "b8", "b16", "b24", "b32", "few", "top", NULL, "fields", "core"};
    static const WCHAR named[] = {'n', 'a', 'm', 'e', 'd', 0};
    static const WCHAR hash[] = {'#', '1', '0', '5', 0};
    static const WCHAR gone[] = {'n', 'o', 'n', 'e', 0};
    GPOBJ other = NULL;
    DWORD token, i;
    HANDLE self;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    self = GetModuleHandleA(NULL);
    for (i = 0; i < 11; i++) {
        if (NAMES[i] == NULL) {
            continue;
        }
        from(NAMES[i], self, (const WCHAR *)(101 + i), &other);
    }
    static const char *MORE[] = {"ppm", "top8", "m32", NULL, "two"};
    for (i = 0; i < 5; i++) {
        if (MORE[i] == NULL) {
            continue;
        }
        from(MORE[i], self, (const WCHAR *)(121 + i), &other);
    }
    from("named", self, named, &other);
    from("hash", self, hash, &other);
    from("null_instance", NULL, (const WCHAR *)101, &other);
    from("missing_id", self, (const WCHAR *)999, &other);
    from("missing_name", self, gone, &other);
    from("null_name", self, NULL, &other);
    from("bad_instance", (HANDLE)(DWORD)0x12345678, (const WCHAR *)101, &other);
    from("null_out", self, (const WCHAR *)101, NULL);
    GdiplusShutdown(token);
    say_dec(GdipCreateBitmapFromResource(self, (const WCHAR *)101, &other));
    end_line();
    gp_flush();
    ExitProcess(42);
}
