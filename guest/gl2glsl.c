/*
 * GLSL の前処理・型・修飾子の、どの書き方がコンパイルできるか。Windows の互換パックで測る。書き出すのは成否だけで、ログの文面は
 * 実装が決めるので書き出さない。どれも画素シェーダーで、前置きの無いものは 1.10 になる。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"
#include "gl2glsl.h"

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
    put("gl2glsl: exit\r\n");
    ExitProcess(42);
}
