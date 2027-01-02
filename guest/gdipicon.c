/* GDI+ で読み込んだ ICO の選ぶ絵と形式と画素と、流れの参照の数と位置を書く。 */
#include "gdiplus.h"
IMPORT long WINAPI CreateStreamOnHGlobal(void *memory, DWORD delete_on_release, void **stream);
IMPORT void *WINAPI GlobalAlloc(unsigned flags, DWORD size);
IMPORT void *WINAPI GlobalLock(void *memory);
IMPORT BOOL WINAPI GlobalUnlock(void *memory);
IMPORT DWORD WINAPI GdipCreateBitmapFromStream(void *stream, GPOBJ *image);
IMPORT DWORD WINAPI GdipDisposeImage(GPOBJ image);
IMPORT DWORD WINAPI GdipGetImagePixelFormat(GPOBJ image, DWORD *format);
IMPORT DWORD WINAPI GdipGetImageWidth(GPOBJ image, DWORD *v);
IMPORT DWORD WINAPI GdipGetImageHeight(GPOBJ image, DWORD *v);
IMPORT DWORD WINAPI GdipGetImageFlags(GPOBJ image, DWORD *v);
IMPORT DWORD WINAPI GdipGetImageRawFormat(GPOBJ image, DWORD *guid);
IMPORT DWORD WINAPI GdipBitmapGetPixel(GPOBJ image, int x, int y, DWORD *color);
IMPORT DWORD WINAPI GdipGetImageHorizontalResolution(GPOBJ image, DWORD *value);
typedef long (__stdcall *SEEKTO)(void *, DWORD, long, DWORD, DWORD *);
typedef DWORD (__stdcall *REF)(void *);
typedef struct { int w, h, bpp, seed, alpha; } SPEC;
static DWORD refs(void *stream) { void ***v = (void ***)stream; ((REF)(*v)[1])(stream); return ((REF)(*v)[2])(stream); }
static unsigned char file[8192];
static int put16(int at, int v) { file[at] = v; file[at + 1] = v >> 8; return at + 2; }
static int put32(int at, DWORD v) { put16(at, v & 0xffff); put16(at + 2, v >> 16); return at + 4; }
static int dib(int at, const SPEC *s) {
    int start = at, x, y, i, colors = s->bpp <= 8 ? 1 << s->bpp : 0, stride, mask;
    at = put32(at, 40); at = put32(at, (DWORD)s->w); at = put32(at, (DWORD)(s->h * 2)); at = put16(at, 1); at = put16(at, s->bpp);
    for (i = 0; i < 6; i++) at = put32(at, 0);
    for (i = 0; i < colors; i++) at = put32(at, (DWORD)((i * 71 + s->seed) & 255) | (DWORD)(((i * 29 + 40) & 255) << 8) | (DWORD)(((i * 101 + 7) & 255) << 16));
    stride = (s->w * s->bpp + 31) / 32 * 4;
    for (y = 0; y < s->h; y++) {
        for (x = 0; x < stride; x++) file[at + x] = 0;
        for (x = 0; x < s->w; x++) {
            int v = x * 3 + y * 5 + s->seed;
            if (s->bpp == 32) { file[at + x * 4] = v * 7; file[at + x * 4 + 1] = v * 11; file[at + x * 4 + 2] = v * 13; file[at + x * 4 + 3] = s->alpha ? (x + y) * 60 : 0; }
            else if (s->bpp == 24) { file[at + x * 3] = v * 7; file[at + x * 3 + 1] = v * 11; file[at + x * 3 + 2] = v * 13; }
            else if (s->bpp == 8) file[at + x] = v;
            else if (s->bpp == 4) file[at + x / 2] |= (v & 15) << (x % 2 ? 0 : 4);
            else file[at + x / 8] |= (v & 1) << (7 - x % 8);
        }
        at += stride;
    }
    mask = (s->w + 31) / 32 * 4;
    for (y = 0; y < s->h; y++) { for (x = 0; x < mask; x++) file[at + x] = 0; for (x = 0; x < s->w; x++) if ((x + y + s->seed) % 3 == 0) file[at + x / 8] |= 0x80 >> (x % 8); at += mask; }
    return at - start;
}
static void run(const char *name, const SPEC *specs, int n) {
    int i, at, x, y; void *memory, *stream = 0; unsigned char *to; GPOBJ image = 0; DWORD s, v = 0, w = 0, h = 0, guid[4] = {0, 0, 0, 0}, flags = 0, format = 0;
    put16(0, 0); put16(2, 1); put16(4, n); at = 6 + 16 * n;
    for (i = 0; i < n; i++) {
        int e = 6 + 16 * i, size = dib(at, &specs[i]);
        file[e] = specs[i].w; file[e + 1] = specs[i].h; file[e + 2] = specs[i].bpp < 8 ? 1 << specs[i].bpp : 0; file[e + 3] = 0;
        put16(e + 4, 1); put16(e + 6, specs[i].bpp); put32(e + 8, (DWORD)size); put32(e + 12, (DWORD)at); at += size;
    }
    memory = GlobalAlloc(2, (DWORD)at); to = GlobalLock(memory); for (i = 0; i < at; i++) to[i] = file[i]; GlobalUnlock(memory);
    CreateStreamOnHGlobal(memory, 1, &stream);
    s = GdipCreateBitmapFromStream(stream, &image);
    say(name); say(" load "); say_dec(s); end_line();
    {
        DWORD pos[2] = {0, 0}, res = 0;
        ((SEEKTO)(*(void ***)stream)[5])(stream, 0, 0, 1, pos);
        say(name); say(" refs "); say_dec(refs(stream)); say(" pos "); say_dec(pos[0]); say(" len "); say_dec((DWORD)at);
        if (s == 0) { GdipGetImageHorizontalResolution(image, &res); say(" dpi "); say_hex(res); }
        end_line();
    }
    if (s != 0) return;
    GdipGetImageWidth(image, &w); GdipGetImageHeight(image, &h); GdipGetImagePixelFormat(image, &format); GdipGetImageFlags(image, &flags); GdipGetImageRawFormat(image, guid);
    say(name); say(" "); say_dec(w); say("x"); say_dec(h); say(" "); say_hex(format); say(" "); say_hex(flags); say(" "); say_hex(guid[0]); end_line();
    for (y = 0; y < (int)h; y++) { for (x = 0; x < (int)w; x++) { v = 0; GdipBitmapGetPixel(image, x, y, &v); say_hex(v); say(" "); } end_line(); }
    GdipDisposeImage(image);
    say(name); say(" after "); say_dec(refs(stream)); end_line();
}
void entry(void) {
    __UINTPTR_TYPE__ token = gp_start();
    static const SPEC a[] = {{4, 4, 32, 1, 1}}, b[] = {{4, 4, 32, 2, 0}}, c[] = {{4, 4, 24, 3, 0}}, d[] = {{4, 4, 8, 4, 0}}, e[] = {{4, 4, 4, 5, 0}}, f[] = {{4, 4, 1, 6, 0}};
    static const SPEC g[] = {{3, 3, 32, 1, 1}, {5, 5, 32, 2, 1}, {4, 4, 32, 3, 1}}, i[] = {{4, 4, 8, 1, 0}, {4, 4, 32, 2, 1}}, j[] = {{4, 4, 32, 1, 1}, {4, 4, 8, 2, 0}}, k[] = {{6, 6, 4, 1, 0}, {4, 4, 32, 2, 1}}, l[] = {{3, 5, 32, 1, 1}, {4, 4, 32, 2, 1}};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    run("a32", a, 1); run("b32z", b, 1); run("c24", c, 1); run("d8", d, 1); run("e4", e, 1); run("f1", f, 1);
    run("g3", g, 3); run("i", i, 2); run("j", j, 2); run("k", k, 2); run("l", l, 2);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
