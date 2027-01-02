/*
 * いろいろな呼び出しで作ったモデルビューの行列の gl_NormalMatrix の値を、断片シェーダーから 8 ビットずつ読む。
 * Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

#define ACTIVE(f)                                                                                \
    f(location_of, "glGetUniformLocation", int, (DWORD program, const char *name))               \
    f(uniform_3f, "glUniform3f", void, (int location, float x, float y, float z))

ACTIVE(DECLARE)
#define FIND_ONE(pointer, name, result, arguments)                 \
    pointer = (result(WINAPI *) arguments)wglGetProcAddress(name); \
    all = all && pointer != NULL;

static int found(void) {
    int all = 1;
    ACTIVE(FIND_ONE)
    return all;
}

static const char *const VERTEX = "void main() { gl_Position = gl_Vertex; }\n";

/* 4 倍した値の整数の部分と、残りの 3 バイト。 */
static const char *const FRAGMENT =
    "uniform vec3 column;\nuniform vec3 row;\nvoid main() {\n"
    "  float a = dot(gl_NormalMatrix * column, row) * 4.0;\n"
    "  float h = floor(a);\n  float r = (a - h) * 256.0;\n  float m = floor(r);\n"
    "  float s = (r - m) * 256.0;\n  float l = floor(s);\n  float t = floor((s - l) * 256.0);\n"
    "  gl_FragColor = vec4((h + 128.0) / 255.0, m / 255.0, l / 255.0, t / 255.0);\n}\n";

static DWORD built(void) {
    DWORD program = create_program();
    DWORD first = create_shader(VERTEX_SHADER);
    DWORD second = create_shader(FRAGMENT_SHADER);
    source_of(first, 1, &VERTEX, 0);
    source_of(second, 1, &FRAGMENT, 0);
    compile_shader(first);
    compile_shader(second);
    attach_shader(program, first);
    attach_shader(program, second);
    link_program(program);
    program_is("link status", program, LINK_STATUS);
    return program;
}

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
    default: glScalef(-2.0f, -2.0f, -2.0f); turn(); break;
    }
}

static void matrix(void) {
    static float held[16];
    int i;
    glGetFloatv(0x0BA6, held);
    for (i = 0; i < 16; i++) {
        value("m", ((DWORD *)held)[i]);
    }
}

void entry(void) {
    static DWORD seen;
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    DWORD program;
    int i, kind, round, column, row;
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
    want.alpha_bits = 8;
    line("format", SetPixelFormat(dc, ChoosePixelFormat(dc, &want), &want));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    if (find() && found()) {
        int at_column, at_row;
        /* 色は一様なので、小さい区画に描く。 */
        glViewport(0, 0, 4, 4);
        program = built();
        use_program(program);
        at_column = location_of(program, "column");
        at_row = location_of(program, "row");
        /* 投影の行列 (19・20) や読み込んだ行列 (15) の後でも、同じ作り方が同じ値になるかを見るための順。 */
        static const int ORDER[] = {23, 24, 21, 8,  0,  1,  2,  3,  4,  5,  6,  7,  8,  9,  10, 11, 12, 13, 14, 15, 16,
                                    17, 18, 19, 20, 21, 22, 23, 24, 8,  7,  15, 8,  7,  19, 8,  7,  20, 8,  7};
        for (i = 0; i < (int)(sizeof ORDER / sizeof ORDER[0]); i++) {
            kind = ORDER[i];
            for (round = 0; round < 3; round++) {
                line("kind", (DWORD)(i * 1000 + kind * 10 + round));
                placed(kind);
                matrix();
                for (column = 0; column < 3; column++) {
                    uniform_3f(at_column, column == 0 ? 1.0f : 0.0f, column == 1 ? 1.0f : 0.0f, column == 2 ? 1.0f : 0.0f);
                    for (row = 0; row < 3; row++) {
                        uniform_3f(at_row, row == 0 ? 1.0f : 0.0f, row == 1 ? 1.0f : 0.0f, row == 2 ? 1.0f : 0.0f);
                        glBegin(7);
                        glVertex2f(-1.0f, -1.0f);
                        glVertex2f(1.0f, -1.0f);
                        glVertex2f(1.0f, 1.0f);
                        glVertex2f(-1.0f, 1.0f);
                        glEnd();
                        glReadPixels(1, 1, 1, 1, 0x1908, 0x1401, &seen);
                        value("n", seen);
                    }
                }
            }
        }
    }
    line("error", glGetError());
    wglMakeCurrent(NULL, NULL);
    put("gl2inverse: exit\r\n");
    ExitProcess(42);
}
