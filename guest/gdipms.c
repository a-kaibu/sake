/* SHCreateMemStream の流れからの GdipCreateBitmapFromStream と GdipLoadImageFromStream の答え: 状態、形式、画素、流れの参照と位置。
 * 正解は Windows の出力 (guest/gdipms.golden)。 */
#include "gdiplus.h"
#include "wicfiles.h"
typedef struct { const struct vt *lpVtbl; } STREAM;
struct vt {
    long(WINAPI *qi)(STREAM *, const void *, void **);
    DWORD(WINAPI *addref)(STREAM *);
    DWORD(WINAPI *release)(STREAM *);
    long(WINAPI *read)(STREAM *, void *, DWORD, DWORD *);
    void *write;
    long(WINAPI *seek)(STREAM *, long long, DWORD, unsigned long long *);
};
IMPORT STREAM *WINAPI SHCreateMemStream(const void *data, DWORD size);
IMPORT DWORD WINAPI GdipLoadImageFromStream(void *stream, GPOBJ *image);
IMPORT DWORD WINAPI GdipCreateBitmapFromStream(void *stream, GPOBJ *image);
IMPORT DWORD WINAPI GdipGetImagePixelFormat(GPOBJ image, DWORD *format);
IMPORT DWORD WINAPI GdipBitmapGetPixel(GPOBJ image, int x, int y, DWORD *color);
IMPORT DWORD WINAPI GdipDisposeImage(GPOBJ image);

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
/* mode 0: 読み込み。1: ビットマップ。2: 位置をずらしてから。3: 呼び元が先に流れを返す */
static void tried(const char *name, const unsigned char *data, DWORD size, int mode) {
    STREAM *stream = SHCreateMemStream(data, size);
    GPOBJ image = NULL;
    DWORD v = 0, status;
    if (mode == 2) {
        stream->lpVtbl->seek(stream, 5, 0, NULL);
    }
    say(name);
    say(mode == 1 ? " bitmap" : mode == 2 ? " moved" : mode == 3 ? " left" : " image");
    status = mode == 1 ? GdipCreateBitmapFromStream(stream, &image) : GdipLoadImageFromStream(stream, &image);
    say(" load=");
    say_dec(status);
    say(" refs=");
    say_dec(refs(stream));
    at(stream);
    if (mode == 3) {
        say(" released=");
        say_dec(stream->lpVtbl->release(stream));
    }
    if (status == 0) {
        GdipGetImagePixelFormat(image, &v);
        say(" fmt=");
        say_hex(v);
        v = 0;
        GdipBitmapGetPixel(image, 1, 1, &v);
        say(" px=");
        say_hex(v);
        say(" dispose=");
        say_dec(GdipDisposeImage(image));
        if (mode != 3) {
            say(" refs=");
            say_dec(refs(stream));
        }
    }
    if (mode != 3) {
        say(" last=");
        say_dec(stream->lpVtbl->release(stream));
    }
    end_line();
    gp_flush();
}
void entry(void) {
    static unsigned char junk[64];
    DWORD k, token, at_ = 0;
    int mode;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    for (k = 0; k < sizeof files / sizeof files[0]; k++) {
        for (mode = 0; mode < 4; mode++) {
            tried(files[k].name, small + at_, files[k].size, mode);
        }
        at_ += files[k].size;
    }
    for (mode = 0; mode < 3; mode++) {
        tried("junk", junk, 64, mode);
        tried("empty", junk, 0, mode);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
