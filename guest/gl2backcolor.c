/*
 * GLSL の gl_BackColor と GL_VERTEX_PROGRAM_TWO_SIDE を確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

/* 名前、戻り値、引数。 */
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

static void pixel(int x, int y) {
    static DWORD seen;
    glReadPixels(x, y, 1, 1, 0x1908, 0x1401, &seen);
    value("seen", seen & 0x00FFFFFFu);
}

#define VERTEX(colors) "void main() { " colors " gl_Position = gl_Vertex; }\n"
#define PLAIN "void main() { gl_FragColor = gl_Color; }\n"

static const char *const CASES[][2] = {
    {VERTEX("gl_FrontColor = vec4(1.0, 0.0, 0.0, 1.0); gl_BackColor = vec4(0.0, 1.0, 0.0, 1.0);"), PLAIN},
    {VERTEX("gl_FrontColor = vec4(1.0, 0.0, 0.0, 1.0);"), PLAIN},
    {VERTEX("gl_BackColor = vec4(0.0, 1.0, 0.0, 1.0);"), PLAIN},
    {VERTEX("gl_FrontColor = gl_Color; gl_BackColor = gl_Color.zxyw * 2.0;"), PLAIN},
    {VERTEX("gl_FrontColor = vec4(1.0, 0.0, 0.0, 1.0); gl_BackColor = vec4(0.0, 1.0, 0.0, 1.0);"),
     "void main() { gl_FragColor = gl_FrontFacing ? vec4(gl_Color.rg, 1.0, 1.0) : gl_Color; }\n"},
};

/* 四つの角の色を変えて、左の四角は反時計回り、右の四角は時計回りに描く。 */
static void quads(void) {
    static const float AT[8][2] = {{-1.0f, -1.0f}, {0.0f, -1.0f}, {0.0f, 1.0f}, {-1.0f, 1.0f}, {0.0f, -1.0f}, {0.0f, 1.0f}, {1.0f, 1.0f}, {1.0f, -1.0f}};
    int i;
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(7);
    for (i = 0; i < 8; i++) {
        glColor3f((i & 3) == 0 ? 0.25f : 0.5f, (i & 3) == 1 ? 0.125f : 0.375f, (i & 3) == 2 ? 0.0f : 0.25f);
        glVertex2f(AT[i][0], AT[i][1]);
    }
    glEnd();
}

/* 同じ色の線と点。面の向きを持たない形はどちらの色か。 */
static void thin(void) {
    glClear(GL_COLOR_BUFFER_BIT);
    glColor3f(0.25f, 0.5f, 0.75f);
    glBegin(1);
    glVertex2f(0.5f, -0.484375f);
    glVertex2f(-0.5f, -0.484375f);
    glEnd();
    glBegin(0);
    glVertex2f(0.265625f, 0.265625f);
    glEnd();
}

static void read(void) {
    pixel(16, 16);
    pixel(48, 16);
    pixel(16, 48);
}

/* 両面の色の入り切りが効くのは、何を変えた後か。右の四角 (裏) と左の四角 (表) を読む。 */
static void sides(void) {
    quads();
    pixel(16, 16);
    pixel(48, 16);
}

static void latched(DWORD program) {
    glDisable(0x8643);
    use_program(program);
    sides();
    glEnable(0x8643);
    sides();
    sides();
    use_program(program);
    sides();
    glDisable(0x8643);
    sides();
    use_program(program);
    sides();
    glEnable(0x8643);
    use_program(0);
    use_program(program);
    sides();
    glDisable(0x8643);
    use_program(0);
    glEnable(0x8643);
    use_program(program);
    sides();
}

static void drawn(DWORD program) {
    int two, winding, flat;
    use_program(program);
    for (two = 0; two < 2; two++) {
        if (two) {
            glEnable(0x8643);
        } else {
            glDisable(0x8643);
        }
        for (winding = 0; winding < 2; winding++) {
            glFrontFace(winding ? 0x0900 : 0x0901);
            for (flat = 0; flat < 2; flat++) {
                glShadeModel(flat ? 0x1D00 : 0x1D01);
                quads();
                read();
            }
        }
        glFrontFace(0x0901);
        glShadeModel(0x1D01);
        thin();
        pixel(16, 16);
        pixel(40, 40);
    }
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    DWORD program;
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
        line("enabled", (DWORD)glIsEnabled(0x8643));
        line("error", glGetError());
        glEnable(0x8643);
        line("enabled", (DWORD)glIsEnabled(0x8643));
        line("error", glGetError());
        for (i = 0; i < (int)(sizeof CASES / sizeof CASES[0]); i++) {
            line("case", (DWORD)i);
            program = built(CASES[i][0], CASES[i][1]);
            drawn(program);
            latched(program);
            line("error", glGetError());
        }
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2backcolor: exit\r\n");
    ExitProcess(42);
}
