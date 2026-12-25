/*
 * 一度も今のものにしていない文脈へ wglCopyContext で写した後の、初めて今のものにしたとき (opengl32 の「GDI Generic」)。
 *
 * - 組の番号ごとに、見える範囲・切り取る範囲・線の太さ・ラスタの位置と、描いた四角の画素。
 */
#include "glbits.h"
#include "wgl.h"

static const DWORD MASKS[] = {0u, 1u, 4u, 0x800u, 0x80000u, 0x2000u, 0x40000u, 0x80800u, 0xFFFFFu, 0xFFFFFFFFu};

static HDC dc;

static void numbers(const char *name, DWORD what) {
    int values[4] = {-1, -1, -1, -1};
    int i;
    glGetIntegerv(what, values);
    put(" ");
    put(name);
    for (i = 0; i < 4; i++) {
        put(" ");
        put_hex((DWORD)((volatile int *)values)[i]);
    }
}

/* 今の文脈の値と、画面いっぱいの四角を描いた後の画素。 */
static void see(DWORD mask) {
    DWORD pixels[32];
    DWORD bits = 0;
    int i;
    put("copied ");
    put_hex(mask);
    numbers("viewport", 0xBA2);
    numbers("scissor", 0xC10);
    numbers("width", 0xB21);
    numbers("raster", 0xB07);
    glClearColor(0.0f, 0.0f, 0.0f, 0.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    glColor4f(1.0f, 1.0f, 1.0f, 1.0f);
    glRectf(-1.0f, -1.0f, 1.0f, 1.0f);
    glReadPixels(0, 0, 8, 4, GL_RGBA, GL_UNSIGNED_BYTE, pixels);
    for (i = 0; i < 32; i++) {
        bits |= (((volatile DWORD *)pixels)[i] & 0xFF) != 0 ? 1u << i : 0;
    }
    put(" drawn ");
    put_hex(bits);
    put(" ");
    put_hex(glGetError());
    put("\r\n");
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HBITMAP bitmap;
    BYTE *pixels;
    HGLRC source;
    DWORD i;
    int format = 1;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = gl_surface(32, FALSE, 8, 4, &bitmap, &pixels);
    while (DescribePixelFormat(dc, format, sizeof want, &want) != 0 && !(want.pixel_type == PFD_TYPE_RGBA && want.color_bits == 32 && (want.flags & PFD_DRAW_TO_BITMAP) != 0)) {
        format++;
    }
    line("chosen", (DWORD)SetPixelFormat(dc, format, &want));
    source = wglCreateContext(dc);
    line("current", (DWORD)wglMakeCurrent(dc, source));
    glViewport(2, 1, 5, 2);
    glScissor(1, 1, 4, 2);
    glEnable(0xC11);
    glLineWidth(3.0f);
    glRasterPos2i(0, 0);
    see(0xFFFF0000u);
    for (i = 0; i < sizeof MASKS / sizeof MASKS[0]; i++) {
        HGLRC fresh;
        wglMakeCurrent(NULL, NULL);
        fresh = wglCreateContext(dc);
        line("copy", (DWORD)wglCopyContext(source, fresh, MASKS[i]));
        line("current", (DWORD)wglMakeCurrent(dc, fresh));
        see(MASKS[i]);
        wglMakeCurrent(NULL, NULL);
        wglDeleteContext(fresh);
        wglMakeCurrent(dc, source);
    }
    wglMakeCurrent(NULL, NULL);
    put("glcopied: exit\r\n");
    ExitProcess(42);
}
