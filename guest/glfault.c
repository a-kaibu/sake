/*
 * 画像と画素の表の番地に触れられないとき。例外の種類と、落ちる前に書いた所・描いた所。
 *
 * 触れられる 1 ページと触れられないページの境をまたぐ画像と、NULL の画像を渡す。どの行も、例外の後の glGetError と、面と
 * ページの終わりのバイトを書き出す。
 */
#include "glbits.h"
#include "sehseen.h"

#define PAGE 0x1000
#define MEM_COMMIT 0x1000u
#define MEM_RESERVE 0x2000u
#define PAGE_NOACCESS 0x01u
#define PAGE_READWRITE 0x04u
#define GL_BITMAP 0x1A00u

IMPORT LPVOID WINAPI VirtualAlloc(LPVOID address, SIZE_T size, DWORD type, DWORD protect);

static BYTE *base;
static BYTE *at;
static BYTE *pixels;

static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    seen.code = record->code;
    seen.info[0] = record->info[0];
    seen.info[1] = record->info[1];
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void read_color(void) {
    glReadPixels(0, 0, 4, 3, GL_RGBA, GL_UNSIGNED_BYTE, at);
}

static void read_bits(void) {
    glReadPixels(0, 0, 4, 3, GL_STENCIL_INDEX, GL_BITMAP, at);
}

static void read_nothing(void) {
    glReadPixels(100, 100, 4, 3, GL_RGBA, GL_UNSIGNED_BYTE, at);
}

static void draw_color(void) {
    glDrawPixels(4, 3, GL_RGBA, GL_UNSIGNED_BYTE, at);
}

static void draw_bits(void) {
    glBitmap(4, 3, 0.0f, 0.0f, 1.0f, 0.0f, at);
}

static void set_map(void) {
    glPixelMapfv(0xC76, 4, (const float *)at);
}

static void set_empty_map(void) {
    glPixelMapfv(0xC76, 0, (const float *)at);
}

static void get_map(void) {
    glGetPixelMapfv(0xC76, (float *)at);
}

static void run(const char *name, void (*body)(void), BYTE *where) {
    Registration frame;
    DWORD escaped;
    float values[4] = {-1.0f, -1.0f, -1.0f, -1.0f};
    float moved[4];
    int size;
    at = where;
    seen.code = 0;
    seen.info[0] = 0;
    seen.info[1] = 0;
    wash(base + PAGE - 48, 48);
    glClearColor(0.25f, 0.5f, 0.75f, 1.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    escaped = attempt(&frame, on_fault, body);
    put(name);
    line(".escaped", escaped);
    line("  code", seen.code);
    line("  kind", seen.info[0]);
    line("  address", where == NULL ? seen.info[1] : seen.info[1] == 0 ? 0 : seen.info[1] - (DWORD)base);
    line("  error", glGetError());
    dump("  page", base + PAGE - 48, 16, 3);
    glFinish();
    dump("  surface", pixels, 20, 4);
    glGetIntegerv(0xCB6, &size);
    line("  size", (DWORD)size);
    if (size <= 4) {
        glGetPixelMapfv(0xC76, values);
        dump("  map", (const BYTE *)values, 16, 1);
    }
    glGetFloatv(0xB07, moved);
    dump("  raster", (const BYTE *)moved, 16, 1);
}

void entry(void) {
    static const float first[] = {0.125f, 0.25f, 0.5f, 1.0f};
    HBITMAP bitmap;
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    base = VirtualAlloc(NULL, 2 * PAGE, MEM_RESERVE, PAGE_NOACCESS);
    VirtualAlloc(base, PAGE, MEM_COMMIT, PAGE_READWRITE);
    dc = gl_surface(32, FALSE, 5, 4, &bitmap, &pixels);
    line("format", (DWORD)pick(dc, PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, 8));
    line("made", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    glDisable(GL_DITHER);
    glPixelMapfv(0xC76, 4, first);
    run("read.null", read_color, NULL);
    run("read.edge", read_color, base + PAGE - 24);
    run("read.bits", read_bits, base + PAGE - 6);
    run("read.nothing", read_nothing, NULL);
    run("draw.null", draw_color, NULL);
    run("draw.edge", draw_color, base + PAGE - 24);
    run("bitmap.null", draw_bits, NULL);
    run("bitmap.edge", draw_bits, base + PAGE - 6);
    run("bitmap.low", draw_bits, (BYTE *)0x10);
    run("get.null", get_map, NULL);
    run("get.edge", get_map, base + PAGE - 8);
    run("set.null", set_map, NULL);
    run("set.edge", set_map, base + PAGE - 8);
    run("set.empty", set_empty_map, NULL);
    ExitProcess(42);
}
