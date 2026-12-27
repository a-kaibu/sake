/*
 * GLSL の型の合わせ方と、書けない所の、コンパイルの成否を確かめる。Windows の互換パックで測る。ログの文面は実装が決めるので
 * 書き出さない。どれも画素シェーダーで、版の行の無いものは 1.10 になる。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

static const struct {
    const char *name;
    const char *source;
} CASES[] = {
    {"int times float 110",
     "void main() { float a = 2.0 * 1; gl_FragColor = vec4(1.0); }"},
    {"int times float 120",
     "#version 120\nvoid main() { float a = 2.0 * 1; gl_FragColor = vec4(1.0); }"},
    {"vector truncation",
     "void main() { vec2 a = vec4(1.0); gl_FragColor = vec4(1.0); }"},
    {"vector extension",
     "void main() { vec4 a = vec2(1.0); gl_FragColor = vec4(1.0); }"},
    {"scalar to vector",
     "void main() { vec4 a = 1.0; gl_FragColor = vec4(1.0); }"},
    {"vector plus scalar",
     "void main() { vec4 a = vec4(1.0) + 1.0; gl_FragColor = vec4(1.0); }"},
    {"vec3 plus vec4",
     "void main() { vec4 a = vec4(1.0) + vec3(1.0); gl_FragColor = vec4(1.0); }"},
    {"too few",
     "void main() { vec4 a = vec4(1.0, 2.0); gl_FragColor = vec4(1.0); }"},
    {"swizzle mixed sets",
     "void main() { vec2 a = vec4(1.0).xg; gl_FragColor = vec4(1.0); }"},
    {"swizzle past",
     "void main() { float a = vec2(1.0).z; gl_FragColor = vec4(1.0); }"},
    {"swizzle write twice",
     "void main() { vec4 a = vec4(1.0); a.xx = vec2(1.0); gl_FragColor = vec4(1.0); }"},
    {"scalar swizzle",
     "void main() { float b = 1.0; float a = b.x; gl_FragColor = vec4(1.0); }"},
    {"write uniform",
     "uniform float u;\nvoid main() { u = 1.0; gl_FragColor = vec4(1.0); }"},
    {"write varying in fragment",
     "varying float v;\nvoid main() { v = 1.0; gl_FragColor = vec4(1.0); }"},
    {"attribute in fragment",
     "attribute vec4 a;\nvoid main() {  gl_FragColor = vec4(1.0); }"},
    {"reserved gl prefix",
     "void main() { float gl_mine = 1.0; gl_FragColor = vec4(1.0); }"},
    {"reserved word",
     "void main() { float class = 1.0; gl_FragColor = vec4(1.0); }"},
};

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
        for (i = 0; i < (int)(sizeof CASES / sizeof *CASES); i++) {
            DWORD shader = create_shader(FRAGMENT_SHADER);
            source_of(shader, 1, &CASES[i].source, 0);
            compile_shader(shader);
            shader_is(CASES[i].name, shader, COMPILE_STATUS);
            delete_shader(shader);
        }
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2types: exit\r\n");
    ExitProcess(42);
}
