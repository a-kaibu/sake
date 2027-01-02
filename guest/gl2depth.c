/*
 * GLSL の gl_FragCoord.z と .w の値の下の桁。値を [0.5, 1) に寄せて 24 ビットの整数にし、3 つの色の
 * バイトと、寄せた回数のバイトで出す。割る数の違う角の形と、そろった角の形を描く。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

#define PLACED "void main() { gl_Position = gl_Vertex; }\n"

#define BYTES(value) \
    "void main() { float s = " value "; float e = 0.0;" \
    " for (int i = 0; i < 12; i++) { if (s < 0.5) { s *= 2.0; e += 1.0; } }" \
    " float m = s * 16777216.0; float hi = floor(m / 65536.0);" \
    " float mid = floor((m - hi * 65536.0) / 256.0); float lo = m - hi * 65536.0 - mid * 256.0;" \
    " gl_FragColor = vec4(hi, mid, lo, e) / 255.0; }\n"

static const char *const READ[] = {BYTES("gl_FragCoord.z"), BYTES("gl_FragCoord.w")};

/* 割る数の違う角の四角形、割る数のそろった角の三角形、割る数の大きく違う角の三角形。 */
static const float SHAPES[3][4][4] = {
    {{-0.7f, -0.6f, -0.5f, 1.0f}, {1.6f, -1.4f, 0.4f, 2.0f}, {2.4f, 2.1f, 1.8f, 3.0f}, {-1.3f, 1.6f, 0.2f, 2.0f}},
    {{-0.9f, -0.8f, -0.3f, 1.0f}, {0.85f, -0.7f, 0.1f, 1.0f}, {0.1f, 0.9f, 0.7f, 1.0f}, {0.1f, 0.9f, 0.7f, 1.0f}},
    {{-1.9f, -1.8f, -0.2f, 2.0f}, {6.3f, -6.1f, 5.6f, 7.0f}, {0.3f, 4.6f, 1.3f, 5.0f}, {0.3f, 4.6f, 1.3f, 5.0f}},
};

static DWORD built(const char *vertex, const char *fragment) {
    DWORD program = create_program();
    DWORD first = create_shader(VERTEX_SHADER);
    DWORD second = create_shader(FRAGMENT_SHADER);
    source_of(first, 1, &vertex, 0);
    source_of(second, 1, &fragment, 0);
    compile_shader(first);
    compile_shader(second);
    attach_shader(program, first);
    attach_shader(program, second);
    link_program(program);
    program_is("link status", program, LINK_STATUS);
    return program;
}

static void seen(const float (*corners)[4]) {
    static const int AT[12][2] = {{14, 16}, {32, 32}, {47, 20}, {45, 50}, {18, 44}, {32, 12},
                                  {25, 25}, {39, 27}, {31, 39}, {52, 13}, {13, 11}, {33, 55}};
    static DWORD read;
    int i;
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(7);
    for (i = 0; i < 4; i++) {
        const float *at = corners[i];
        glVertex4f(at[0], at[1], at[2], at[3]);
    }
    glEnd();
    for (i = 0; i < 12; i++) {
        glReadPixels(AT[i][0], AT[i][1], 1, 1, 0x1908, 0x1401, &read);
        value("seen", read);
    }
}

static void every(const float (*corners)[4]) {
    static DWORD read[64 * 64];
    int i;
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(4);
    for (i = 0; i < 3; i++) {
        const float *at = corners[i];
        glVertex4f(at[0], at[1], at[2], at[3]);
    }
    glEnd();
    glReadPixels(0, 0, 64, 64, 0x1908, 0x1401, read);
    for (i = 0; i < 64 * 64; i++) {
        if (read[i] != 0) {
            value("at", (DWORD)i);
            value("is", read[i]);
        }
    }
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    int i;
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
    if (find()) {
        glViewport(0, 0, 64, 64);
        for (i = 0; i < 2; i++) {
            int shape;
            DWORD program = built(PLACED, READ[i]);
            line("read", (DWORD)i);
            use_program(program);
            for (shape = 0; shape < 3; shape++) {
                line("shape", (DWORD)shape);
                seen(SHAPES[shape]);
            }
            /* 奥行きの範囲を狭めた四角形。 */
            glDepthRange(0.1, 0.7);
            seen(SHAPES[0]);
            glDepthRange(0.0, 1.0);
            /* 平面の式を割り出すための、角のそろった三角形と違う三角形の全ての画素。 */
            every(SHAPES[1]);
            every(SHAPES[2]);
        }
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2depth: exit\r\n");
    ExitProcess(42);
}
