/*
 * 行列の呼び出し (回転・拡大・平行移動・掛け算・投影) の後の GL_MODELVIEW_MATRIX の語を確かめる。
 * Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

static DWORD state = 1;

static int below(DWORD bound) {
    state = state * 1664525u + 1013904223u;
    return (int)((state >> 16) % bound);
}

/* -8 から 8 までの、単精度で割り切れない値。 */
static float any(void) {
    return (float)(below(48000) - 24000) / 3000.0f;
}

static void shown(const char *name, int at) {
    static float m[16];
    int i;
    glGetFloatv(0x0BA6, m);
    line(name, (DWORD)at);
    for (i = 0; i < 16; i++) {
        line("m", ((DWORD *)m)[i]);
    }
}

static void base(void) {
    float m[16];
    int i;
    for (i = 0; i < 16; i++) {
        m[i] = any();
    }
    glLoadMatrixf(m);
}

static void turn(void) {
    float degrees = any() * 45.0f;
    float x = any(), y = any(), z = any();
    glRotatef(degrees, x, y, z);
}

void entry(void) {
    static const float quarters[5] = {0.0f, 90.0f, 180.0f, 270.0f, -90.0f};
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    int i, j;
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
    line("format", SetPixelFormat(dc, ChoosePixelFormat(dc, &want), &want));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    glMatrixMode(0x1700);
    for (i = 0; i < 24; i++) {
        glLoadIdentity();
        turn();
        shown("turn", i);
    }
    for (i = 0; i < 5; i++) {
        for (j = 0; j < 4; j++) {
            glLoadIdentity();
            glRotatef(quarters[i], j == 0 || j == 3 ? 1.0f : 0.0f, j == 1 || j == 3 ? 2.0f : 0.0f, j == 2 || j == 3 ? -3.0f : 0.0f);
            shown("quarter", i * 10 + j);
        }
    }
    for (i = 0; i < 12; i++) {
        /* 長さが 0 の軸、ごく短い軸、一つの向きだけの短い軸。 */
        static const float axes[12][3] = {{0.0f, 0.0f, 0.0f},          {0.0f, 0.0f, 1.0e-6f},          {0.0f, -1.0e-6f, 0.0f},
                                          {1.0e-6f, 0.0f, 0.0f},       {1.0e-5f, 1.0e-5f, 0.0f},       {7.0e-5f, 7.0e-5f, 0.0f},
                                          {7.1e-5f, 7.1e-5f, 0.0f},    {6.0e-5f, 6.0e-5f, 6.0e-5f},    {0.0f, 1.0e-3f, 1.0e-3f},
                                          {-0.0f, -0.0f, -1.0f},       {1.0e30f, 1.0e30f, 0.0f},       {3.0e-23f, 3.0e-23f, 0.0f}};
        base();
        glRotatef(30.0f, axes[i][0], axes[i][1], axes[i][2]);
        shown("short", i);
    }
    for (i = 0; i < 8; i++) {
        base();
        turn();
        shown("turned", i);
        base();
        glScalef(any(), any(), any());
        shown("scaled", i);
        base();
        glTranslatef(any(), any(), any());
        shown("shifted", i);
        base();
        {
            float m[16];
            for (j = 0; j < 16; j++) {
                m[j] = any();
            }
            glMultMatrixf(m);
        }
        shown("product", i);
        glLoadIdentity();
        turn();
        glScalef(any(), any(), any());
        turn();
        glTranslatef(any(), any(), any());
        shown("chain", i);
        glLoadIdentity();
        glRotated((double)any() * 45.0, (double)any(), (double)any(), (double)any());
        shown("double", i);
        glLoadIdentity();
        glFrustum(-(double)any() / 7.0 - 2.0, 1.3 + (double)i / 7.0, -0.7, 1.1 + (double)i / 3.0, 0.3 + (double)i / 9.0, 100.0 + (double)i / 11.0);
        shown("frustum", i);
        base();
        glFrustum(-1.1, 1.3 + (double)i / 7.0, -0.7, 1.9, 0.3 + (double)i / 9.0, 50.0);
        shown("onfrustum", i);
        base();
        glOrtho(-3.3, 1.3 + (double)i / 7.0, -0.7, 5.1 + (double)i / 3.0, -1.7, 100.0 + (double)i / 11.0);
        shown("ortho", i);
    }
    line("error", glGetError());
    wglMakeCurrent(NULL, NULL);
    put("gl2matrices: exit\r\n");
    ExitProcess(42);
}
