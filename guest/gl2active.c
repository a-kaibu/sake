/*
 * 有効な一様変数と属性の一覧 (glGetActiveUniform・glGetActiveAttrib) と、一様変数の値の問い合わせ (glGetUniform{f,i}v)。
 * 名前・大きさ・型・並びの番号、名前を写す所の大きさ、誤り、配列の要素と行列の読み方を確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

static const char *const PLAIN_VERTEX = "attribute vec2 shift;\nattribute float spare;\nattribute vec4 tint;\nuniform mat4 turn;\nvarying vec4 held;\n"
    "void main() { held = tint; gl_Position = turn * vec4(gl_Vertex.xy + shift, 0.0, 1.0); }\n";
static const char *const PLAIN_FRAGMENT = "uniform vec4 shade;\nuniform float level;\nuniform vec2 pairs[3];\nuniform vec3 idle;\nuniform mat3 bend;\n"
    "uniform sampler2D picture;\nvarying vec4 held;\n"
    "void main() { gl_FragColor = held * shade * level + vec4(pairs[2] + pairs[0], 0.0, 1.0) + vec4(bend * held.xyz, 0.0)"
    " + texture2D(picture, held.xy); }\n";
static const char *const BUILT_VERTEX = "attribute vec3 along;\nvoid main() { gl_Position = gl_ModelViewProjectionMatrix * (gl_Vertex + vec4(along, 0.0)); }\n";
static const char *const BUILT_FRAGMENT = "uniform float zeta;\nuniform float alpha;\nvoid main() { gl_FragColor = vec4(zeta, alpha, 0.0, 1.0); }\n";

/* 名前、戻り値、引数。 */
#define ACTIVE(f)                                                                                                         \
    f(location_of, "glGetUniformLocation", int, (DWORD program, const char *name))                                        \
    f(active_uniform, "glGetActiveUniform", void, (DWORD program, DWORD index, int room, int *length, int *size, DWORD *type, char *name)) \
    f(active_attrib, "glGetActiveAttrib", void, (DWORD program, DWORD index, int room, int *length, int *size, DWORD *type, char *name))   \
    f(uniform_fv, "glGetUniformfv", void, (DWORD program, int location, float *out))                                      \
    f(uniform_iv, "glGetUniformiv", void, (DWORD program, int location, int *out))                                        \
    f(uniform1f, "glUniform1f", void, (int location, float x))                                                            \
    f(uniform4f, "glUniform4f", void, (int location, float x, float y, float z, float w))                                 \
    f(uniform2fv, "glUniform2fv", void, (int location, int count, const float *values))                                   \
    f(uniform1i, "glUniform1i", void, (int location, int x))                                                              \
    f(matrix3, "glUniformMatrix3fv", void, (int location, int count, BYTE transpose, const float *values))                \
    f(matrix4, "glUniformMatrix4fv", void, (int location, int count, BYTE transpose, const float *values))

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

static void refusals(ask asked, DWORD program, DWORD unlinked, DWORD shader) {
    line("past", 0);
    one(asked, program, 32, 64);
    line("room -1", 0);
    one(asked, program, 0, -1);
    line("room 3", 0);
    one(asked, program, 0, 3);
    line("room 1", 0);
    one(asked, program, 0, 1);
    line("room 0", 0);
    one(asked, program, 0, 0);
    line("past and room", 0);
    one(asked, program, 32, -1);
    line("no program", 0);
    one(asked, 0, 0, 64);
    line("unknown", 0);
    one(asked, 9999, 0, 64);
    line("shader", 0);
    one(asked, shader, 0, 64);
    line("unlinked", 0);
    one(asked, unlinked, 0, 64);
}

static void floats_at(const char *name, DWORD program, int location) {
    static float out[16];
    int i;
    for (i = 0; i < 16; i++) {
        out[i] = 1234.0f;
    }
    uniform_fv(program, location, out);
    value(name, ((DWORD *)out)[0]);
    for (i = 1; i < 16; i++) {
        line(" f", ((DWORD *)out)[i]);
    }
}

static void integers_at(const char *name, DWORD program, int location) {
    static int out[16];
    int i;
    for (i = 0; i < 16; i++) {
        out[i] = 0x7777;
    }
    uniform_iv(program, location, out);
    value(name, (DWORD)out[0]);
    for (i = 1; i < 16; i++) {
        line(" i", (DWORD)out[i]);
    }
}

static void both(const char *name, DWORD program, const char *uniform) {
    int location = location_of(program, uniform);
    floats_at(name, program, location);
    integers_at(name, program, location);
}

static void values(DWORD program, DWORD unlinked, DWORD shader) {
    static const float PAIRS[6] = {1.5f, -2.5f, 3.75f, -0.25f, 100000000.0f, 0.5f};
    static const float NINE[9] = {1, 2, 3, 4, 5, 6, 7, 8, 9};
    static const float SIXTEEN[16] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16};
    both("fresh shade", program, "shade");
    use_program(program);
    uniform4f(location_of(program, "shade"), 0.5f, -1.5f, 2.5f, -3000000000.0f);
    uniform1f(location_of(program, "level"), 2.5f);
    uniform2fv(location_of(program, "pairs"), 3, PAIRS);
    uniform1i(location_of(program, "picture"), 3);
    matrix3(location_of(program, "bend"), 1, 0, NINE);
    matrix4(location_of(program, "turn"), 1, 1, SIXTEEN);
    use_program(0);
    both("shade", program, "shade");
    both("level", program, "level");
    both("pairs", program, "pairs");
    both("pairs 1", program, "pairs[1]");
    both("pairs 2", program, "pairs[2]");
    both("picture", program, "picture");
    both("bend", program, "bend");
    both("turn", program, "turn");
    floats_at("location -1", program, -1);
    integers_at("location -1", program, -1);
    floats_at("location past", program, 999);
    floats_at("no program", 0, 0);
    floats_at("unknown", 9999, 0);
    floats_at("shader", shader, 0);
    floats_at("unlinked", unlinked, 0);
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    DWORD program, unlinked, shader;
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
        program = built(PLAIN_VERTEX, PLAIN_FRAGMENT);
        unlinked = create_program();
        shader = create_shader(VERTEX_SHADER);
        list(program);
        line("uniform refusals", 0);
        refusals(active_uniform, program, unlinked, shader);
        {
            /* 名前を写す所が無くても大きさと型は答える。属性の方は互換パックが止まる。 */
            static int size;
            static DWORD type;
            active_uniform(program, 0, 64, NULL, &size, &type, NULL);
            value("no name", type);
            line(" size", (DWORD)size);
        }
        line("attribute refusals", 0);
        refusals(active_attrib, program, unlinked, shader);
        values(program, unlinked, shader);
        list(built(BUILT_VERTEX, BUILT_FRAGMENT));
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2active: exit\r\n");
    ExitProcess(42);
}
