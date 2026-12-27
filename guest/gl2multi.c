/*
 * OpenGL 2.x の複数のテクスチャ。gl2buffer と同じく、Windows の互換パックで測る。仕様で決まる値 (状態の問い合わせ、誤り、
 * 0 と 255 と割り切れる値の色) だけを書き出す。
 */
#include "glbits.h"
#include "wgl.h"

IMPORT void *WINAPI wglGetProcAddress(const char *name);

#define GL_TEXTURE0 0x84C0u
#define GL_ACTIVE_TEXTURE 0x84E0u
#define GL_CLIENT_ACTIVE_TEXTURE 0x84E1u

typedef void(WINAPI *Unit)(DWORD texture);
typedef void(WINAPI *Coord)(DWORD texture, float s, float t);

/* 先の 3 つは場面で呼ぶ。残りは番地があるかだけを見る。 */
static const char *const NAMES[] = {"glActiveTexture", "glClientActiveTexture", "glMultiTexCoord2f", "glActiveTextureARB",
                                    "glClientActiveTextureARB", "glMultiTexCoord2fARB", "glMultiTexCoord1f", "glMultiTexCoord2fv",
                                    "glMultiTexCoord3f", "glMultiTexCoord4f", "glMultiTexCoord2d", "glMultiTexCoord2i",
                                    "glMultiTexCoord2s"};
static void *procs[13];

static void value(const char *name, DWORD got) {
    line(name, got);
    line("error", glGetError());
}

static void integer(const char *name, DWORD which) {
    int held = -1;
    glGetIntegerv(which, &held);
    value(name, (DWORD)held);
}

static void pixel(const char *name) {
    static DWORD seen;
    glReadPixels(32, 32, 1, 1, 0x1908, 0x1401, &seen);
    value(name, seen & 0x00FFFFFFu);
}

static void square(void) {
    Coord coord = (Coord)procs[2];
    glBegin(7);
    coord(GL_TEXTURE0, 0.25f, 0.5f);
    coord(GL_TEXTURE0 + 1, 0.75f, 0.5f);
    glVertex2f(-0.5f, -0.5f);
    glVertex2f(0.5f, -0.5f);
    glVertex2f(0.5f, 0.5f);
    glVertex2f(-0.5f, 0.5f);
    glEnd();
}

static void texture(DWORD name, DWORD color) {
    static DWORD texel;
    texel = color;
    glBindTexture(0x0DE1, name);
    glTexParameteri(0x0DE1, 0x2801, 0x2600);
    glTexParameteri(0x0DE1, 0x2800, 0x2600);
    glTexImage2D(0x0DE1, 0, 0x1908, 1, 1, 0, 0x1908, 0x1401, &texel);
}

static void units(void) {
    Unit active = (Unit)procs[0];
    Unit client = (Unit)procs[1];
    integer("active", GL_ACTIVE_TEXTURE);
    integer("client", GL_CLIENT_ACTIVE_TEXTURE);
    active(GL_TEXTURE0 + 1);
    value("select", 0);
    integer("active", GL_ACTIVE_TEXTURE);
    integer("client", GL_CLIENT_ACTIVE_TEXTURE);
    active(0x1234);
    value("select bad", 0);
    client(0x1234);
    value("client bad", 0);
    value("enabled", glIsEnabled(0x0DE1));
    active(GL_TEXTURE0);
    texture(1, 0xFF00FFFFu); /* 黄 */
    glEnable(0x0DE1);
    glColor4f(1.0f, 1.0f, 1.0f, 1.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    square();
    pixel("one unit");
    active(GL_TEXTURE0 + 1);
    texture(2, 0xFFFFFF00u); /* 水色 */
    glEnable(0x0DE1);
    glClear(GL_COLOR_BUFFER_BIT);
    square();
    pixel("modulated");
    glTexEnvi(0x2300, 0x2200, 0x0104); /* GL_ADD */
    value("add", 0);
    glClear(GL_COLOR_BUFFER_BIT);
    square();
    pixel("added");
    glTexEnvi(0x2300, 0x2200, 0x2100); /* GL_MODULATE */
    /* 二つ目の単位は自分の座標を使う */
    {
        static const DWORD two[2] = {0xFF0000FFu, 0xFFFF0000u}; /* 赤、青 */
        glBindTexture(0x0DE1, 3);
        glTexParameteri(0x0DE1, 0x2801, 0x2600);
        glTexParameteri(0x0DE1, 0x2800, 0x2600);
        glTexImage2D(0x0DE1, 0, 0x1908, 2, 1, 0, 0x1908, 0x1401, two);
    }
    glClear(GL_COLOR_BUFFER_BIT);
    square();
    pixel("own coords");
    active(GL_TEXTURE0);
    glDisable(0x0DE1);
    glClear(GL_COLOR_BUFFER_BIT);
    square();
    pixel("second only");
    active(GL_TEXTURE0 + 1);
    glDisable(0x0DE1);
    active(GL_TEXTURE0);
}

static void floats(const char *name, DWORD which, int at) {
    float held[16];
    int i;
    for (i = 0; i < 16; i++) {
        held[i] = -1.0f;
    }
    glGetFloatv(which, held);
    value(name, (DWORD)(int)(held[at] * 100.0f));
}

/* 単位ごとの状態 */
static void states(void) {
    Unit active = (Unit)procs[0];
    Unit client = (Unit)procs[1];
    Coord coord = (Coord)procs[2];
    static float first[8] = {0.25f, 0.5f, 0.25f, 0.5f, 0.25f, 0.5f, 0.25f, 0.5f};
    static float second[8] = {0.75f, 0.5f, 0.75f, 0.5f, 0.75f, 0.5f, 0.75f, 0.5f};
    static float corners[8] = {-0.5f, -0.5f, 0.5f, -0.5f, 0.5f, 0.5f, -0.5f, 0.5f};
    int most = 0;
    glGetIntegerv(0x84E2, &most); /* GL_MAX_TEXTURE_UNITS */
    value("units", (DWORD)most);
    active(GL_TEXTURE0 + (DWORD)most - 1u);
    value("last unit", 0);
    active(GL_TEXTURE0 + (DWORD)most);
    value("past last", 0);
    integer("active", GL_ACTIVE_TEXTURE);
    active(GL_TEXTURE0);

    glTexCoord2f(0.125f, 0.0f);
    coord(GL_TEXTURE0 + 1, 0.5f, 0.0f);
    floats("coord of first", 0x0B03, 0);
    active(GL_TEXTURE0 + 1);
    floats("coord of second", 0x0B03, 0);
    glTexCoord2f(0.875f, 0.0f);
    floats("plain coord on second", 0x0B03, 0);
    active(GL_TEXTURE0);
    floats("plain coord on first", 0x0B03, 0);
    coord(GL_TEXTURE0 + (DWORD)most, 0.5f, 0.5f);
    value("coord past last", 0);

    integer("binding first", 0x8069);
    active(GL_TEXTURE0 + 1);
    integer("binding second", 0x8069);
    glTexEnvi(0x2300, 0x2200, 0x0104);
    active(GL_TEXTURE0);
    {
        int mode = 0;
        glGetTexEnviv(0x2300, 0x2200, &mode);
        value("env of first", (DWORD)mode);
    }

    active(GL_TEXTURE0 + 1);
    glTexEnvi(0x2300, 0x2200, 0x2100);
    glMatrixMode(0x1702); /* GL_TEXTURE */
    glTranslatef(0.25f, 0.0f, 0.0f);
    floats("matrix of second", 0x0BA8, 12);
    glPushMatrix();
    integer("depth of second", 0x0BA5);
    active(GL_TEXTURE0);
    floats("matrix of first", 0x0BA8, 12);
    integer("depth of first", 0x0BA5);
    active(GL_TEXTURE0 + 1);
    glPopMatrix();
    glLoadIdentity();
    glMatrixMode(0x1700);

    /* 属性を積んで戻す */
    glPushAttrib(0x00040000); /* GL_TEXTURE_BIT */
    active(GL_TEXTURE0);
    glTexEnvi(0x2300, 0x2200, 0x0104);
    glPopAttrib();
    integer("popped active", GL_ACTIVE_TEXTURE);
    active(GL_TEXTURE0);
    {
        int mode = 0;
        glGetTexEnviv(0x2300, 0x2200, &mode);
        value("popped env of first", (DWORD)mode);
    }

    /* 頂点の配列 */
    glEnable(0x0DE1);
    active(GL_TEXTURE0 + 1);
    glEnable(0x0DE1);
    glVertexPointer(2, 0x1406, 0, corners);
    glEnableClientState(0x8074);
    glTexCoordPointer(2, 0x1406, 0, first);
    glEnableClientState(0x8078);
    client(GL_TEXTURE0 + 1);
    integer("client", GL_CLIENT_ACTIVE_TEXTURE);
    value("array on second", glIsEnabled(0x8078));
    glTexCoordPointer(2, 0x1406, 0, second);
    glEnableClientState(0x8078);
    glClear(GL_COLOR_BUFFER_BIT);
    glDrawArrays(7, 0, 4);
    value("drawn", 0);
    pixel("two arrays");
    glDisableClientState(0x8078);
    coord(GL_TEXTURE0 + 1, 0.25f, 0.5f);
    glClear(GL_COLOR_BUFFER_BIT);
    glDrawArrays(7, 0, 4);
    pixel("one array");
    client(GL_TEXTURE0);
    value("array on first", glIsEnabled(0x8078));
    glDisableClientState(0x8078);
    glDisableClientState(0x8074);
    glDisable(0x0DE1);
    active(GL_TEXTURE0);
    glDisable(0x0DE1);
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    int i;
    int all = 1;
    int index;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    gl_class("gl2", 0x20u);
    window = gl_window("gl2");
    dc = GetDC(window);
    for (i = 0; i < (int)sizeof want; i++) {
        ((volatile BYTE *)&want)[i] = 0;
    }
    want.size = sizeof want;
    want.version = 1;
    want.flags = PFD_SUPPORT_OPENGL | PFD_DRAW_TO_WINDOW | PFD_DOUBLEBUFFER;
    want.color_bits = 32;
    index = ChoosePixelFormat(dc, &want);
    line("format", SetPixelFormat(dc, index, &want));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    line("version at least 2", glGetString(0x1F02)[0] >= '2');
    for (i = 0; i < 13; i++) {
        procs[i] = wglGetProcAddress(NAMES[i]);
        line(NAMES[i], procs[i] != NULL);
        all &= i > 2 || procs[i] != NULL;
    }
    line("error", glGetError());
    if (all) {
        glViewport(0, 0, 64, 64);
        glDisable(GL_DITHER);
        units();
        states();
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2multi: exit\r\n");
    ExitProcess(42);
}
