/* GdipSaveImageToStream の BMP の書き先と位置と参照の数。 */
#include "gdiplus.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipSaveImageToStream(GPOBJ image, void *stream, const void *encoder, const void *params);
IMPORT void *WINAPI SHCreateMemStream(const void *data, DWORD size);
IMPORT long WINAPI CreateStreamOnHGlobal(void *block, int release, void **stream);
IMPORT DWORD WINAPI GdipGetImageRawFormat(GPOBJ image, DWORD *format);

typedef struct { const struct vt *lpVtbl; } STREAM;
struct vt {
    long(WINAPI *qi)(STREAM *, const void *, void **);
    DWORD(WINAPI *addref)(STREAM *);
    DWORD(WINAPI *release)(STREAM *);
    long(WINAPI *read)(STREAM *, void *, DWORD, DWORD *);
    long(WINAPI *write)(STREAM *, const void *, DWORD, DWORD *);
    long(WINAPI *seek)(STREAM *, long long, DWORD, unsigned long long *);
    long(WINAPI *setsize)(STREAM *, unsigned long long);
};

static const DWORD BMP_ENCODER[4] = {0x557cf400, 0x11d31a04, 0x0000739a, 0x2ef31ef8};
static const DWORD OTHER[4] = {0x12345678, 0x11d31a04, 0x0000739a, 0x2ef31ef8};

static DWORD refs(STREAM *s) { s->lpVtbl->addref(s); return s->lpVtbl->release(s); }

static void show(const char *name, STREAM *s, DWORD status) {
    unsigned long long pos = 0, end = 0;
    static unsigned char bytes[1200];
    DWORD got = 0, i;
    say(name); say(" "); say_status(status);
    s->lpVtbl->seek(s, 0, 1, &pos);
    say(" refs="); say_dec(refs(s));
    say(" pos="); say_dec((DWORD)pos);
    s->lpVtbl->seek(s, 0, 2, &end);
    say(" size="); say_dec((DWORD)end);
    s->lpVtbl->seek(s, 0, 0, 0);
    s->lpVtbl->read(s, bytes, sizeof bytes, &got);
    say(" bytes");
    for (i = 0; i < got; i += 4) { say(" "); say_hex(*(DWORD *)(bytes + i)); }
    end_line();
    gp_flush();
}

int _fltused;
static unsigned char junk[200];
static DWORD src[16];

static void run(const char *name, STREAM *s, GPOBJ image, const DWORD *clsid, DWORD at) {
    DWORD status;
    if (at != (DWORD)-1) s->lpVtbl->seek(s, at, 0, 0);
    SetLastError(MARK);
    status = GdipSaveImageToStream(image, s, clsid, 0);
    show(name, s, status);
}

static STREAM *mem(DWORD kind, DWORD size) {
    STREAM *s = 0;
    if (kind == 0) return SHCreateMemStream(junk, size);
    CreateStreamOnHGlobal(0, 1, (void **)&s);
    s->lpVtbl->write(s, junk, size, 0);
    s->lpVtbl->seek(s, 0, 0, 0);
    return s;
}

void entry(void) {
    DWORD token = gp_start(), i, kind;
    GPOBJ image = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < 200; i++) junk[i] = (unsigned char)(0x40 + i % 32);
    for (i = 0; i < 16; i++) src[i] = 0xff000000u + 0x010203u * i;
    GdipCreateBitmapFromScan0(3, 2, 16, 0x26200a, (unsigned char *)src, &image);
    for (kind = 0; kind < 2; kind++) {
        say(kind ? "hglobal" : "shmem"); end_line();
        run("empty", mem(kind, 0), image, BMP_ENCODER, (DWORD)-1);
        run("shorter", mem(kind, 10), image, BMP_ENCODER, (DWORD)-1);
        run("longer", mem(kind, 160), image, BMP_ENCODER, (DWORD)-1);
        run("middle", mem(kind, 40), image, BMP_ENCODER, 20);
        run("past", mem(kind, 4), image, BMP_ENCODER, 12);
        {
            STREAM *s = mem(kind, 0);
            run("twice1", s, image, BMP_ENCODER, (DWORD)-1);
            run("twice2", s, image, BMP_ENCODER, (DWORD)-1);
        }
        run("other", mem(kind, 8), image, OTHER, (DWORD)-1);
    }
    { GPOBJ indexed = 0; GdipCreateBitmapFromScan0(8, 2, 0, 0x30803, 0, &indexed); run("indexed", mem(1, 20), indexed, BMP_ENCODER, 10); GdipDisposeImage(indexed); }
    SetLastError(MARK); say_status(GdipSaveImageToStream(0, mem(0, 0), BMP_ENCODER, 0)); end_line();
    SetLastError(MARK); say_status(GdipSaveImageToStream(image, 0, BMP_ENCODER, 0)); end_line();
    SetLastError(MARK); say_status(GdipSaveImageToStream(image, mem(0, 0), 0, 0)); end_line();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
