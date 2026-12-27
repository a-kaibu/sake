/*
 * OpenGL 2.x の混ぜ方の追加 (式・色と不透明度で別の係数・定数の色)。gl2buffer と同じく、Windows の互換パックで測る。仕様で決まる値 (状態の問い合わせ、誤り、
 * 0 と 255 と割り切れる値の色) だけを書き出す。
 */
#include "glbits.h"
#include "wgl.h"

IMPORT void *WINAPI wglGetProcAddress(const char *name);

#define GL_BLEND 0x0BE2u
#define GL_BLEND_EQUATION 0x8009u

typedef void(WINAPI *Tint)(float red, float green, float blue, float alpha);
typedef void(WINAPI *Equation)(DWORD mode);
typedef void(WINAPI *Separate)(DWORD from, DWORD to, DWORD alpha_from, DWORD alpha_to);
typedef void(WINAPI *Equations)(DWORD color, DWORD alpha);

static const char *const NAMES[] = {"glBlendColor", "glBlendEquation", "glBlendFuncSeparate", "glBlendEquationSeparate"};
static void *procs[4];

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
    glBegin(7);
    glVertex2f(-0.5f, -0.5f);
    glVertex2f(0.5f, -0.5f);
    glVertex2f(0.5f, 0.5f);
    glVertex2f(-0.5f, 0.5f);
    glEnd();
}

static void flat(void) {
    glClearColor(0.0f, 1.0f, 0.0f, 1.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    glClearColor(0.0f, 0.0f, 0.0f, 0.0f);
    square();
}

static void blending(void) {
    Tint tint = (Tint)procs[0];
    Equation equation = (Equation)procs[1];
    Separate separate = (Separate)procs[2];
    Equations equations = (Equations)procs[3];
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
    {
        float held[4] = {-1.0f, -1.0f, -1.0f, -1.0f};
        int i;
        glGetFloatv(0x8005, held); /* GL_BLEND_COLOR */
        for (i = 0; i < 4; i++) {
            value("tint part", (DWORD)(int)held[i]);
        }
    }
    glBlendFunc(0x8001, 0); /* GL_CONSTANT_COLOR */
    value("constant", 0);
    glColor4f(1.0f, 1.0f, 1.0f, 1.0f);
    flat();
    pixel("tinted");
    separate(1, 0, 0, 1);
    value("separate", 0);
    integer("source color", 0x80C9);
    integer("destination color", 0x80C8);
    integer("source alpha", 0x80CB);
    integer("destination alpha", 0x80CA);
    glColor4f(0.0f, 0.0f, 1.0f, 1.0f);
    flat();
    pixel("separated");
    equations(0x8006, 0x800A);
    value("equations", 0);
    integer("color equation", GL_BLEND_EQUATION);
    integer("alpha equation", 0x883D);
    separate(0x1234, 0, 0, 1);
    value("separate bad", 0);
    /* 色の係数は両側で使える */
    glClear(0x4000);
    glColor4f(1.0f, 1.0f, 0.0f, 0.5f);
    equations(0x8006, 0x8006);
    glBlendFunc(0x0300, 0x0306); /* GL_SRC_COLOR, GL_DST_COLOR */
    value("both colors", 0);
    flat();
    pixel("colored");
    integer("alpha follows source", 0x80CB);
    integer("alpha follows destination", 0x80CA);
    glBlendFunc(0x8001, 0x8004); /* GL_CONSTANT_COLOR, GL_ONE_MINUS_CONSTANT_ALPHA */
    value("constants", 0);
    /* 属性を積むと式と定数の色も戻る */
    equations(0x800A, 0x800B);
    glPushAttrib(0x4000); /* GL_COLOR_BUFFER_BIT */
    equations(0x8007, 0x8008);
    tint(0.0f, 1.0f, 1.0f, 0.0f);
    glPopAttrib();
    integer("popped color equation", GL_BLEND_EQUATION);
    integer("popped alpha equation", 0x883D);
    {
        float held[4] = {-1.0f, -1.0f, -1.0f, -1.0f};
        glGetFloatv(0x8005, held);
        value("popped red", (DWORD)(int)held[0]);
        value("popped blue", (DWORD)(int)held[2]);
    }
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
    for (i = 0; i < 4; i++) {
        procs[i] = wglGetProcAddress(NAMES[i]);
        line(NAMES[i], procs[i] != NULL);
        all &= procs[i] != NULL;
    }
    line("error", glGetError());
    if (all) {
        glViewport(0, 0, 64, 64);
        glDisable(GL_DITHER);
        blending();
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2blend: exit\r\n");
    ExitProcess(42);
}
