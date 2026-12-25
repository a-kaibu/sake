/* GdipLoadImageFromStream と GdipCreateBitmapFromStream (色の管理の版も) の答え: 画素の形式・旗・パレット・画素、読めないファイルの状態と流れの参照と位置。
 * 正解は Windows の出力 (guest/gdipload.golden)。 */
#include "gdiplus.h"
#include "wicfiles.h"
#include "gdipimages.h"

typedef unsigned char PIXEL_BYTE;

IMPORT DWORD WINAPI GdipLoadImageFromStream(void *stream, GPOBJ *image);
IMPORT DWORD WINAPI GdipGetImageType(GPOBJ image, DWORD *type);
IMPORT DWORD WINAPI GdipGetImagePixelFormat(GPOBJ image, DWORD *format);
IMPORT DWORD WINAPI GdipGetImageWidth(GPOBJ image, DWORD *value);
IMPORT DWORD WINAPI GdipGetImageHeight(GPOBJ image, DWORD *value);
IMPORT DWORD WINAPI GdipGetImageFlags(GPOBJ image, DWORD *value);
IMPORT DWORD WINAPI GdipGetImagePaletteSize(GPOBJ image, int *value);
IMPORT DWORD WINAPI GdipGetImagePalette(GPOBJ image, DWORD *palette, int size);
IMPORT DWORD WINAPI GdipBitmapGetPixel(GPOBJ image, int x, int y, DWORD *color);
IMPORT DWORD WINAPI GdipDisposeImage(GPOBJ image);
IMPORT long WINAPI CreateStreamOnHGlobal(void *memory, DWORD delete_on_release, void **stream);
IMPORT void *WINAPI GlobalAlloc(unsigned flags, DWORD size);
IMPORT void *WINAPI GlobalLock(void *memory);
IMPORT BOOL WINAPI GlobalUnlock(void *memory);

IMPORT DWORD WINAPI GdipCreateBitmapFromStream(void *stream, GPOBJ *image);
IMPORT DWORD WINAPI GdipCreateBitmapFromStreamICM(void *stream, GPOBJ *image);
IMPORT DWORD WINAPI GdipLoadImageFromStreamICM(void *stream, GPOBJ *image);

static DWORD palette[300];

static void value(const char *name, DWORD status, DWORD v) {
    say(" ");
    say(name);
    say("=");
    say_dec(status);
    say(":");
    say_hex(v);
}

static void load(const char *name, const unsigned char *data, DWORD size) {
    void *block = GlobalAlloc(2, size), *stream = NULL;
    unsigned char *to = GlobalLock(block);
    DWORD i, x, y, w = 0, h = 0, v = 0, s;
    int bytes = 0;
    GPOBJ image = NULL;
    for (i = 0; i < size; i++) {
        to[i] = data[i];
    }
    GlobalUnlock(block);
    CreateStreamOnHGlobal(block, 1, &stream);
    say(name);
    SetLastError(MARK);
    s = GdipLoadImageFromStream(stream, &image);
    say(" load=");
    say_status(s);
    if (s == 0) {
        v = UNSET; s = GdipGetImageType(image, &v); value("type", s, v);
        v = UNSET; s = GdipGetImagePixelFormat(image, &v); value("fmt", s, v);
        s = GdipGetImageWidth(image, &w); value("w", s, w);
        s = GdipGetImageHeight(image, &h); value("h", s, h);
        v = UNSET; s = GdipGetImageFlags(image, &v); value("flags", s, v);
        s = GdipGetImagePaletteSize(image, &bytes); value("psize", s, (DWORD)bytes);
        if (bytes > 0 && bytes <= (int)sizeof palette) {
            for (i = 0; i < 300; i++) {
                palette[i] = UNSET;
            }
            s = GdipGetImagePalette(image, palette, bytes);
            say(" pal=");
            say_dec(s);
            say_words(palette, bytes / 4 < 12 ? bytes / 4 : 12);
        }
        say(" px");
        for (y = 0; y < h && y < 8; y++) {
            for (x = 0; x < w && x < 8; x++) {
                v = UNSET;
                GdipBitmapGetPixel(image, (int)x, (int)y, &v);
                say(" ");
                say_hex(v);
            }
        }
        GdipDisposeImage(image);
    }
    end_line();
    gp_flush();
}

typedef struct { const struct vt *lpVtbl; } STREAM;
struct vt {
    long(WINAPI *qi)(STREAM *, const void *, void **);
    DWORD(WINAPI *addref)(STREAM *);
    DWORD(WINAPI *release)(STREAM *);
    long(WINAPI *read)(STREAM *, void *, DWORD, DWORD *);
    void *write;
    long(WINAPI *seek)(STREAM *, long long, DWORD, unsigned long long *);
};

static STREAM *stream_of(const unsigned char *data, DWORD size) {
    void *block = GlobalAlloc(2, size), *stream = NULL;
    unsigned char *to = GlobalLock(block);
    DWORD i;
    for (i = 0; i < size; i++) {
        to[i] = data[i];
    }
    GlobalUnlock(block);
    CreateStreamOnHGlobal(block, 1, &stream);
    return stream;
}

static DWORD refs(STREAM *s) {
    s->lpVtbl->addref(s);
    return s->lpVtbl->release(s);
}

static void at(STREAM *s) {
    unsigned long long p = 0;
    s->lpVtbl->seek(s, 0, 1, &p);
    say(" at=");
    say_dec((DWORD)p);
}

static void tried(const char *name, const unsigned char *data, DWORD size) {
    DWORD v = UNSET;
    GPOBJ image = (GPOBJ)(SIZE_T)UNSET;
    STREAM *stream = stream_of(data, size);
    say(name);
    say(" load=");
    SetLastError(MARK);
    say_status(GdipLoadImageFromStream(stream, &image));
    say(" image=");
    say_hex(image != NULL && image != (GPOBJ)(SIZE_T)UNSET ? 1 : (DWORD)(SIZE_T)image);
    say(" refs=");
    say_dec(refs(stream));
    at(stream);
    if (image != NULL && image != (GPOBJ)(SIZE_T)UNSET) {
        GdipDisposeImage(image);
        say(" after=");
        say_dec(refs(stream));
    }
    stream->lpVtbl->release(stream);
    stream = stream_of(data, size);
    image = (GPOBJ)(SIZE_T)UNSET;
    say(" bitmap=");
    say_status(GdipCreateBitmapFromStream(stream, &image));
    say(" image=");
    say_hex(image != NULL && image != (GPOBJ)(SIZE_T)UNSET ? 1 : (DWORD)(SIZE_T)image);
    say(" refs=");
    say_dec(refs(stream));
    if (image != NULL && image != (GPOBJ)(SIZE_T)UNSET) {
        GdipGetImagePixelFormat(image, &v);
        say(" fmt=");
        say_hex(v);
        GdipDisposeImage(image);
    }
    stream->lpVtbl->release(stream);
    end_line();
    gp_flush();
}

void entry(void) {
    static unsigned char junk[64];
    static const DWORD cut[] = {1, 8, 20, 54, 60};
    DWORD i, k, at_ = 0, token;
    GPOBJ image = (GPOBJ)(SIZE_T)UNSET;
    STREAM *stream;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    stream = stream_of(small, 118);
    say("early=");
    say_dec(GdipLoadImageFromStream(stream, &image));
    say(" image=");
    say_hex((DWORD)(SIZE_T)image);
    end_line();
    token = gp_start();
    say("null=");
    say_dec(GdipLoadImageFromStream(NULL, &image));
    say(" ");
    say_dec(GdipLoadImageFromStream(stream, NULL));
    say(" ");
    say_dec(GdipCreateBitmapFromStream(NULL, &image));
    say(" ");
    say_dec(GdipCreateBitmapFromStream(stream, NULL));
    say(" image=");
    say_hex((DWORD)(SIZE_T)image);
    end_line();
    say("icm=");
    say_dec(GdipLoadImageFromStreamICM(stream, &image));
    say(" ");
    say_dec(GdipCreateBitmapFromStreamICM(stream, &image));
    at(stream);
    end_line();
    for (k = 0; k < sizeof files / sizeof files[0]; k++) {
        load(files[k].name, small + at_, files[k].size);
        at_ += files[k].size;
    }
    at_ = 0;
    for (k = 0; k < sizeof extras / sizeof extras[0]; k++) {
        load(extras[k].name, more + at_, extras[k].size);
        at_ += extras[k].size;
    }
    tried("junk", junk, 64);
    tried("empty", junk, 0);
    at_ = 0;
    for (k = 0; k < sizeof files / sizeof files[0]; k++) {
        for (i = 0; i < sizeof cut / sizeof cut[0]; i++) {
            if (cut[i] < files[k].size) {
                say_dec(cut[i]);
                say(":");
                tried(files[k].name, small + at_, cut[i]);
            }
        }
        say("all:");
        tried(files[k].name, small + at_, files[k].size);
        at_ += files[k].size;
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
