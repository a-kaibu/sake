/*
 * アルファの無い色 (RGB・Luminance) のテクスチャで置き換えながら、混ぜるかアルファを検査する形 (opengl32 の「GDI Generic」)。
 *
 * 四つの角のアルファの違う四角形を描き、面の 6 画素のバイトと、GL_RGBA で読んだ 6 画素を読む。一行は、テクスチャの形式・拾い方・状態・ディザの番号の順。
 * 状態は、何も無し・(SRC_ALPHA, ONE_MINUS_SRC_ALPHA)・(ONE, ZERO)・(ZERO, SRC_ALPHA)・アルファの検査の GREATER 0.5・LEQUAL 0.5・EQUAL 0・混ぜながら EQUAL 0。
 * triangle・point・line は同じ組を他の形で描いたもの。初めはアルファの無い面、次はアルファのある面 (アルファを 0.25 で消してから描く)。
 */
#include "glbits.h"
#include "wgl.h"

#define WIDE 6

static BYTE *pixels;
static BOOL planes;

static void state(DWORD kind) {
    static const DWORD factors[][2] = {{0x302, 0x303}, {1, 0}, {0, 0x302}};
    static const DWORD compares[] = {0x204, 0x203, 0x202};
    static const float references[] = {0.5f, 0.5f, 0.0f};
    glDisable(0xBE2);
    glDisable(0xBC0);
    if (kind >= 1 && kind <= 3) {
        glEnable(0xBE2);
        glBlendFunc(factors[kind - 1][0], factors[kind - 1][1]);
    } else if (kind >= 4 && kind <= 6) {
        glEnable(0xBC0);
        glAlphaFunc(compares[kind - 4], references[kind - 4]);
    } else if (kind == 7) {
        glEnable(0xBE2);
        glBlendFunc(0x302, 0x303);
        glEnable(0xBC0);
        glAlphaFunc(0x202, 0.0f);
    }
}

static void vertex(float x, float y, float alpha) {
    glColor4f(0.8f, 0.4f, 0.2f, alpha);
    glTexCoord2f(x / (float)WIDE, 0.5f);
    glVertex2f(x, y);
}

static void draw(DWORD shape) {
    if (shape == 0) {
        glBegin(7);
        vertex(0.0f, 0.0f, 0.0f);
        vertex((float)WIDE, 0.0f, 1.0f);
        vertex((float)WIDE, 1.0f, 1.0f);
        vertex(0.0f, 1.0f, 0.0f);
    } else if (shape == 1) {
        glEnable(0xB41);
        glBegin(4);
        vertex(0.0f, 0.0f, 0.0f);
        vertex((float)WIDE * 2.0f, 0.0f, 1.0f);
        vertex(0.0f, 2.0f, 0.75f);
    } else if (shape == 2) {
        glBegin(0);
        vertex(0.5f, 0.5f, 0.0f);
        vertex(2.5f, 0.5f, 0.4f);
        vertex(4.5f, 0.5f, 1.0f);
    } else {
        glBegin(1);
        vertex(0.0f, 0.5f, 0.0f);
        vertex((float)WIDE, 0.5f, 1.0f);
    }
    glEnd();
    glDisable(0xB41);
}

static void one(const char *name, DWORD format, DWORD filter, DWORD kind, DWORD dither, DWORD shape) {
    int i;
    for (i = 0; i < WIDE * 4; i++) {
        ((volatile BYTE *)pixels)[i] = (BYTE)(i * 0x1D + 0x35);
    }
    if (planes) {
        glDisable(0xBE2);
        glDisable(0xBC0);
        glColorMask(0, 0, 0, 1);
        glClearColor(0.0f, 0.0f, 0.0f, 0.25f);
        glClear(GL_COLOR_BUFFER_BIT);
        glColorMask(1, 1, 1, 1);
    }
    state(kind);
    if (dither) {
        glEnable(GL_DITHER);
    } else {
        glDisable(GL_DITHER);
    }
    draw(shape);
    glFinish();
    put(name);
    put(" ");
    put_hex(format);
    put(" ");
    put_hex(filter);
    put(" ");
    put_hex(kind);
    put(" ");
    put_hex(dither);
    dump("", pixels, WIDE * 4, 1);
    {
        static BYTE read[WIDE * 4];
        glReadPixels(0, 0, WIDE, 1, 0x1908, 0x1401, read);
        put("read");
        dump("", read, WIDE * 4, 1);
    }
}

static void table(DWORD formats, DWORD filters) {
    static const BYTE texels[8] = {200, 100, 50, 150, 30, 180, 220, 90};
    static const DWORD inner[] = {3, 1, 0x8053};
    DWORD format;
    DWORD filter;
    DWORD kind;
    DWORD dither;
    DWORD shape;
    glMatrixMode(0x1701);
    glLoadIdentity();
    glOrtho(0.0, WIDE, 0.0, 1.0, -1.0, 1.0);
    glMatrixMode(0x1700);
    glEnable(0xDE1);
    glTexEnvi(0x2300, 0x2200, 0x1E01);
    for (format = 0; format < formats; format++) {
        glTexImage2D(0xDE1, 0, (int)inner[format], 2, 1, 0, 0x1908, 0x1401, texels);
        for (filter = 0; filter < filters; filter++) {
            glTexParameteri(0xDE1, 0x2801, filter ? 0x2601 : 0x2600);
            glTexParameteri(0xDE1, 0x2800, filter ? 0x2601 : 0x2600);
            for (kind = 0; kind < 8; kind++) {
                for (dither = 0; dither < 2; dither++) {
                    one("quad", format, filter, kind, dither, 0);
                }
                for (shape = 1; shape < 4; shape++) {
                    static const char *const names[] = {"quad", "triangle", "point", "line"};
                    one(names[shape], format, filter, kind, 0, shape);
                }
            }
        }
    }
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HBITMAP bitmap;
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = gl_surface(32, FALSE, WIDE, 1, &bitmap, &pixels);
    DescribePixelFormat(dc, 1, sizeof want, &want);
    SetPixelFormat(dc, 1, &want);
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    table(3, 2);
    wglMakeCurrent(NULL, NULL);
    dc = gl_surface(32, FALSE, WIDE, 1, &bitmap, &pixels);
    pick(dc, PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, 8);
    line("planes", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    planes = TRUE;
    table(2, 1);
    wglMakeCurrent(NULL, NULL);
    put("gltexdrop: exit\r\n");
    ExitProcess(42);
}
