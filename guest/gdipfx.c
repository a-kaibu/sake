/* GdipCreateEffect と引数の答え、ぼかしの画素。 */
#include "gdiplus.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipDisposeImage(GPOBJ image);
typedef struct { DWORD a; unsigned short b, c; unsigned char d[8]; } GUIDX;
typedef struct { float radius; int expand; } BLUR;
IMPORT DWORD WINAPI GdipCreateEffect(GUIDX guid, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteEffect(GPOBJ effect);
IMPORT DWORD WINAPI GdipGetEffectParameterSize(GPOBJ effect, DWORD *size);
IMPORT DWORD WINAPI GdipGetEffectParameters(GPOBJ effect, DWORD *size, void *params);
IMPORT DWORD WINAPI GdipSetEffectParameters(GPOBJ effect, const void *params, DWORD size);
IMPORT DWORD WINAPI GdipBitmapApplyEffect(GPOBJ bitmap, GPOBJ effect, const void *roi, BOOL aux, void **data, int *size);
int _fltused = 1;
static const GUIDX BlurId = {0x633c80a4, 0x1843, 0x482b, {0x9e, 0xf2, 0xbe, 0x28, 0x34, 0xc5, 0xfd, 0xd4}};
typedef struct { LONG left, top, right, bottom; } BOX;
static void status(const char *name, DWORD s) { say(name); say(" "); say_status(s); end_line(); gp_flush(); }
static void get(GPOBJ effect, const char *name, DWORD size) {
    BLUR got = {9, 9}; DWORD s = size, st;
    st = GdipGetEffectParameters(effect, &s, &got);
    say(name); say(" "); say_status(st); say(" "); say_dec(s); say(" "); say_hex(*(DWORD *)&got.radius); say(" "); say_dec((DWORD)got.expand); end_line(); gp_flush();
}
static void set(GPOBJ effect, const char *name, float radius, int expand, DWORD size) {
    BLUR p = {radius, expand};
    status(name, GdipSetEffectParameters(effect, &p, size));
}
#ifndef _WIN64
static DWORD seed;
static DWORD next(void) { seed = seed * 1103515245u + 12345u; return (seed >> 8) ^ (seed << 13); }
static DWORD memory[40 * 12];
static void dump(GPOBJ image, int w, int h) {
    int x, y; DWORD c = 0;
    for (y = 0; y < h; y++) {
        for (x = 0; x < w; x++) { GdipBitmapGetPixel(image, x, y, &c); say_hex(c); say(" "); }
        end_line(); gp_flush();
    }
}
static void blurred(GPOBJ effect, int k, int w, int h, int format, int stride, const BOX *box, int opaque) {
    GPOBJ image = 0; int x, y; DWORD done; void *bits = stride ? (void *)(stride < 0 ? memory + 20 * 8 : memory) : 0;
    seed = 1000 + k;
    GdipCreateBitmapFromScan0(w, h, stride, format, bits, &image);
    for (y = 0; y < h; y++) for (x = 0; x < w; x++) { DWORD v = next(); GdipBitmapSetPixel(image, x, y, opaque ? v | 0xff000000u : v); }
    done = GdipBitmapApplyEffect(image, effect, box, 0, 0, 0);
    say("case "); say_dec(k); say(" "); say_status(done); end_line();
    dump(image, w, h);
    GdipDisposeImage(image);
}
static void pictures(GPOBJ effect) {
    static const float radii[] = {1.0f, 2.7f, 9.0f, 19.5f, 20.0f, 64.0f};
    static const BOX inner = {2, 2, 11, 7}, narrow = {5, 1, 9, 9}, corner = {-3, -3, 6, 5}, empty = {2, 2, 2, 2}, outside = {20, 20, 30, 30}, inverted = {9, 7, 3, 1};
    static const int formats[] = {0x22009, 0xe200b, 0x21808};
    int k = 0, e, i; void *data = 0; int len = 0; GPOBJ image = 0;
    for (e = 0; e < 2; e++)
        for (i = 0; i < 6; i++) { set(effect, "set", radii[i], e, 8); blurred(effect, k++, 13, 9, ARGB, 0, 0, 1); }
    set(effect, "set", 5.0f, 0, 8);
    blurred(effect, k++, 40, 3, ARGB, 0, 0, 1);
    blurred(effect, k++, 3, 40, ARGB, 0, 0, 1);
    set(effect, "set", 30.0f, 0, 8);
    blurred(effect, k++, 2, 5, ARGB, 0, 0, 1);
    set(effect, "set", 45.0f, 0, 8);
    blurred(effect, k++, 100, 2, ARGB, 0, 0, 1);
    set(effect, "set", 3.0f, 0, 8);
    blurred(effect, k++, 1, 1, ARGB, 0, 0, 1);
    blurred(effect, k++, 13, 9, ARGB, 0, 0, 0);
    for (i = 0; i < 3; i++) blurred(effect, k++, 13, 9, formats[i], 0, 0, i != 1);
    blurred(effect, k++, 13, 9, ARGB, 0, &inner, 1);
    blurred(effect, k++, 13, 9, ARGB, 0, &narrow, 1);
    blurred(effect, k++, 13, 9, ARGB, 0, &corner, 1);
    blurred(effect, k++, 13, 9, ARGB, 0, &empty, 1);
    blurred(effect, k++, 13, 9, ARGB, 0, &outside, 1);
    blurred(effect, k++, 13, 9, ARGB, 0, &inverted, 1);
    blurred(effect, k++, 13, 9, 0x21808, 0, &narrow, 1);
    blurred(effect, k++, 13, 9, 0xe200b, 0, &narrow, 1);
    blurred(effect, k++, 13, 9, ARGB, 80, 0, 1);
    blurred(effect, k++, 13, 9, ARGB, -80, 0, 1);
    blurred(effect, k++, 13, 9, 0x21808, 80, 0, 1);
    blurred(effect, k++, 3, 30, ARGB, 20, 0, 1);
    set(effect, "set", 3.0f, 1, 8);
    for (i = 0; i < 3; i++) blurred(effect, k++, 13, 9, formats[i], 0, 0, i != 1);
    set(effect, "set", 25.0f, 0, 8);
    blurred(effect, k++, 13, 9, ARGB, 0, &inner, 1);
    blurred(effect, k++, 13, 9, 0x21808, 0, 0, 1);
    GdipCreateBitmapFromScan0(4, 4, 0, ARGB, 0, &image);
    status("apply-aux", GdipBitmapApplyEffect(image, effect, 0, 1, &data, &len));
    say("aux "); say_dec(data != 0); say(" "); say_dec((DWORD)len); end_line();
}
#endif
static void parameters(GPOBJ effect) {
    BLUR p = {0, 0}; DWORD nan = 0x7fc00000;
    get(effect, "fresh", 8);
    get(effect, "get-short", 4);
    get(effect, "get-long", 12);
    set(effect, "set-short", 3.0f, 0, 4);
    set(effect, "set-long", 3.0f, 0, 12);
    set(effect, "set-neg", -1.0f, 0, 8);
    set(effect, "set-255", 255.0f, 0, 8); get(effect, "after", 8);
    set(effect, "set-256", 256.0f, 0, 8); get(effect, "after", 8);
    set(effect, "set-over", 256.5f, 0, 8); get(effect, "after", 8);
    *(DWORD *)&p.radius = nan;
    status("set-nan", GdipSetEffectParameters(effect, &p, 8)); get(effect, "after", 8);
    set(effect, "set-expand7", 2.0f, 7, 8); get(effect, "after", 8);
}
void entry(void) {
    DWORD token = gp_start(); GPOBJ effect = 0, bad = 0; DWORD size = 99;
    static const GUIDX NoId = {0x12345678, 0, 0, {0}};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    status("create-null", GdipCreateEffect(BlurId, 0));
    status("create-unknown", GdipCreateEffect(NoId, &bad));
    status("create", GdipCreateEffect(BlurId, &effect));
    status("size-null-effect", GdipGetEffectParameterSize(0, &size));
    status("size-null-out", GdipGetEffectParameterSize(effect, 0));
    status("size", GdipGetEffectParameterSize(effect, &size)); say_dec(size); end_line();
    status("get-null-effect", GdipGetEffectParameters(0, &size, &size));
    status("get-null-size", GdipGetEffectParameters(effect, 0, &size));
    status("get-null-out", GdipGetEffectParameters(effect, &size, 0));
    status("set-null-effect", GdipSetEffectParameters(0, &size, 8));
    status("set-null", GdipSetEffectParameters(effect, 0, 8));
    parameters(effect);
    status("apply-null-image", GdipBitmapApplyEffect(0, effect, 0, 0, 0, 0));
#ifndef _WIN64
    pictures(effect);
#endif
    status("del", GdipDeleteEffect(effect));
    status("del-null", GdipDeleteEffect(0));
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
