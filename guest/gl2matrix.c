/*
 * 行列の型。組み立て、行列とベクトルの積の向き、成分ごとの演算、段の間と一様変数の行列が描く色と位置と、
 * 型の合わないもののコンパイルの成否を確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

#define UNIFORMS(f)                                                                                                        \
    f(location_of, "glGetUniformLocation", int, (DWORD program, const char *name))                                         \
    f(matrix2, "glUniformMatrix2fv", void, (int location, int count, BYTE transpose, const float *values))                 \
    f(matrix3, "glUniformMatrix3fv", void, (int location, int count, BYTE transpose, const float *values))

UNIFORMS(DECLARE)

#define FIND_ONE(pointer, name, result, arguments)                    \
    pointer = (result(WINAPI *) arguments)wglGetProcAddress(name);    \
    line(name, pointer != NULL);                                      \
    all = all && pointer != NULL;

static int found(void) {
    int all = 1;
    UNIFORMS(FIND_ONE)
    return all;
}

struct pair {
    const char *name;
    const char *vertex;
    const char *fragment;
};

static const struct pair DRAWN[] = {
    {"columns",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\nmat2 m = mat2(0.2, 0.4, 0.6, 0.8); vec2 v = m * vec2(1.0, 0.0); vec2 w = vec2(1.0, 0.0) * m; gl_FragColor = vec4(v, w.y, 1.0);\n}\n"},
    {"parts",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\nmat3 m = mat3(vec3(0.0, 0.2, 0.4), vec2(0.6, 0.8), vec4(1.0, 0.0, 0.2, 0.4)); gl_FragColor = vec4(m * vec3(0.0, 1.0, 0.0), 1.0);\n}\n"},
    {"diagonal",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\nmat4 m = mat4(0.2); gl_FragColor = m * vec4(1.0, 2.0, 3.0, 5.0);\n}\n"},
    {"products",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\nmat2 a = mat2(0.0, 1.0, 1.0, 0.0); mat2 b = mat2(0.2, 0.4, 0.6, 0.8); mat2 c = a * b; vec2 first = c * vec2(1.0, 0.0); vec2 second = b * a * vec2(1.0, 0.0); gl_FragColor = vec4(first, second.y, 1.0);\n}\n"},
    {"components",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\nmat2 a = mat2(0.1, 0.2, 0.3, 0.4) * 2.0; mat2 b = mat2(0.4, 0.8, 0.6, 0.6) / mat2(2.0, 1.0, 1.0, 1.0); mat2 c = -(a - b); vec2 first = a * vec2(1.0, 0.0); vec2 second = b * vec2(1.0, 0.0); vec2 third = c * vec2(0.0, 1.0); gl_FragColor = vec4(first.y, second.y, second.x + third.x, 1.0);\n}\n"},
    {"from matrix",
     "void main() { gl_Position = gl_Vertex; }\n",
     "#version 120\nvoid main() {\nmat3 m = mat3(mat4(0.4)); mat4 n = mat4(mat2(0.2, 0.4, 0.6, 0.8)); vec3 first = m * vec3(1.0, 0.0, 0.0); vec4 second = n * vec4(0.0, 1.0, 0.0, 0.0); vec4 third = n * vec4(0.0, 0.0, 1.0, 0.0); gl_FragColor = vec4(first.x, second.y, third.z, 1.0);\n}\n"},
    {"between",
     "varying mat3 m;\nvarying float after;\nvoid main() { gl_Position = gl_Vertex; m = mat3(0.2, 0.4, 0.6, 0.8, 1.0, 0.0, 0.2, 0.4, 0.6); after = 0.8; }\n",
     "varying mat3 m;\nvarying float after;\nvoid main() {\nvec3 a = m * vec3(1.0, 0.0, 0.0); vec3 b = m * vec3(0.0, 1.0, 0.0); gl_FragColor = vec4(a.y, b.x, after, 1.0);\n}\n"},
};

struct source {
    const char *name;
    const char *text;
};

static const struct source COMPILED[] = {
    {"plus a vector",
     "void main() { vec2 a = mat2(1.0) + vec2(1.0); gl_FragColor = vec4(1.0); }"},
    {"sizes apart",
     "void main() { mat3 a = mat3(1.0) * mat2(1.0); gl_FragColor = vec4(1.0); }"},
    {"vector sizes apart",
     "void main() { vec3 a = vec2(1.0) * mat3(1.0); gl_FragColor = vec4(1.0); }"},
    {"too few",
     "void main() { mat2 a = mat2(1.0, 2.0, 3.0); gl_FragColor = vec4(1.0); }"},
    {"matrix and more",
     "#version 120\nvoid main() { mat2 a = mat2(mat2(1.0), 1.0); gl_FragColor = vec4(1.0); }"},
    {"from an integer",
     "void main() { mat2 a = mat2(1); gl_FragColor = vec4(1.0); }"},
    {"assigned apart",
     "void main() { float a = mat2(1.0); gl_FragColor = vec4(1.0); }"},
};

static const float FIRST[4] = {0.2f, 0.4f, 0.6f, 0.8f};
static const float SECOND[9] = {0.0f, 0.2f, 0.4f, 0.6f, 0.8f, 1.0f, 0.0f, 0.2f, 0.4f};
/* 列の順の、右へ 0.5 の平行移動。 */
static const float ACROSS[9] = {1.0f, 0.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.5f, 0.0f, 1.0f};
static const float STILL[9] = {1.0f, 0.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f, 0.0f, 1.0f};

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

static void compiled(const struct source *source) {
    DWORD shader = create_shader(FRAGMENT_SHADER);
    source_of(shader, 1, &source->text, 0);
    compile_shader(shader);
    shader_is(source->name, shader, COMPILE_STATUS);
    delete_shader(shader);
}

static void seen(void) {
    square();
    value("drawn", 0);
    pixel("center", 32, 32);
    pixel("inside", 17, 17);
    pixel("moved", 47, 32);
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    DWORD program;
    int two;
    int three;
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
        glViewport(0, 0, 64, 64);
        for (i = 0; i < (int)(sizeof COMPILED / sizeof *COMPILED); i++) {
            compiled(&COMPILED[i]);
        }
        for (i = 0; i < (int)(sizeof DRAWN / sizeof *DRAWN); i++) {
            line(DRAWN[i].name, 1);
            use_program(built(DRAWN[i].vertex, DRAWN[i].fragment));
            seen();
        }
        program = built("void main() { gl_Position = gl_Vertex; }\n", "uniform mat2 two;\nuniform mat3 three;\nvoid main() { vec2 a = two * vec2(1.0, 0.0); vec3 b = three * vec3(0.0, 1.0, 0.0); gl_FragColor = vec4(a, b.z, 1.0); }\n");
        two = location_of(program, "two");
        three = location_of(program, "three");
        value("two", two != -1);
        value("three", three != -1);
        use_program(program);
        matrix2(two, 1, 0, FIRST);
        value("two set", 0);
        matrix3(three, 1, 0, SECOND);
        value("three set", 0);
        seen();
        matrix3(two, 1, 0, SECOND);
        value("three into two", 0);
        matrix2(three, 1, 0, FIRST);
        value("two into three", 0);
        matrix2(two, 2, 0, FIRST);
        value("two matrices", 0);
        matrix2(two, -1, 0, FIRST);
        value("negative count", 0);
        matrix3(-1, 1, 0, SECOND);
        value("at -1", 0);
        seen();
        matrix2(two, 1, 1, FIRST);
        value("two by rows", 0);
        matrix3(three, 1, 1, SECOND);
        value("three by rows", 0);
        seen();
        program = built("uniform mat3 three;\nvoid main() { vec3 at = three * vec3(gl_Vertex.x, gl_Vertex.y, 1.0); gl_Position = vec4(at.x, at.y, 0.0, 1.0); }\n", "void main() {\ngl_FragColor = vec4(0.0, 1.0, 0.0, 1.0);\n}\n");
        three = location_of(program, "three");
        use_program(program);
        matrix3(three, 1, 0, ACROSS);
        value("across", 0);
        seen();
        matrix3(three, 1, 0, STILL);
        seen();
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2matrix: exit\r\n");
    ExitProcess(42);
}
