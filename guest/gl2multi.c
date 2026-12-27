/*
 * OpenGL 2.x の複数のテクスチャと混ぜ方の追加。gl2buffer と同じく、Windows の互換パックで測る。仕様で決まる値 (状態の問い合わせ、誤り、
 * 0 と 255 と割り切れる値の色) だけを書き出す。
 */
#include "glbits.h"
#include "wgl.h"

IMPORT void *WINAPI wglGetProcAddress(const char *name);

#define GL_BLEND 0x0BE2u
#define GL_TEXTURE0 0x84C0u
#define GL_ACTIVE_TEXTURE 0x84E0u
#define GL_CLIENT_ACTIVE_TEXTURE 0x84E1u
#define GL_BLEND_COLOR 0x8005u
#define GL_BLEND_EQUATION 0x8009u

typedef void(WINAPI *Unit)(DWORD texture);
typedef void(WINAPI *Coord)(DWORD texture, float s, float t);
typedef void(WINAPI *Tint)(float red, float green, float blue, float alpha);
typedef void(WINAPI *Equation)(DWORD mode);
typedef void(WINAPI *Separate)(DWORD from, DWORD to, DWORD alpha_from, DWORD alpha_to);
typedef void(WINAPI *Equations)(DWORD color, DWORD alpha);

static const char *const NAMES[] = {"glActiveTexture", "glClientActiveTexture", "glMultiTexCoord2f", "glBlendColor",
                                    "glBlendEquation", "glBlendFuncSeparate", "glBlendEquationSeparate"};
static void *procs[7];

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
    coord(GL_TEXTURE0, 0.5f, 0.5f);
    coord(GL_TEXTURE0 + 1, 0.5f, 0.5f);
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
    glDisable(0x0DE1);
    active(GL_TEXTURE0);
    glDisable(0x0DE1);
}

static void flat(void) {
    glClearColor(0.0f, 1.0f, 0.0f, 1.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    glClearColor(0.0f, 0.0f, 0.0f, 0.0f);
    square();
}

static void blending(void) {
    Tint tint = (Tint)procs[3];
    Equation equation = (Equation)procs[4];
    Separate separate = (Separate)procs[5];
    Equations equations = (Equations)procs[6];
    integer("equation", GL_BLEND_EQUATION);
    glEnable(GL_BLEND);
    glColor4f(1.0f, 0.0f, 0.0f, 1.0f);
    glBlendFunc(1, 1);
    flat();
    pixel("add");
    equation(0x800A); /* GL_FUNC_SUBTRACT */
    value("subtract", 0);
    flat();
    pixel("subtracted");
    equation(0x800B); /* GL_FUNC_REVERSE_SUBTRACT */
    flat();
    pixel("reverse");
    equation(0x8007); /* GL_MIN */
    flat();
    pixel("min");
    equation(0x8008); /* GL_MAX */
    flat();
    pixel("max");
    equation(0x1234);
    value("equation bad", 0);
    integer("equation", GL_BLEND_EQUATION);
    equation(0x8006);
    tint(1.0f, 1.0f, 0.0f, 1.0f);
    value("tint", 0);
    glBlendFunc(0x8001, 0); /* GL_CONSTANT_COLOR */
    value("constant", 0);
    glColor4f(1.0f, 1.0f, 1.0f, 1.0f);
    flat();
    pixel("tinted");
    separate(1, 0, 0, 1);
    value("separate", 0);
    glColor4f(0.0f, 0.0f, 1.0f, 1.0f);
    flat();
    pixel("separated");
    equations(0x8006, 0x800A);
    value("equations", 0);
    separate(0x1234, 0, 0, 1);
    value("separate bad", 0);
    glDisable(GL_BLEND);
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
    for (i = 0; i < 7; i++) {
        procs[i] = wglGetProcAddress(NAMES[i]);
        line(NAMES[i], procs[i] != NULL);
        all &= procs[i] != NULL;
    }
    line("error", glGetError());
    if (all) {
        glViewport(0, 0, 64, 64);
        glDisable(GL_DITHER);
        units();
        blending();
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2multi: exit\r\n");
    ExitProcess(42);
}
