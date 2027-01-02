/*
 * いろいろな呼び出しで作ったモデルビューの行列で glClipPlane した面を、glGetClipPlane で読む (逆行列の値が出る)。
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

/* -8 から 8 までの、1/64 の刻みの 0 でない値。 */
static float any(void) {
    int step = below(1024) - 512;
    return (float)(step >= 0 ? step + 1 : step) / 64.0f;
}

static void turn(void) {
    float degrees = any() * 45.0f;
    float x = any(), y = any(), z = any();
    glRotatef(degrees, x, y, z);
}

static void stretch(void) {
    float x = any(), y = any(), z = any();
    glScalef(x, y, z);
}

static void swell(void) {
    float s = any();
    glScalef(s, s, s);
}

static void shift(void) {
    float x = any(), y = any(), z = any();
    glTranslatef(x, y, z);
}

/* `kind` の呼び出しでモデルビューの行列を作る。 */
static void placed(int kind) {
    static float held[16];
    int i;
    glMatrixMode(0x1700);
    glLoadIdentity();
    switch (kind) {
    case 0: break;
    case 1: shift(); break;
    case 2: stretch(); break;
    case 3: swell(); break;
    case 4: shift(); stretch(); break;
    case 5: shift(); swell(); break;
    case 6: glRotatef(any() * 45.0f, 0.0f, 0.0f, 1.0f); break;
    case 7: turn(); break;
    case 8: turn(); swell(); break;
    case 9: swell(); turn(); break;
    case 10: turn(); stretch(); break;
    case 11: turn(); shift(); break;
    case 12: shift(); turn(); swell(); break;
    case 13: turn(); turn(); break;
    case 14:
    case 15:
    case 16:
    case 17:
        for (i = 0; i < 16; i++) {
            ((volatile float *)held)[i] = any();
        }
        if (kind != 15) {
            held[3] = 0.0f;
            held[7] = 0.0f;
            held[11] = 0.0f;
            held[15] = 1.0f;
        }
        if (kind == 16) {
            glMultMatrixf(held);
        } else if (kind == 17) {
            turn();
            glMultMatrixf(held);
        } else {
            glLoadMatrixf(held);
        }
        break;
    case 18: turn(); glGetFloatv(0x0BA6, held); glLoadMatrixf(held); break;
    case 19: glFrustum(-1.0, 2.0, -0.5, 1.0, 1.0, 10.0); break;
    case 20: glOrtho(-1.0, 2.0, -0.5, 1.0, 1.0, 10.0); break;
    case 21: glRotatef(90.0f, 1.0f, 0.0f, 0.0f); swell(); break;
    case 22: swell(); shift(); break;
    case 23: turn(); swell(); glPushMatrix(); glPopMatrix(); break;
    case 24: glScalef(-2.0f, -2.0f, -2.0f); turn(); break;
    /* 逆の無い行列。拡大で潰すものと、読み込んだもの。 */
    case 25: glScalef(0.0f, 1.0f, 2.0f); break;
    case 26: turn(); glScalef(1.0f, 0.0f, 1.0f); break;
    default:
        for (i = 0; i < 16; i++) {
            ((volatile float *)held)[i] = i % 5 == 0 && i != 5 ? 1.0f : 0.0f;
        }
        glLoadMatrixf(held);
        break;
    }
}

/* 光源の位置と向き、テクスチャの座標を作る目の面も、同じ行列で置いて読み返す。 */
static void told(const double *plane) {
    static float given[4], held[4];
    int j;
    for (j = 0; j < 4; j++) {
        given[j] = (float)plane[j];
    }
    glLightfv(0x4000, 0x1203, given);
    glGetLightfv(0x4000, 0x1203, held);
    for (j = 0; j < 4; j++) {
        value("at", ((DWORD *)held)[j]);
    }
    glLightfv(0x4000, 0x1204, given);
    glGetLightfv(0x4000, 0x1204, held);
    for (j = 0; j < 3; j++) {
        value("aim", ((DWORD *)held)[j]);
    }
    glTexGenfv(0x2000, 0x2502, given);
    glGetTexGenfv(0x2000, 0x2502, held);
    for (j = 0; j < 4; j++) {
        value("eye", ((DWORD *)held)[j]);
    }
}

void entry(void) {
    static const int ORDER[] = {23, 24, 21, 8,  0,  1,  2,  3,  4,  5,  6,  7,  8,  9,  10, 11, 12, 13, 14, 15, 16,
                    17, 18, 19, 20, 21, 22, 23, 24, 8,  7,  15, 8,  7,  19, 8,  7,  20, 8,  7, 25, 26, 27, 6};
    static union {
        double held[4];
        DWORD words[8];
    } read;
    static double plane[4];
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    int i, j, kind, round;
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
    for (i = 0; i < (int)(sizeof ORDER / sizeof ORDER[0]); i++) {
        kind = ORDER[i];
        for (round = 0; round < 3; round++) {
            line("kind", (DWORD)(i * 1000 + kind * 10 + round));
            placed(kind);
            for (j = 0; j < 4; j++) {
                plane[j] = (double)any() / 3.0;
            }
            glClipPlane(0x3000, plane);
            glGetClipPlane(0x3000, read.held);
            for (j = 0; j < 8; j++) {
                value("p", read.words[j]);
            }
            told(plane);
        }
    }
    line("error", glGetError());
    wglMakeCurrent(NULL, NULL);
    put("gl2plane: exit\r\n");
    ExitProcess(42);
}
