/*
 * GLSL 1.20 の正方でない行列と、glUniformMatrix*x*fv を確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

typedef struct {
    const char *vertex;
    const char *fragment;
    int picks;
} CASE;

static const CASE CASES[] = {
    {"#version 120\nvoid main() { gl_Position = gl_Vertex; }\n",
     "#version 120\nuniform mat2x3 m23;\nuniform mat3x2 m32;\nuniform mat2x4 m24;\nuniform mat4x2 m42;\nuniform mat3x4 m34;\nuniform mat4x3 m43;\nuniform int which;\nvoid main() { vec4 c = vec4(0.0); if (which == 0) { c.rgb = (m23 * vec2(0.5, 0.25)).rgb; } if (which == 1) { c.rgb = (vec3(0.5, 0.25, 0.75) * m23).rgr; } if (which == 2) { c.rgb = (m32 * vec3(0.5, 0.25, 0.75)).rgr; } if (which == 3) { c.rgb = (vec2(0.5, 0.25) * m32).rgb; } if (which == 4) { c.rgb = (m24 * vec2(0.5, 0.25)).rgb; } if (which == 5) { c.rgb = (vec4(0.5, 0.25, 0.75, 1.0) * m24).rgr; } if (which == 6) { c.rgb = (m42 * vec4(0.5, 0.25, 0.75, 1.0)).rgr; } if (which == 7) { c.rgb = (vec2(0.5, 0.25) * m42).rgb; } if (which == 8) { c.rgb = (m34 * vec3(0.5, 0.25, 0.75)).rgb; } if (which == 9) { c.rgb = (vec4(0.5, 0.25, 0.75, 1.0) * m34).rgb; } if (which == 10) { c.rgb = (m43 * vec4(0.5, 0.25, 0.75, 1.0)).rgb; } if (which == 11) { c.rgb = (vec3(0.5, 0.25, 0.75) * m43).rgb; } gl_FragColor = vec4(c.rgb, 1.0); }\n", 12},
    {"#version 120\nvoid main() { gl_Position = gl_Vertex; }\n",
     "#version 120\nuniform mat2x3 m23;\nuniform mat3x2 m32;\nuniform mat2x4 m24;\nuniform mat4x2 m42;\nuniform mat3x4 m34;\nuniform mat4x3 m43;\nuniform int which;\nvoid main() { vec4 c = vec4(0.0); if (which == 0) { c.rgb = m23[1].rgb; } if (which == 1) { mat3x2 t = transpose(m23); c.rgb = (t[2]).rgr; } if (which == 2) { mat2x3 p = matrixCompMult(m23, m23) * 2.0 - m23; c.rgb = p[1].rgb; } if (which == 3) { c.rgb = m32[2].rgr; } if (which == 4) { mat2x3 t = transpose(m32); c.rgb = (t[1]).rgb; } if (which == 5) { mat3x2 p = matrixCompMult(m32, m32) * 2.0 - m32; c.rgb = p[1].rgr; } if (which == 6) { c.rgb = m24[1].rgb; } if (which == 7) { mat4x2 t = transpose(m24); c.rgb = (t[3]).rgr; } if (which == 8) { mat2x4 p = matrixCompMult(m24, m24) * 2.0 - m24; c.rgb = p[1].rgb; } if (which == 9) { c.rgb = m42[3].rgr; } if (which == 10) { mat2x4 t = transpose(m42); c.rgb = (t[1]).rgb; } if (which == 11) { mat4x2 p = matrixCompMult(m42, m42) * 2.0 - m42; c.rgb = p[1].rgr; } if (which == 12) { c.rgb = m34[2].rgb; } if (which == 13) { mat4x3 t = transpose(m34); c.rgb = (t[3]).rgb; } if (which == 14) { mat3x4 p = matrixCompMult(m34, m34) * 2.0 - m34; c.rgb = p[1].rgb; } if (which == 15) { c.rgb = m43[3].rgb; } if (which == 16) { mat3x4 t = transpose(m43); c.rgb = (t[2]).rgb; } if (which == 17) { mat4x3 p = matrixCompMult(m43, m43) * 2.0 - m43; c.rgb = p[1].rgb; } gl_FragColor = vec4(c.rgb, 1.0); }\n", 18},
    {"#version 120\nvoid main() { gl_Position = gl_Vertex; }\n",
     "#version 120\nuniform mat2x3 m23;\nuniform mat3x2 m32;\nuniform mat2x4 m24;\nuniform mat4x2 m42;\nuniform mat3x4 m34;\nuniform mat4x3 m43;\nuniform int which;\nvoid main() { vec4 c = vec4(0.0); if (which == 0) { mat3x3 p = m23 * m32; c.rgb = p * vec3(0.5, 0.25, 0.75); } if (which == 1) { mat2 p = m32 * m23; c.rg = p * vec2(0.5, 0.25); } if (which == 2) { mat4x4 p = m24 * m42; c.rgb = (p[3]).rgb; } if (which == 3) { mat2x2 p = m42 * m24; c.rg = p[1]; } if (which == 4) { mat4x3 p = m23 * m42; c.rgb = p[3]; } if (which == 5) { mat3x4 p = m24 * m32; c.rgb = p[2].rgb; } if (which == 6) { mat2x3 p = m23; p *= mat2(0.5, 0.25, 0.75, 1.0); c.rgb = p[1]; } if (which == 7) { mat3x2 p = m32 + m32 / 2.0; c.rg = p[2]; mat3x2 q = m32 * 1.5; c.b = (p == q) ? 0.5 : 0.25; } if (which == 8) { mat2x3 p = -m23 + 1.0; c.rgb = p[0]; } if (which == 9) { mat2x3 q = m23 * 1.0; c.r = (q != m23) ? 0.5 : 0.25; c.g = (m23 == mat2x3(m23)) ? 0.5 : 0.25; c.b = (m32 == mat3x2(1.0)) ? 0.5 : 0.25; } gl_FragColor = vec4(c.rgb, 1.0); }\n", 10},
    {"#version 120\nvoid main() { gl_Position = gl_Vertex; }\n",
     "#version 120\nuniform mat2x3 m23;\nuniform mat3x2 m32;\nuniform mat2x4 m24;\nuniform mat4x2 m42;\nuniform mat3x4 m34;\nuniform mat4x3 m43;\nuniform int which;\nvoid main() { vec4 c = vec4(0.0); if (which == 0) { mat2x3 p = mat2x3(0.5); c.rgb = vec3(p[0].x, p[0].y, p[1].y); } if (which == 1) { mat2x3 p = mat2x3(0.03125, 0.0625, 0.09375, 0.125, 0.15625, 0.1875); c.rgb = vec3(p[1].x, p[1].y, p[1].x); } if (which == 2) { mat2x3 p = mat2x3(vec3(0.25), m23[1]); c.rgb = vec3(p[0].y, p[1].x, p[1].y); } if (which == 3) { mat3x2 p = mat3x2(0.5); c.rgb = vec3(p[0].x, p[0].y, p[1].y); } if (which == 4) { mat3x2 p = mat3x2(0.03125, 0.0625, 0.09375, 0.125, 0.15625, 0.1875); c.rgb = vec3(p[1].x, p[2].y, p[2].x); } if (which == 5) { mat3x2 p = mat3x2(vec2(0.25), m32[1], m32[0]); c.rgb = vec3(p[0].y, p[1].x, p[2].y); } if (which == 6) { mat2x4 p = mat2x4(0.5); c.rgb = vec3(p[0].x, p[0].y, p[1].y); } if (which == 7) { mat2x4 p = mat2x4(0.03125, 0.0625, 0.09375, 0.125, 0.15625, 0.1875, 0.21875, 0.25); c.rgb = vec3(p[1].x, p[1].y, p[1].x); } if (which == 8) { mat2x4 p = mat2x4(vec4(0.25), m24[1]); c.rgb = vec3(p[0].y, p[1].x, p[1].y); } if (which == 9) { mat4x2 p = mat4x2(0.5); c.rgb = vec3(p[0].x, p[0].y, p[1].y); } if (which == 10) { mat4x2 p = mat4x2(0.03125, 0.0625, 0.09375, 0.125, 0.15625, 0.1875, 0.21875, 0.25); c.rgb = vec3(p[1].x, p[3].y, p[3].x); } if (which == 11) { mat4x2 p = mat4x2(vec2(0.25), m42[1], m42[0], m42[0]); c.rgb = vec3(p[0].y, p[1].x, p[3].y); } if (which == 12) { mat3x4 p = mat3x4(0.5); c.rgb = vec3(p[0].x, p[0].y, p[1].y); } if (which == 13) { mat3x4 p = mat3x4(0.03125, 0.0625, 0.09375, 0.125, 0.15625, 0.1875, 0.21875, 0.25, 0.28125, 0.3125, 0.34375, 0.375); c.rgb = vec3(p[1].x, p[2].y, p[2].x); } if (which == 14) { mat3x4 p = mat3x4(vec4(0.25), m34[1], m34[0]); c.rgb = vec3(p[0].y, p[1].x, p[2].y); } if (which == 15) { mat4x3 p = mat4x3(0.5); c.rgb = vec3(p[0].x, p[0].y, p[1].y); } if (which == 16) { mat4x3 p = mat4x3(0.03125, 0.0625, 0.09375, 0.125, 0.15625, 0.1875, 0.21875, 0.25, 0.28125, 0.3125, 0.34375, 0.375); c.rgb = vec3(p[1].x, p[3].y, p[3].x); } if (which == 17) { mat4x3 p = mat4x3(vec3(0.25), m43[1], m43[0], m43[0]); c.rgb = vec3(p[0].y, p[1].x, p[3].y); } if (which == 18) { mat3 p = mat3(m23); c.rgb = vec3(p[0].z, p[2].x, p[2].z); } if (which == 19) { mat2x4 p = mat2x4(m32); c.rgb = vec3(p[0].y, p[1].z, p[1].w); } if (which == 20) { mat4x2 p = mat4x2(m23); c.rgb = vec3(p[1].y, p[2].x, p[3].y); } if (which == 21) { mat2 p = mat2(m34); c.rgb = vec3(p[0], p[1].y); } if (which == 22) { mat4x3 p = mat4x3(mat2(0.25, 0.5, 0.75, 1.0)); c.rgb = vec3(p[1].y, p[2].z, p[3].x); } if (which == 23) { mat2x3 p = outerProduct(vec3(0.5, 0.25, 0.75), vec2(1.0, 0.5)); c.rgb = p[1]; } if (which == 24) { mat3x2 p = outerProduct(vec2(0.5, 0.25), vec3(1.0, 0.5, 0.75)); c.rg = p[2]; } if (which == 25) { mat4x3 p = outerProduct(vec3(0.5, 0.25, 0.75), vec4(1.0, 0.5, 0.25, 0.75)); c.rgb = p[3]; } gl_FragColor = vec4(c.rgb, 1.0); }\n", 26},
    {"#version 120\nvoid main() { gl_Position = gl_Vertex; }\n",
     "#version 120\nuniform mat2x3 m23;\nuniform mat3x2 m32;\nuniform mat2x4 m24;\nuniform mat4x2 m42;\nuniform mat3x4 m34;\nuniform mat4x3 m43;\nuniform int which;\nuniform mat2x3 arr[2];\nvoid main() { vec4 c = vec4(0.0); if (which == 0) { c.rgb = arr[1][1]; } if (which == 1) { c.rg = vec3(0.5) * arr[0]; } if (which == 2) { mat2x3 local[2]; local[0] = arr[1]; local[1] = arr[0]; c.rgb = local[1][0]; } gl_FragColor = vec4(c.rgb, 1.0); }\n", 3},
    {"#version 120\nuniform mat2x3 m23;\nuniform mat3x2 m32;\nuniform mat2x4 m24;\nuniform mat4x2 m42;\nuniform mat3x4 m34;\nuniform mat4x3 m43;\nvarying mat2x3 across;\nvarying mat3x2 other;\nvoid main() { across = m23; other = m32; gl_Position = gl_Vertex; }\n",
     "#version 120\nvarying mat2x3 across;\nvarying mat3x2 other;\nuniform int which;\nvoid main() { vec4 c = vec4(0.0); if (which == 0) { c.rgb = across[1]; } if (which == 1) { c.rg = other[2]; c.b = across[0].z; } gl_FragColor = vec4(c.rgb, 1.0); }\n", 2},
};

/* 頂点の段の名前を持つものは最後の一つ。 */
static const char *const BAD[] = {
    "#version 110\nuniform mat2x3 a;\nvoid main() { gl_FragColor = vec4(a[0], 1.0); }\n",
    "#version 120\nuniform mat2x3 a;\nvoid main() { gl_FragColor = vec4(a * vec3(1.0), 1.0); }\n",
    "#version 120\nuniform mat2x3 a;\nuniform mat2x3 b;\nvoid main() { gl_FragColor = vec4((a * b)[0], 1.0); }\n",
    "#version 120\nuniform mat2x3 a;\nuniform mat3x2 b;\nvoid main() { gl_FragColor = vec4((a + b)[0], 1.0); }\n",
    "#version 120\nvoid main() { mat2x3 a = mat2x3(1.0, 2.0, 3.0, 4.0, 5.0); gl_FragColor = vec4(a[0], 1.0); }\n",
    "#version 120\nvoid main() { mat2x3 a = mat2x3(mat2(1.0), 1.0); gl_FragColor = vec4(a[0], 1.0); }\n",
    "#version 120\nattribute mat2x3 a;\nvoid main() { gl_Position = vec4(a[0], 1.0); }\n",
    "#version 120\nvoid main() { mat2x3 a; gl_FragColor = vec4(a[2], 1.0); }\n",
};

#define MATRICES(f)                                                                     \
    f(location_of, "glGetUniformLocation", int, (DWORD program, const char *name))     \
    f(active_uniform, "glGetActiveUniform", void, (DWORD program, DWORD index, int room, int *length, int *size, DWORD *type, char *name)) \
    f(uniform_1i, "glUniform1i", void, (int location, int held))                       \
    f(uniform_2x3, "glUniformMatrix2x3fv", void, (int location, int count, BYTE transpose, const float *held)) \
    f(uniform_3x2, "glUniformMatrix3x2fv", void, (int location, int count, BYTE transpose, const float *held)) \
    f(uniform_2x4, "glUniformMatrix2x4fv", void, (int location, int count, BYTE transpose, const float *held)) \
    f(uniform_4x2, "glUniformMatrix4x2fv", void, (int location, int count, BYTE transpose, const float *held)) \
    f(uniform_3x4, "glUniformMatrix3x4fv", void, (int location, int count, BYTE transpose, const float *held)) \
    f(uniform_4x3, "glUniformMatrix4x3fv", void, (int location, int count, BYTE transpose, const float *held)) \
    f(get_uniform, "glGetUniformfv", void, (DWORD program, int location, float *held))

MATRICES(DECLARE)
#define FIND_ONE(pointer, name, result, arguments)                 \
    pointer = (result(WINAPI *) arguments)wglGetProcAddress(name); \
    line(name, pointer != NULL);                                   \
    all = all && pointer != NULL;

static int found(void) {
    int all = 1;
    MATRICES(FIND_ONE)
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

static float held[64];

static void set(DWORD program, const char *name, void(WINAPI *call)(int, int, BYTE, const float *), int count, BYTE transpose) {
    int at = location_of(program, name);
    if (at >= 0) {
        call(at, count, transpose, held);
        line("set error", glGetError());
    }
}

/* 正方でない行列の一様変数を、`transpose` の置き方で入れる。 */
static void filled(DWORD program, BYTE transpose) {
    set(program, "m23", uniform_2x3, 1, transpose);
    set(program, "m32", uniform_3x2, 1, transpose);
    set(program, "m24", uniform_2x4, 1, transpose);
    set(program, "m42", uniform_4x2, 1, transpose);
    set(program, "m34", uniform_3x4, 1, transpose);
    set(program, "m43", uniform_4x3, 1, transpose);
    set(program, "arr", uniform_2x3, 2, transpose);
}

static void list(DWORD program) {
    static char name[64];
    static int uniforms, length, size;
    static DWORD type;
    int i;
    uniforms = 0;
    get_program(program, 0x8B86, &uniforms);
    value("uniforms", (DWORD)uniforms);
    for (i = 0; i < uniforms && i < 16; i++) {
        type = 0;
        size = 0;
        active_uniform(program, (DWORD)i, 64, &length, &size, &type, name);
        value(name, type);
        line(" size", (DWORD)size);
        line(" location", (DWORD)location_of(program, name));
    }
}

static void got(DWORD program, const char *name, int parts) {
    static float seen[16];
    int i, at = location_of(program, name);
    if (at < 0) {
        return;
    }
    for (i = 0; i < 16; i++) {
        seen[i] = -1.0f;
    }
    get_uniform(program, at, seen);
    line(name, glGetError());
    for (i = 0; i < parts; i++) {
        value("part", *(DWORD *)&seen[i]);
    }
}

static void pixel(void) {
    static DWORD seen;
    glReadPixels(16, 16, 1, 1, 0x1908, 0x1401, &seen);
    value("seen", seen & 0x00FFFFFFu);
}

static void drawn(DWORD program, int picks) {
    int which, at = location_of(program, "which");
    for (which = 0; which < picks; which++) {
        uniform_1i(at, which);
        glClear(GL_COLOR_BUFFER_BIT);
        glBegin(7);
        glVertex2f(-1.0f, -1.0f);
        glVertex2f(1.0f, -1.0f);
        glVertex2f(1.0f, 1.0f);
        glVertex2f(-1.0f, 1.0f);
        glEnd();
        pixel();
    }
}

/* 行列の形の違う呼び出しは、値を変えずに失敗する。 */
static void refused(DWORD program) {
    int at = location_of(program, "m23");
    if (at < 0) {
        return;
    }
    uniform_3x2(at, 1, 0, held);
    line("shape error", glGetError());
    uniform_1i(at, 1);
    line("kind error", glGetError());
    uniform_2x3(at, 2, 0, held);
    line("count error", glGetError());
    uniform_2x3(at, -1, 0, held);
    line("negative error", glGetError());
    uniform_2x3(-1, 1, 0, held);
    line("absent error", glGetError());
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
        for (i = 0; i < 64; i++) {
            held[i] = (float)((i * 7 + 3) % 29) / 32.0f;
        }
        glViewport(0, 0, 64, 64);
        for (i = 0; i < (int)(sizeof CASES / sizeof CASES[0]); i++) {
            line("case", (DWORD)i);
            program = built(CASES[i].vertex, CASES[i].fragment);
            list(program);
            use_program(program);
            filled(program, 0);
            drawn(program, CASES[i].picks);
            got(program, "m23", 6);
            got(program, "m32", 6);
            got(program, "m43", 12);
            refused(program);
            filled(program, 1);
            got(program, "m23", 6);
            drawn(program, CASES[i].picks);
        }
        for (i = 0; i < (int)(sizeof BAD / sizeof BAD[0]); i++) {
            DWORD shader = create_shader(i == 6 ? VERTEX_SHADER : FRAGMENT_SHADER);
            line("bad", (DWORD)i);
            source_of(shader, 1, &BAD[i], 0);
            compile_shader(shader);
            shader_is("compiled", shader, 0x8B81);
        }
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2rect: exit\r\n");
    ExitProcess(42);
}
