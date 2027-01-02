/* GdipCloneBitmapArea(I) の長方形、形式の直し方、読んだ絵の写しの旗と元の形式。 */
#include "gdiplus.h"
#include "wicfiles.h"
#include "gdipimages.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipCloneBitmapAreaI(int x, int y, int w, int h, DWORD format, GPOBJ source, GPOBJ *made);
IMPORT DWORD WINAPI GdipCloneBitmapArea(DWORD x, DWORD y, DWORD w, DWORD h, DWORD format, GPOBJ source, GPOBJ *made);
IMPORT DWORD WINAPI GdipGetImageRawFormat(GPOBJ image, DWORD *format);
IMPORT DWORD WINAPI GdipGetImagePixelFormat(GPOBJ image, DWORD *format);
IMPORT DWORD WINAPI GdipGetImageWidth(GPOBJ image, DWORD *v);
IMPORT DWORD WINAPI GdipGetImageHeight(GPOBJ image, DWORD *v);
IMPORT DWORD WINAPI GdipGetImageFlags(GPOBJ image, DWORD *v);
IMPORT DWORD WINAPI GdipGetImageHorizontalResolution(GPOBJ image, DWORD *v);
IMPORT DWORD WINAPI GdipBitmapSetResolution(GPOBJ image, DWORD x, DWORD y);
IMPORT DWORD WINAPI GdipLoadImageFromStream(void *stream, GPOBJ *image);
IMPORT void *WINAPI SHCreateMemStream(const void *data, DWORD size);

int _fltused;
static DWORD src[64];

static void info(GPOBJ made) {
    DWORD v[5] = {0, 0, 0, 0, 0}, raw[4] = {0, 0, 0, 0};
    int x, y;
    GdipGetImageWidth(made, &v[0]);
    GdipGetImageHeight(made, &v[1]);
    GdipGetImagePixelFormat(made, &v[2]);
    GdipGetImageFlags(made, &v[3]);
    GdipGetImageHorizontalResolution(made, &v[4]);
    say_words(v, 5);
    GdipGetImageRawFormat(made, raw);
    say(" raw "); say_hex(raw[0]);
    for (y = 0; y < (int)v[1] && y < 8; y++) {
        for (x = 0; x < (int)v[0] && x < 8; x++) {
            DWORD c = 0xdeadbeef;
            GdipBitmapGetPixel(made, x, y, &c);
            say(" "); say_hex(c);
        }
    }
    end_line();
    gp_flush();
}

static void told(DWORD s, GPOBJ made) {
    say_status(s); say(" "); say_hex((DWORD)(made == 0));
    if (made != 0 && made != (GPOBJ)0x1234) { info(made); GdipDisposeImage(made); } else end_line();
}

static void area(const char *name, int x, int y, int w, int h, DWORD format, GPOBJ source) {
    GPOBJ made = (GPOBJ)0x1234;
    DWORD s;
    say(name); say(" "); SetLastError(MARK);
    s = GdipCloneBitmapAreaI(x, y, w, h, format, source, &made);
    told(s, made);
}

static DWORD bits(int quarters) { union { float f; DWORD d; } u; u.f = (float)quarters / 4.0f; return u.d; }

static void loaded(const char *name, const unsigned char *data, DWORD size) {
    static const DWORD TO[] = {0x21808, 0x22009, 0x26200a};
    GPOBJ image = 0;
    DWORD w = 0, h = 0, format = 0, i;
    if (GdipLoadImageFromStream(SHCreateMemStream(data, size), &image) != 0) return;
    GdipGetImageWidth(image, &w);
    GdipGetImageHeight(image, &h);
    GdipGetImagePixelFormat(image, &format);
    say(name); say(" "); info(image);
    area(" same", 0, 0, (int)w, (int)h, format, image);
    for (i = 0; i < 3; i++) {
        area(" whole", 0, 0, (int)w, (int)h, TO[i], image);
        area(" part", 0, 0, (int)w - 1, (int)h, TO[i], image);
    }
    GdipDisposeImage(image);
}

void entry(void) {
    DWORD token = gp_start(), i, j, at_ = 0;
    GPOBJ image = 0, other = 0, made = 0;
    static const int AREA[][4] = {{2, 2, 4, 4}, {3, 3, 4, 4}, {5, 5, 6, 6}, {6, 6, 10, 10}, {7, 0, 4, 4}, {26, 26, 6, 6}, {27, 0, 5, 5}, {0, 0, 1, 1}, {0, 0, 2, 2}, {4, 0, 1, 4}, {-1, 0, 8, 8}, {-2, 0, 8, 8}, {0, 0, 32, 32}, {0, 0, 33, 32}, {0, 0, 34, 32}, {2, 2, 9, 9}};
    static const DWORD FROM[] = {0x21808, 0x22009, 0x26200a, 0xe200b};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < 64; i++) src[i] = 0x01020304u * (i % 60) + 0x80000000u;
    GdipCreateBitmapFromScan0(8, 8, 32, 0x26200a, (unsigned char *)src, &image);
    area("inner", 1, 2, 3, 4, 0x26200a, image);
    area("whole", 0, 0, 8, 8, 0x26200a, image);
    area("zero", 0, 0, 0, 2, 0x26200a, image);
    area("neg", -1, 0, 2, 2, 0x26200a, image);
    area("past", 7, 7, 2, 2, 0x26200a, image);
    area("negw", 0, 0, -2, 2, 0x26200a, image);
    area("undefined", 0, 0, 2, 2, 0, image);
    area("badformat", 0, 0, 2, 2, 0x1234, image);
    area("gray", 0, 0, 2, 2, 0x101004, image);
    area("nullsrc", 0, 0, 2, 2, 0x26200a, 0);
    say("nullout "); say_status(GdipCloneBitmapAreaI(0, 0, 2, 2, 0x26200a, image, 0)); end_line();
    for (i = 0; i < sizeof AREA / sizeof AREA[0]; i++) {
        DWORD s;
        made = (GPOBJ)0x1234;
        s = GdipCloneBitmapArea(bits(AREA[i][0]), bits(AREA[i][1]), bits(AREA[i][2]), bits(AREA[i][3]), 0x26200a, image, &made);
        say("f "); say_dec(i); say(" "); told(s, made);
    }
    GdipBitmapSetResolution(image, 0x43000000, 0x43000000);
    area("resolution", 0, 0, 2, 2, 0x26200a, image);
    for (i = 0; i < 4; i++) {
        other = new_bitmap(8, 8, FROM[i]);
        for (j = 0; j < 64; j++) GdipBitmapSetPixel(other, (int)(j % 8), (int)(j / 8), src[j]);
        say("from "); say_hex(FROM[i]); say(" "); info(other);
        for (j = 0; j < 4; j++) {
            area(" part", 1, 1, 4, 2, FROM[j], other);
            area(" whole", 0, 0, 8, 8, FROM[j], other);
        }
        GdipDisposeImage(other);
    }
    for (i = 0; i < sizeof files / sizeof files[0]; i++) { loaded(files[i].name, small + at_, files[i].size); at_ += files[i].size; }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
