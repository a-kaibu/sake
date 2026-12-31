/*
 * 固定の行列 gl_ModelViewMatrix と gl_ProjectionMatrix を読むシェーダーの、描いた画素と一覧と場所を確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

/* 固定の行列を読む組。頂点の段と画素の段の順。 */
static const char *const CASES[][2] = {
    {"void main() { gl_Position = gl_ProjectionMatrix * (gl_ModelViewMatrix * gl_Vertex); }\n",
     "void main() { gl_FragColor = vec4(0.2, 0.4, 0.6, 1.0); }\n"},
    {"uniform float lead;\nvarying vec4 tone;\nvoid main() { tone = gl_ModelViewMatrix * vec4(0.25, 0.5, 0.0, 0.0); gl_Position = gl_ModelViewProjectionMatrix * gl_Vertex * lead; }\n",
     "varying vec4 tone;\nvoid main() { gl_FragColor = vec4(tone.xyz, 1.0); }\n"},
    {"void main() { gl_Position = gl_ModelViewProjectionMatrix * gl_Vertex; }\n",
     "uniform vec4 tint;\nvoid main() { gl_FragColor = gl_ProjectionMatrix * vec4(1.0, 1.0, 0.0, 0.0) * 0.5 + gl_ModelViewMatrix * tint; }\n"},
    {"void main() { gl_Position = ftransform(); gl_Position += gl_ProjectionMatrix * vec4(0.0) + gl_ModelViewMatrix * vec4(0.0); }\n",
     "void main() { gl_FragColor = vec4(1.0, 0.0, 1.0, 1.0); }\n"},
};

/* 場所を尋ねる名前。 */
static const char *const ASKED[] = {"gl_ModelViewMatrix", "gl_ProjectionMatrix", "gl_ModelViewProjectionMatrix", "lead", "tint"};

/* 名前、戻り値、引数。 */
#define ACTIVE(f)                                                                                                         \
    f(location_of, "glGetUniformLocation", int, (DWORD program, const char *name))                                        \
    f(active_uniform, "glGetActiveUniform", void, (DWORD program, DWORD index, int room, int *length, int *size, DWORD *type, char *name)) \
    f(active_attrib, "glGetActiveAttrib", void, (DWORD program, DWORD index, int room, int *length, int *size, DWORD *type, char *name)) \
    f(uniform_1f, "glUniform1f", void, (int location, float held)) \
    f(uniform_4fv, "glUniform4fv", void, (int location, int count, const float *held))

ACTIVE(DECLARE)
#define FIND_ONE(pointer, name, result, arguments)                    \
    pointer = (result(WINAPI *) arguments)wglGetProcAddress(name);    \
    line(name, pointer != NULL);                                      \
    all = all && pointer != NULL;

static int found(void) {
    int all = 1;
    ACTIVE(FIND_ONE)
    return all;
}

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

typedef void(WINAPI *ask)(DWORD, DWORD, int, int *, int *, DWORD *, char *);

static void one(ask asked, DWORD program, DWORD index, int room) {
    static char name[64];
    static int length, size;
    static DWORD type;
    int i;
    for (i = 0; i < 63; i++) {
        ((volatile char *)name)[i] = '#';
    }
    name[63] = 0;
    length = 0x7777;
    size = 0x7777;
    type = 0x7777;
    asked(program, index, room, &length, &size, &type, name);
    value(name, type);
    line(" size", (DWORD)size);
    line(" length", (DWORD)length);
}

static void list(DWORD program) {
    static int uniforms, attributes;
    int i;
    program_is("uniforms", program, 0x8B86);
    program_is("uniform length", program, 0x8B87);
    program_is("attributes", program, 0x8B89);
    program_is("attribute length", program, 0x8B8A);
    uniforms = 0;
    attributes = 0;
    get_program(program, 0x8B86, &uniforms);
    get_program(program, 0x8B89, &attributes);
    for (i = 0; i < uniforms && i < 32; i++) {
        line("uniform", (DWORD)i);
        one(active_uniform, program, (DWORD)i, 64);
    }
    for (i = 0; i < attributes && i < 32; i++) {
        line("attribute", (DWORD)i);
        one(active_attrib, program, (DWORD)i, 64);
    }
}


static void pixel(int x, int y) {
    static DWORD seen;
    glReadPixels(x, y, 1, 1, 0x1908, 0x1401, &seen);
    value("seen", seen & 0x00FFFFFFu);
}

/* 行列を掛けて、四角形を描いて画素を読む。 */
static void drawn(DWORD program) {
    static const float TINT[4] = {0.5f, 0.25f, 0.125f, 1.0f};
    static const int AT[4][2] = {{8, 8}, {32, 32}, {44, 20}, {56, 56}};
    int i;
    use_program(program);
    uniform_1f(location_of(program, "lead"), 1.0f);
    uniform_4fv(location_of(program, "tint"), 1, TINT);
    glMatrixMode(0x1701);
    glLoadIdentity();
    glOrtho(-2.0, 2.0, -1.0, 3.0, -1.0, 1.0);
    glMatrixMode(0x1700);
    glLoadIdentity();
    glTranslatef(0.25f, 0.5f, 0.0f);
    glRotatef(30.0f, 0.0f, 0.0f, 1.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(7);
    glVertex2f(-1.0f, -0.5f);
    glVertex2f(1.0f, -0.5f);
    glVertex2f(1.0f, 1.5f);
    glVertex2f(-1.0f, 1.5f);
    glEnd();
    for (i = 0; i < 4; i++) {
        pixel(AT[i][0], AT[i][1]);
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
    if (find() && found()) {
        int at;
        glViewport(0, 0, 64, 64);
        for (i = 0; i < (int)(sizeof CASES / sizeof CASES[0]); i++) {
            line("case", (DWORD)i);
            program = built(CASES[i][0], CASES[i][1]);
            list(program);
            for (at = 0; at < (int)(sizeof ASKED / sizeof ASKED[0]); at++) {
                line(ASKED[at], (DWORD)(location_of(program, ASKED[at]) == -1));
            }
            drawn(program);
        }
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2builtins: exit\r\n");
    ExitProcess(42);
}
