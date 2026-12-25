/*
 * 4 ビットの番号の形式の面 (opengl32 の「GDI Generic」) の、範囲の外の番号。光の無いときと、材質の番号のとき。
 * 8 ビットの面は guest/gldraw.c。
 */
#include "glbits.h"

static void words(const void *values, DWORD n) {
    DWORD i;
    for (i = 0; i < n; i++) {
        put(" ");
        put_hex(((const volatile DWORD *)values)[i]);
    }
}

static void numbers(void) {
    static const float values[] = {0.0f, 7.25f, 254.75f, 255.0f, 255.5f, 256.0f, 300.7f, 1000.25f, 1e10f, -0.25f, -1.0f, -9.43f, -256.0f, -300.25f, -1e10f};
    DWORD i;
    for (i = 0; i < sizeof values / sizeof values[0]; i++) {
        float index;
        float indexes[4] = {values[i], 0.0f, 2e10f, 0.0f};
        glIndexf(values[i]);
        glDisable(0xB50);
        glRasterPos2i(1, 1);
        glGetFloatv(0xB05, &index);
        put("number.current");
        words(&index, 1);
        glMaterialfv(0x408, 0x1603, indexes);
        glEnable(0xB50);
        glDisable(0x4000);
        glRasterPos2i(1, 1);
        glGetFloatv(0xB05, &index);
        words(&index, 1);
        indexes[2] = 100.0f;
        glMaterialfv(0x408, 0x1603, indexes);
        glRasterPos2i(1, 1);
        glGetFloatv(0xB05, &index);
        words(&index, 1);
        put("\r\n");
    }
    line("number.error", glGetError());
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HBITMAP bitmap;
    BYTE *pixels;
    HDC dc;
    int format = 1;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = gl_surface(4, FALSE, 8, 4, &bitmap, &pixels);
    while (DescribePixelFormat(dc, format, sizeof want, &want) != 0 && !(want.pixel_type == PFD_TYPE_COLORINDEX && want.color_bits == 4 && (want.flags & PFD_DRAW_TO_BITMAP) != 0)) {
        format++;
    }
    line("format", (DWORD)format);
    line("chosen", (DWORD)SetPixelFormat(dc, format, &want));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    glMatrixMode(0x1701);
    glOrtho(0.0, 8.0, 0.0, 4.0, -8.0, 8.0);
    glMatrixMode(0x1700);
    numbers();
    wglMakeCurrent(NULL, NULL);
    put("glindex: exit\r\n");
    ExitProcess(42);
}
