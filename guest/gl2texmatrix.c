/*
 * GLSL の gl_TextureMatrix と、mat2x2・mat3x3・mat4x4 の名前を確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

#define VERTEX_0 "varying vec4 tone;\nvoid main() { tone = gl_TextureMatrix[0] * gl_MultiTexCoord0; gl_Position = gl_Vertex; }\n"
#define VERTEX_1 "varying vec4 tone;\nvoid main() { tone = gl_TextureMatrix[1] * gl_MultiTexCoord1; gl_Position = gl_Vertex; }\n"
#define PLAIN "varying vec4 tone;\nvoid main() { gl_FragColor = tone; }\n"

static const char *const CASES[][2] = {
    {VERTEX_0, PLAIN},
    {VERTEX_1, PLAIN},
    {"varying vec4 tone;\nvoid main() { tone = gl_TextureMatrix[1][3] * 0.5 + gl_TextureMatrix[0][0] * 0.25; gl_Position = gl_ModelViewProjectionMatrix * gl_Vertex; }\n", PLAIN},
    {"void main() { gl_Position = gl_Vertex; }\n", "void main() { gl_FragColor = gl_TextureMatrix[0] * vec4(1.0, 0.0, 0.0, 1.0); }\n"},
    {"uniform int which;\nvarying vec4 tone;\nvoid main() { tone = gl_TextureMatrix[which] * gl_MultiTexCoord0; gl_Position = gl_Vertex; }\n", PLAIN},
    {"#version 120\nuniform mat2x2 two;\nuniform mat3x3 three;\nuniform mat4x4 four;\nvarying vec4 tone;\n"
     "void main() { mat2x2 a = two; mat3x3 b = three; mat4x4 c = four; tone = vec4(a * vec2(1.0), (b * vec3(1.0)).x, (c * vec4(1.0)).x); gl_Position = gl_Vertex; }\n", PLAIN},
    {"#version 110\nuniform mat2x2 two;\nvoid main() { gl_Position = vec4(two * vec2(1.0), 0.0, 1.0); }\n", PLAIN},
    /* 固定の行列の一覧の順。 */
    {"uniform float lead;\nvarying vec4 tone;\nvoid main() { tone = gl_TextureMatrix[0] * vec4(gl_NormalMatrix * gl_Normal, lead); tone += gl_ProjectionMatrix * tone + gl_ModelViewMatrix * tone; gl_Position = gl_ModelViewProjectionMatrix * gl_Vertex; }\n", PLAIN},
};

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

typedef void(WINAPI *coords_2f)(DWORD, float, float);
static coords_2f multi;

/* 単位 `unit` のテクスチャの行列。ずらして伸ばすと回すを単位ごとに変える。 */
static void placed(int unit) {
    static const float HELD[16] = {0.5f, 0.1f, 0.0f, 0.05f, -0.25f, 0.75f, 0.0f, 0.0f, 0.1f, 0.2f, 0.5f, 0.1f, 0.2f, 0.3f, 0.4f, 0.9f};
    void(WINAPI * activate)(DWORD) = (void(WINAPI *)(DWORD))wglGetProcAddress("glActiveTexture");
    activate(0x84C0 + unit);
    glMatrixMode(0x1702);
    glLoadIdentity();
    if (unit == 0) {
        glTranslatef(0.25f, 0.125f, 0.0f);
        glScalef(0.5f, 0.25f, 1.0f);
    } else {
        glLoadMatrixf(HELD);
    }
    glMatrixMode(0x1700);
    activate(0x84C0);
}

static void drawn(DWORD program) {
    static const int AT[2][2] = {{16, 16}, {48, 40}};
    int i;
    use_program(program);
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(7);
    multi(0x84C0, 0.75f, 0.5f);
    multi(0x84C1, 0.5f, 0.875f);
    glVertex2f(-1.0f, -1.0f);
    glVertex2f(1.0f, -1.0f);
    glVertex2f(1.0f, 1.0f);
    glVertex2f(-1.0f, 1.0f);
    glEnd();
    for (i = 0; i < 2; i++) {
        pixel(AT[i][0], AT[i][1]);
    }
}

static void asked(DWORD program) {
    static const char *const ASKED[] = {"gl_TextureMatrix", "gl_TextureMatrix[0]", "two", "three", "four", "which"};
    int at;
    for (at = 0; at < 6; at++) {
        line(ASKED[at], (DWORD)location_of(program, ASKED[at]));
    }
}

static void limits(void) {
    static const DWORD NAMES[] = {0x84E2, 0x8871, 0x8872};
    static int held;
    int i;
    for (i = 0; i < 3; i++) {
        held = 0;
        glGetIntegerv(NAMES[i], &held);
        line("limit", (DWORD)held);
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
        multi = (coords_2f)wglGetProcAddress("glMultiTexCoord2f");
        glViewport(0, 0, 64, 64);
        limits();
        placed(0);
        placed(1);
        for (i = 0; i < (int)(sizeof CASES / sizeof CASES[0]); i++) {
            line("case", (DWORD)i);
            program = built(CASES[i][0], CASES[i][1]);
            list(program);
            asked(program);
            drawn(program);
        }
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2texmatrix: exit\r\n");
    ExitProcess(42);
}
