/*
 * 組み込み関数。値だけから答えの決まる関数が描く色と、引数の型の合わない呼び出しのコンパイルの成否を確かめる。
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
    {"signs",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\ngl_FragColor = vec4(abs(-0.2), sign(-3.0) * -0.4, floor(1.5) * 0.6, 1.0);\n}\n"},
    {"rounding",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\ngl_FragColor = vec4(ceil(0.2) * 0.8, fract(-0.8), mod(-1.6, 1.0), 1.0);\n}\n"},
    {"limits",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\ngl_FragColor = vec4(min(0.6, 0.2), max(0.6, 0.2), clamp(0.9, 0.0, 0.8), 1.0);\n}\n"},
    {"steps",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\ngl_FragColor = vec4(mix(0.2, 0.6, 0.5), step(0.5, 0.6) * 0.8, smoothstep(0.0, 2.0, 1.0) * 0.4, 1.0);\n}\n"},
    {"spread",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\nvec3 a = mix(vec3(0.2), vec3(0.6), vec3(0.0, 0.5, 1.0)); vec3 b = step(0.5, a) + clamp(a, 0.0, 1.0) * smoothstep(0.0, 1.0, vec3(0.0)); vec3 c = max(min(a, 0.4), 0.2); gl_FragColor = vec4(a.y, b.z, c.z, 1.0);\n}\n"},
    {"lengths",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\ngl_FragColor = vec4(length(vec2(0.48, 0.64)), distance(vec2(0.1, 0.1), vec2(0.1, 0.7)), dot(vec3(0.2, 0.4, 0.6), vec3(1.0, 0.5, 0.0)), 1.0);\n}\n"},
    {"directions",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\nvec2 a = normalize(vec2(3.0, 4.0)); vec3 b = cross(vec3(1.0, 0.0, 0.0), vec3(0.0, 1.0, 0.0)); gl_FragColor = vec4(a, b.z * 0.2, 1.0);\n}\n"},
    {"bounces",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\nvec2 a = reflect(vec2(0.6, -0.8), vec2(0.0, 1.0)); vec2 b = faceforward(vec2(0.4, 0.0), vec2(1.0, 0.0), vec2(1.0, 0.0)); gl_FragColor = vec4(a, -b.x, 1.0);\n}\n"},
    {"bent",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\nvec2 a = refract(vec2(0.0, -1.0), vec2(0.0, 1.0), 0.5); mat2 m = matrixCompMult(mat2(0.4, 1.0, 0.0, 0.0), mat2(0.5, 0.6, 0.0, 0.0)); vec2 b = m * vec2(1.0, 0.0); gl_FragColor = vec4(-a.y, b, 1.0);\n}\n"},
    {"powers",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\ngl_FragColor = vec4(sqrt(0.16), inversesqrt(25.0), exp2(log2(0.6)), 1.0);\n}\n"},
    {"angles",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\ngl_FragColor = vec4(exp(log(0.8)), degrees(radians(36.0)) / 180.0, atan(1.0, 1.0) / 0.7853982 * 0.6, 1.0);\n}\n"},
    {"arcs",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\ngl_FragColor = vec4(asin(1.0) / 1.5707964 * 0.4, acos(-1.0) / 3.1415927 * 0.8, atan(1.0) / 0.7853982 * 0.2, 1.0);\n}\n"},
    {"powered",
     "void main() { gl_Position = gl_Vertex; }\n",
     "void main() {\nvec3 a = pow(vec3(0.5, 0.2, 0.8), vec3(2.0, 1.0, 1.0)); gl_FragColor = vec4(a, 1.0);\n}\n"},
    {"integers",
     "void main() { gl_Position = gl_Vertex; }\n",
     "#version 120\nvoid main() {\ngl_FragColor = vec4(abs(-1) * 0.2, max(1, 0) * 0.4, clamp(2, 0, 1) * 0.6, 1.0);\n}\n"},
};

struct source {
    const char *name;
    const char *text;
};

static const struct source COMPILED[] = {
    {"integer argument",
     "void main() { float a = abs(1); gl_FragColor = vec4(1.0); }"},
    {"integer argument 120",
     "#version 120\nvoid main() { float a = abs(1); gl_FragColor = vec4(1.0); }"},
    {"vector limit",
     "void main() { vec2 a = min(vec2(1.0), 1.0); gl_FragColor = vec4(1.0); }"},
    {"limit first",
     "void main() { vec2 a = min(1.0, vec2(1.0)); gl_FragColor = vec4(1.0); }"},
    {"mixed limits",
     "void main() { vec3 a = clamp(vec3(1.0), 0.0, vec3(1.0)); gl_FragColor = vec4(1.0); }"},
    {"length of a matrix",
     "void main() { float a = length(mat2(1.0)); gl_FragColor = vec4(1.0); }"},
    {"flat cross",
     "void main() { vec2 a = cross(vec2(1.0), vec2(1.0)); gl_FragColor = vec4(1.0); }"},
    {"weights apart",
     "void main() { vec2 a = mix(vec2(1.0), vec2(1.0), vec3(1.0)); gl_FragColor = vec4(1.0); }"},
    {"angle pairs",
     "void main() { vec2 a = atan(vec2(1.0), vec2(1.0)); gl_FragColor = vec4(1.0); }"},
    {"edge after",
     "void main() { vec2 a = step(vec2(1.0), 1.0); gl_FragColor = vec4(1.0); }"},
    {"dot of numbers",
     "void main() { float a = dot(1.0, 1.0); gl_FragColor = vec4(1.0); }"},
    {"unit number",
     "void main() { float a = normalize(2.0); gl_FragColor = vec4(1.0); }"},
    {"divisor vector",
     "void main() { float a = mod(1.0, vec2(1.0)); gl_FragColor = vec4(1.0); }"},
    {"one exponent",
     "void main() { vec2 a = pow(vec2(1.0), 2.0); gl_FragColor = vec4(1.0); }"},
    {"too many",
     "void main() { float a = abs(1.0, 2.0); gl_FragColor = vec4(1.0); }"},
    {"compared sizes",
     "void main() { mat2 a = matrixCompMult(mat2(1.0), mat3(1.0)); gl_FragColor = vec4(1.0); }"},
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
            compiled(&COMPILED[i]);
        }
        for (i = 0; i < (int)(sizeof DRAWN / sizeof *DRAWN); i++) {
            line(DRAWN[i].name, 1);
            use_program(built(DRAWN[i].vertex, DRAWN[i].fragment));
            seen();
        }
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2builtin: exit\r\n");
    ExitProcess(42);
}
