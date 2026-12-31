/*
 * 画面の差 (dFdx・dFdy・fwidth) の値と、行列の transpose・outerProduct。引数の型の合わない呼び出しのコンパイルの成否も。
 * Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

struct pair {
    const char *name;
    const char *vertex;
    const char *fragment;
};

static const struct pair DRAWN[] = {
    {"screen derivatives",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\nfloat f = gl_FragCoord.x * gl_FragCoord.x * gl_FragCoord.y / 4096.0; gl_FragColor = vec4(dFdx(f), dFdy(f), fwidth(f) / 2.0, 1.0);\n}\n"},
    {"varying derivatives",
     "varying vec2 at;\nvoid main() { at = gl_Vertex.xy; gl_Position = gl_Vertex; }\n",
     "varying vec2 at;\nvoid main() {\nvec2 f = at * at * at; gl_FragColor = vec4(dFdx(f) * 4.0 + 0.5, dFdy(f.y) * 4.0 + 0.5, 1.0);\n}\n"},
    {"falling derivatives",
     "varying vec2 at;\nvoid main() { at = gl_Vertex.xy; gl_Position = gl_Vertex; }\n",
     "varying vec2 at;\nvoid main() {\ngl_FragColor = vec4(-dFdx(at.x) * 16.0, -dFdy(at.y) * 16.0, fwidth(-at.x) * 8.0, 1.0);\n}\n"},
    {"transposed",
     "void main() { gl_Position = gl_Vertex; }\n",
     "#version 120\nvoid main() {\nmat3 m = transpose(mat3(0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9)); gl_FragColor = vec4(m[0].y, m[1].z, m[2].x, 1.0);\n}\n"},
    {"transposed four",
     "void main() { gl_Position = gl_Vertex; }\n",
     "#version 120\nvoid main() {\nmat4 m = transpose(mat4(0.04, 0.08, 0.12, 0.16, 0.2, 0.24, 0.28, 0.32, 0.36, 0.4, 0.44, 0.48, 0.52, 0.56, 0.6, 0.64)); gl_FragColor = vec4(m[0].y, m[1].w, m[3].x, m[2].z);\n}\n"},
    {"outer",
     "void main() { gl_Position = gl_Vertex; }\n",
     "#version 120\nvoid main() {\nmat2 m = outerProduct(vec2(0.5, 0.8), vec2(0.4, 0.9)); gl_FragColor = vec4(m[0], m[1].x, 1.0);\n}\n"},
    {"outer three",
     "void main() { gl_Position = gl_Vertex; }\n",
     "#version 120\nvoid main() {\nmat3 m = outerProduct(vec3(0.5, 0.8, 1.0), vec3(0.4, 0.9, 0.3)); gl_FragColor = vec4(m[0].z, m[1].x, m[2].y, 1.0);\n}\n"},
    {"outer columns",
     "void main() { gl_Position = gl_Vertex; }\n",
     "#version 120\nvoid main() {\nvec2 v = outerProduct(vec2(0.5, 0.8), vec2(0.4, 0.9)) * vec2(0.6, 0.3); gl_FragColor = vec4(v, 0.0, 1.0);\n}\n"},
};

struct source {
    const char *name;
    const char *text;
};

static const struct source COMPILED[] = {
    {"fragment derivative",
     "void main() { float a = dFdx(1.0); vec3 b = fwidth(vec3(1.0)) + dFdy(vec3(1.0)); gl_FragColor = vec4(1.0); }"},
    {"integer derivative",
     "#version 120\nvoid main() { float a = dFdx(1); gl_FragColor = vec4(1.0); }"},
    {"matrix derivative",
     "void main() { mat2 a = dFdx(mat2(1.0)); gl_FragColor = vec4(1.0); }"},
    {"two derivatives",
     "void main() { float a = dFdx(1.0, 1.0); gl_FragColor = vec4(1.0); }"},
    {"early transpose",
     "void main() { mat2 a = transpose(mat2(1.0)); gl_FragColor = vec4(1.0); }"},
    {"early outer",
     "void main() { mat2 a = outerProduct(vec2(1.0), vec2(1.0)); gl_FragColor = vec4(1.0); }"},
    {"transposed vector",
     "#version 120\nvoid main() { vec2 a = transpose(vec2(1.0)); gl_FragColor = vec4(1.0); }"},
    {"outer of numbers",
     "#version 120\nvoid main() { float a = outerProduct(1.0, 1.0); gl_FragColor = vec4(1.0); }"},
    {"constant transpose",
     "#version 120\nconst mat2 m = transpose(mat2(1.0, 2.0, 3.0, 4.0));\nvoid main() { gl_FragColor = vec4(m[0], 0.0, 1.0); }"},
};

static const struct source VERTEXED = {"derivative in a vertex shader", "void main() { float a = dFdx(1.0); gl_Position = vec4(a); }"};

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

static void pixel(const char *name, int x, int y) {
    static DWORD seen;
    glReadPixels(x, y, 1, 1, 0x1908, 0x1401, &seen);
    value(name, seen & 0x00FFFFFFu);
}

static void square(void) {
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(7);
    glVertex2f(-0.5f, -0.5f);
    glVertex2f(0.5f, -0.5f);
    glVertex2f(0.5f, 0.5f);
    glVertex2f(-0.5f, 0.5f);
    glEnd();
}

static void compiled(const struct source *source, DWORD kind) {
    DWORD shader = create_shader(kind);
    source_of(shader, 1, &source->text, 0);
    compile_shader(shader);
    shader_is(source->name, shader, COMPILE_STATUS);
    delete_shader(shader);
}

static void seen(void) {
    square();
    value("drawn", 0);
    pixel("lower left", 20, 20);
    pixel("lower right", 21, 20);
    pixel("upper left", 20, 21);
    pixel("upper right", 21, 21);
    pixel("next quad", 23, 22);
    pixel("far", 41, 37);
}

IMPORT void *WINAPI wglGetProcAddress(const char *name);

/* 画面の上下を返さないフレームバッファーでの組の切り方を、高さが偶数と奇数の面で確かめる。 */
static void offscreen(int height) {
    void(WINAPI * generate)(int count, DWORD *names) = (void(WINAPI *)(int, DWORD *))wglGetProcAddress("glGenFramebuffers");
    void(WINAPI * bind)(DWORD target, DWORD name) = (void(WINAPI *)(DWORD, DWORD))wglGetProcAddress("glBindFramebuffer");
    void(WINAPI * attach)(DWORD target, DWORD point, DWORD kind, DWORD name, int level) =
        (void(WINAPI *)(DWORD, DWORD, DWORD, DWORD, int))wglGetProcAddress("glFramebufferTexture2D");
    DWORD frame = 0, texture = 0;
    generate(1, &frame);
    bind(0x8D40, frame);
    glGenTextures(1, &texture);
    glBindTexture(0x0DE1, texture);
    glTexImage2D(0x0DE1, 0, 0x1908, 64, height, 0, 0x1908, 0x1401, NULL);
    attach(0x8D40, 0x8CE0, 0x0DE1, texture, 0);
    value("offscreen", (DWORD)height);
    seen();
    bind(0x8D40, 0);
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
        for (i = 0; i < (int)(sizeof COMPILED / sizeof *COMPILED); i++) {
            compiled(&COMPILED[i], FRAGMENT_SHADER);
        }
        for (i = 0; i < (int)(sizeof DRAWN / sizeof *DRAWN); i++) {
            line(DRAWN[i].name, 1);
            use_program(built(DRAWN[i].vertex, DRAWN[i].fragment));
            seen();
        }
        compiled(&VERTEXED, VERTEX_SHADER);
        for (i = 0; i < 2; i++) {
            use_program(built(DRAWN[i].vertex, DRAWN[i].fragment));
            offscreen(64);
            offscreen(63);
        }
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2deriv: exit\r\n");
    ExitProcess(42);
}
