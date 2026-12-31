/*
 * GLSL の構造体の一様変数の名前と場所、欄の読み書き、全体の代入と組み立てを確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

static const char *const PLACED = "void main() { gl_Position = vec4(gl_Vertex.xy, 0.0, 1.0); }\n";
static const char *const UNIFORMS =
    "struct Tone { vec3 color; float amount; };\n"
    "struct Lamp { Tone tone; float weight[3]; vec2 lost; };\n"
    "uniform float first;\n"
    "uniform Lamp lamp;\n"
    "uniform struct { float a; float b_c; } pair, other;\n"
    "void main() { gl_FragColor = vec4(lamp.tone.color * lamp.tone.amount, lamp.weight[0] + lamp.weight[2] + first + pair.b_c + other.a); }\n";
static const char *const LOCALS =
    "struct Tone { vec3 color; float amount; };\n"
    "struct Pair { Tone one; Tone two; };\n"
    "const Tone base = Tone(vec3(0.25, 0.5, 0.75), 1.0);\n"
    "Tone kept;\n"
    "uniform float first;\n"
    "void main() {\n"
    "    Pair both = Pair(base, Tone(vec3(first), 0.5));\n"
    "    kept = both.one;\n"
    "    both.one = both.two;\n"
    "    both.two = kept;\n"
    "    both = Pair(both.two, both.one);\n"
    "    kept.color.g += both.two.amount;\n"
    "    gl_FragColor = vec4(both.one.color.r, kept.color.g, both.two.color.b, 1.0);\n"
    "}\n";

#define TYPES "struct Tone { vec3 color; float amount; };\n" "struct Pair { Tone one; Tone two; };\n" "uniform float first;\n" "const Tone base = Tone(vec3(0.25, 0.5, 0.75), 1.0);\n"
#define BUILT TYPES "void main() {\n    Pair both = Pair(base, Tone(vec3(first), 0.5));\n"
#define SHOWN "    gl_FragColor = vec4(both.one.color.b, both.two.color.b, both.two.amount, 1.0);\n}\n"

/* 全体の代入と組み立ての、一つずつの組。 */
static const char *const COPIES[] = {
    BUILT SHOWN,
    BUILT "    Tone kept = both.one;\n    both.one = both.two;\n    both.two = kept;\n" SHOWN,
    BUILT "    both = Pair(both.two, both.one);\n" SHOWN,
    BUILT "    both.one = both.two;\n" SHOWN,
    BUILT "    Pair other = both;\n    other.two.color = vec3(0.125);\n    both = other;\n" SHOWN,
    BUILT "    Tone kept = both.two;\n    kept.color.b += 0.25;\n    both.two = kept;\n" SHOWN,
};

/* 構造体を引数と答えにする関数の組。 */
#define FUNCS TYPES "uniform Tone given;\n" \
    "Tone halved(Tone t) { t.color *= 0.5; return t; }\n" \
    "Pair both(in Tone a, Tone b) { return Pair(a, b); }\n" \
    "void swapped(inout Pair p) { Tone kept = p.one; p.one = p.two; p.two = kept; }\n" \
    "void made(out Tone t, float amount) { t = Tone(vec3(amount), amount); }\n" \
    "float total(Tone t) { return t.color.r + t.amount; }\n"
static const char *const CALLS[] = {
    FUNCS "void main() { Tone a = halved(base); Pair p = both(a, Tone(vec3(first), 0.5)); swapped(p); gl_FragColor = vec4(p.one.color.b, p.two.color.b, total(p.one), 1.0); }\n",
    FUNCS "void main() { Tone a; made(a, first); halved(a); gl_FragColor = vec4(total(a), a.color.g * 0.5, total(Tone(a.color, 0.25)), 1.0); }\n",
    FUNCS "void main() { Tone a; a = halved(given); gl_FragColor = vec4(a.color, total(a)); }\n",
};

/* 構造体の配列の組。 */
#define LAMPS "struct Lamp { vec3 color; float amount; };\n" "uniform Lamp lamps[3];\n" "uniform float first;\n"
static const char *const ARRAYS[] = {
    LAMPS "void main() { gl_FragColor = vec4(lamps[1].color, lamps[0].amount); }\n",
    LAMPS "void main() { vec3 sum = vec3(0.0); for (int i = 0; i < 2; i++) { sum += lamps[i].color * lamps[i].amount; } gl_FragColor = vec4(sum, 1.0); }\n",
    LAMPS "void main() { Lamp held[2]; held[0] = Lamp(vec3(first), 0.5); held[1] = lamps[2]; Lamp one = held[0]; held[0] = held[1]; held[1] = one;\n"
          "    int at = int(first * 3.0); gl_FragColor = vec4(held[at].color.r, held[0].color.g, held[1].amount, 1.0); }\n",
};
static const char *const ELEMENTS[] = {"lamps", "lamps[0]", "lamps[0].color", "lamps[1].color", "lamps[1].amount", "lamps[2].color", "lamps[2].amount"};

/* 使う欄の違う、構造体の一様変数の組。 */
static const char *const PARTS[] = {
    "struct S { float a; float b[4]; vec2 c; };\nuniform S one;\nuniform S two;\nuniform float alone;\nvoid main() { gl_FragColor = vec4(one.b[1]); }\n",
    "struct S { float a; float b[4]; vec2 c; };\nuniform S one;\nvoid main() { gl_FragColor = vec4(one.a); }\n",
    "struct T { float x; float y; };\nstruct S { T in1; T in2; };\nuniform S one;\nvoid main() { gl_FragColor = vec4(one.in2.y); }\n",
};

/* 場所を尋ねる名前。 */
static const char *const ASKED[] = {"first", "lamp", "lamp.tone", "lamp.tone.color", "lamp.tone.amount", "lamp.weight", "lamp.weight[0]", "lamp.weight[2]",
                                    "lamp.lost", "pair.a", "pair.b_c", "other.a", "other.b_c"};

/* 名前、戻り値、引数。 */
#define ACTIVE(f)                                                                                                         \
    f(location_of, "glGetUniformLocation", int, (DWORD program, const char *name))                                        \
    f(uniform1f, "glUniform1f", void, (int location, float x))                                                            \
    f(uniform3f, "glUniform3f", void, (int location, float x, float y, float z))                                          \
    f(active_uniform, "glGetActiveUniform", void, (DWORD program, DWORD index, int room, int *length, int *size, DWORD *type, char *name)) \
    f(active_attrib, "glGetActiveAttrib", void, (DWORD program, DWORD index, int room, int *length, int *size, DWORD *type, char *name))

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

static void pixel(const char *name) {
    static DWORD seen;
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(7);
    glVertex2f(-1.0f, -1.0f);
    glVertex2f(1.0f, -1.0f);
    glVertex2f(1.0f, 1.0f);
    glVertex2f(-1.0f, 1.0f);
    glEnd();
    glReadPixels(32, 32, 1, 1, 0x1908, 0x1401, &seen);
    value(name, seen);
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
    want.alpha_bits = 8;
    line("format", SetPixelFormat(dc, ChoosePixelFormat(dc, &want), &want));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    if (find() && found()) {
        glViewport(0, 0, 64, 64);
        program = built(PLACED, UNIFORMS);
        list(program);
        for (i = 0; i < (int)(sizeof ASKED / sizeof ASKED[0]); i++) {
            value(ASKED[i], (DWORD)location_of(program, ASKED[i]));
        }
        use_program(program);
        uniform3f(location_of(program, "lamp.tone.color"), 0.5f, 0.25f, 1.0f);
        uniform1f(location_of(program, "lamp.tone.amount"), 0.75f);
        uniform1f(location_of(program, "lamp.weight[0]"), 0.125f);
        uniform1f(location_of(program, "lamp.weight[2]"), 0.25f);
        uniform1f(location_of(program, "first"), 0.0625f);
        uniform1f(location_of(program, "pair.b_c"), 0.0625f);
        uniform1f(location_of(program, "other.a"), 0.25f);
        value("set", 0);
        pixel("uniform pixel");
        program = built(PLACED, LOCALS);
        list(program);
        use_program(program);
        uniform1f(location_of(program, "first"), 0.375f);
        pixel("local pixel");
        for (i = 0; i < (int)(sizeof COPIES / sizeof COPIES[0]); i++) {
            program = built(PLACED, COPIES[i]);
            list(program);
            use_program(program);
            uniform1f(location_of(program, "first"), 0.375f);
            pixel("copy");
        }
        for (i = 0; i < (int)(sizeof CALLS / sizeof CALLS[0]); i++) {
            program = built(PLACED, CALLS[i]);
            list(program);
            use_program(program);
            uniform1f(location_of(program, "first"), 0.375f);
            uniform3f(location_of(program, "given.color"), 1.0f, 0.5f, 0.25f);
            uniform1f(location_of(program, "given.amount"), 0.25f);
            pixel("call");
        }
        for (i = 0; i < (int)(sizeof ARRAYS / sizeof ARRAYS[0]); i++) {
            int at;
            program = built(PLACED, ARRAYS[i]);
            list(program);
            for (at = 0; at < (int)(sizeof ELEMENTS / sizeof ELEMENTS[0]); at++) {
                value(ELEMENTS[at], (DWORD)location_of(program, ELEMENTS[at]));
            }
            use_program(program);
            uniform1f(location_of(program, "first"), 0.375f);
            uniform3f(location_of(program, "lamps[0].color"), 0.5f, 0.25f, 0.125f);
            uniform1f(location_of(program, "lamps[0].amount"), 0.5f);
            uniform3f(location_of(program, "lamps[1].color"), 0.25f, 0.5f, 0.75f);
            uniform1f(location_of(program, "lamps[1].amount"), 0.25f);
            uniform3f(location_of(program, "lamps[2].color"), 0.125f, 0.625f, 0.875f);
            uniform1f(location_of(program, "lamps[2].amount"), 0.75f);
            pixel("array");
        }
        for (i = 0; i < (int)(sizeof PARTS / sizeof PARTS[0]); i++) {
            list(built(PLACED, PARTS[i]));
        }
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2struct: exit\r\n");
    ExitProcess(42);
}
