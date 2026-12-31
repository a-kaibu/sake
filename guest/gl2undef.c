/*
 * 初めの値を書かない変数を使う式の画素を、形ごとに確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

static const char *const PLACED = "void main() { gl_Position = vec4(gl_Vertex.xy, 0.0, 1.0); }\n";

/* 名前と、初めの文と、色の式。 */
static const char *const SHAPES[][2] = {
    {"control", "uniform float first;\nvoid main() { float none = 0.5; gl_FragColor = vec4(first, none, first + none, 1.0); }\n"},
    {"alone", "uniform float first;\nvoid main() { float none; gl_FragColor = vec4(none, first, 0.5, 1.0); }\n"},
    {"added", "uniform float first;\nvoid main() { float none; gl_FragColor = vec4(first + none, first, none + 0.5, 1.0); }\n"},
    {"scaled", "uniform float first;\nvoid main() { float none; gl_FragColor = vec4(none * 0.0 + 0.5, first * none + 0.25, none * 2.0 + first, 1.0); }\n"},
    {"chosen", "uniform float first;\nvoid main() { float none; gl_FragColor = vec4(max(none, first), min(none, first), mix(none, first, 0.5), 1.0); }\n"},
    {"picked", "uniform float first;\nvoid main() { float none; gl_FragColor = vec4(first > 0.25 ? none : 0.5, first > 0.25 ? 0.5 : none, none > 0.0 ? 0.25 : 0.75, 1.0); }\n"},
    {"parts", "uniform float first;\nvoid main() { vec3 none; none.x = first; gl_FragColor = vec4(none.x, none.y + 0.5, none.x + none.z, 1.0); }\n"},
    {"branched", "uniform float first;\nvoid main() { float none; if (first > 0.25) { none = 0.5; } gl_FragColor = vec4(none, none + first, first, 1.0); }\n"},
    {"skipped", "uniform float first;\nvoid main() { float none; if (first > 0.5) { none = 0.5; } gl_FragColor = vec4(none, none + first, first, 1.0); }\n"},
    {"summed", "uniform float first;\nvoid main() { float none; for (int i = 0; i < 3; i++) { none += first; } gl_FragColor = vec4(none, none + 0.25, first, 1.0); }\n"},
    {"dotted", "uniform float first;\nvoid main() { vec3 none; none.x = first; gl_FragColor = vec4(dot(none, vec3(1.0)), length(none), 0.5, 1.0); }\n"},
    {"whole", "uniform float first;\nvoid main() { int count; bool flag; gl_FragColor = vec4(float(count) + 0.25, flag ? 0.25 : 0.75, first, 1.0); }\n"},
};

/* 名前、戻り値、引数。 */
#define UNIFORMS(f)                                                                  \
    f(location_of, "glGetUniformLocation", int, (DWORD program, const char *name))   \
    f(uniform1f, "glUniform1f", void, (int location, float x))                       \
    f(uniform1i, "glUniform1i", void, (int location, int x))                         \
    f(active, "glActiveTexture", void, (DWORD unit))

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

static void seen(const char *name) {
    static DWORD got;
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(7);
    glVertex2f(-1.0f, -1.0f);
    glVertex2f(1.0f, -1.0f);
    glVertex2f(1.0f, 1.0f);
    glVertex2f(-1.0f, 1.0f);
    glEnd();
    glReadPixels(32, 32, 1, 1, 0x1908, 0x1401, &got);
    value(name, got);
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
        for (i = 0; i < (int)(sizeof SHAPES / sizeof SHAPES[0]); i++) {
            program = built(PLACED, SHAPES[i][1]);
            use_program(program);
            uniform1f(location_of(program, "first"), 0.375f);
            seen(SHAPES[i][0]);
        }
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2undef: exit\r\n");
    ExitProcess(42);
}
