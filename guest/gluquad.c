/*
 * glu32 の立体 (球・円柱・円盤) を DIB に描いて、画素・今の法線とテクスチャの座標・誤りを書き出す。
 * opengl32 への呼び出しの引数のビットは guest/gluquadric.c が測る。
 */
#include "glbits.h"
#include "glu.h"
#include "wgl.h"

IMPORT void WINAPI glNewList(DWORD list, DWORD mode);
IMPORT void WINAPI glEndList(void);
IMPORT void WINAPI glCallList(DWORD list);
IMPORT void WINAPI glRotatef(float angle, float x, float y, float z);

#define SIDE 24

static BYTE *pixels;

static void word(DWORD value) {
    put(" ");
    put_hex(value);
}

static void WINAPI failed(DWORD error) {
    put("error");
    word(error);
    put("\r\n");
}

/* 描いた画素の要約 (FNV-1a) と、今の法線とテクスチャの座標。 */
static void shown(const char *name) {
    DWORD normal[3];
    DWORD coords[4];
    DWORD hash = 0x811c9dc5u;
    DWORD lit = 0;
    int i;
    glFinish();
    GdiFlush();
    for (i = 0; i < SIDE * SIDE * 4; i++) {
        hash = (hash ^ ((volatile BYTE *)pixels)[i]) * 0x01000193u;
    }
    for (i = 0; i < SIDE * SIDE; i++) {
        lit += ((volatile DWORD *)pixels)[i] != 0;
    }
    glGetFloatv(0x0B02, (float *)normal);
    glGetFloatv(0x0B03, (float *)coords);
    put(name);
    word(hash);
    word(lit);
    word(normal[0]);
    word(normal[1]);
    word(normal[2]);
    word(coords[0]);
    word(coords[1]);
    word(glGetError());
    put("\r\n");
    glClear(GL_COLOR_BUFFER_BIT);
}

static void shapes(void *quad) {
    gluSphere(quad, 2.0, 9, 6);
    shown("sphere");
    gluCylinder(quad, 2.0, 0.7, 1.9, 9, 3);
    shown("cylinder");
    gluDisk(quad, 0.7, 2.3, 9, 2);
    shown("disk");
    gluDisk(quad, 0.0, 2.3, 9, 2);
    shown("full");
    gluPartialDisk(quad, 0.4, 2.1, 7, 2, 33.3, 111.1);
    shown("partial");
}

static void quadrics(void) {
    static const DWORD styles[] = {100012, 100011, 100010, 100013};
    void *quad = gluNewQuadric();
    DWORD i;
    line("new", quad != 0);
    gluQuadricCallback(quad, 100103, failed);
    for (i = 0; i < 4; i++) {
        line("style", styles[i]);
        gluQuadricDrawStyle(quad, styles[i]);
        shapes(quad);
    }
    gluQuadricDrawStyle(quad, 100012);
    gluQuadricOrientation(quad, 100021);
    gluQuadricTexture(quad, 1);
    line("inside", 1);
    shapes(quad);
    gluQuadricNormals(quad, 100001);
    line("flat", 1);
    shapes(quad);
    gluQuadricNormals(quad, 100002);
    gluQuadricTexture(quad, 0x100);
    line("bare", 1);
    shapes(quad);
    gluQuadricDrawStyle(quad, 1);
    gluQuadricNormals(quad, 2);
    gluQuadricOrientation(quad, 3);
    gluQuadricCallback(quad, 100000, failed);
    shown("bad");
    gluSphere(quad, 1.0, 1, 3);
    gluSphere(quad, -1.0, 3, 2);
    gluCylinder(quad, 1.0, 1.0, -1.0, 3, 2);
    gluCylinder(quad, 0.0, 0.0, 0.0, 3, 1);
    gluDisk(quad, 2.0, 1.0, 3, 1);
    gluPartialDisk(quad, 0.0, 1.0, 1, 1, 0.0, 90.0);
    shown("invalid");
    glNewList(1, 0x1300);
    gluQuadricNormals(quad, 100000);
    gluSphere(quad, 2.0, 7, 5);
    gluQuadricDrawStyle(quad, 100011);
    gluDisk(quad, 1.0, 2.5, 6, 1);
    glEndList();
    shown("compiled");
    glCallList(1);
    shown("called");
    glBegin(0x0004);
    gluDisk(quad, 1.0, 2.0, 3, 1);
    glEnd();
    shown("within");
    gluQuadricCallback(quad, 100103, 0);
    gluDisk(quad, 2.0, 1.0, 3, 1);
    shown("silent");
    gluDeleteQuadric(quad);
    gluDeleteQuadric(0);
}

void entry(void) {
    HBITMAP bitmap;
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = gl_surface(32, FALSE, SIDE, SIDE, &bitmap, &pixels);
    line("format", (DWORD)pick(dc, PFD_DRAW_TO_BITMAP, 32, 0, 0));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    glMatrixMode(0x1701);
    glOrtho(-3.0, 3.0, -3.0, 3.0, -10.0, 10.0);
    glMatrixMode(0x1700);
    glRotatef(37.0f, 1.0f, 2.0f, 0.5f);
    glColor3f(1.0f, 1.0f, 1.0f);
    quadrics();
    put("gluquad: exit\r\n");
    ExitProcess(42);
}
