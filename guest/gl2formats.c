/*
 * ドライバーが挙げる画素の形式の一覧と、望みに対して選ぶ番号を確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "gl2program.h"

IMPORT int WINAPI DescribePixelFormat(HDC dc, int number, UINT size, PIXELFORMATDESCRIPTOR *held);

static const BYTE COLORS[] = {16, 24, 32};
static const BYTE DEPTHS[] = {0, 16, 24, 32};

void entry(void) {
    static PIXELFORMATDESCRIPTOR held;
    HDC dc;
    int count;
    int i;
    int c;
    int d;
    int s;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    gl_class("gl2", 0x20u);
    dc = GetDC(gl_window("gl2"));
    count = DescribePixelFormat(dc, 1, 0, 0);
    line("formats", (DWORD)count);
    for (i = 1; i <= count; i++) {
        line("format", (DWORD)DescribePixelFormat(dc, i, sizeof held, &held));
        dump("f", (const BYTE *)&held + 4, sizeof held - 4, 1);
    }
    for (c = 0; c < 3; c++) {
        for (d = 0; d < 4; d++) {
            for (s = 0; s <= 8; s += 8) {
                for (i = 0; i < (int)sizeof held; i++) {
                    ((volatile BYTE *)&held)[i] = 0;
                }
                held.size = sizeof held;
                held.version = 1;
                held.flags = PFD_SUPPORT_OPENGL | PFD_DRAW_TO_WINDOW | PFD_DOUBLEBUFFER;
                held.color_bits = COLORS[c];
                held.depth_bits = DEPTHS[d];
                held.stencil_bits = (BYTE)s;
                line("want", ((DWORD)COLORS[c] << 16) | ((DWORD)DEPTHS[d] << 8) | (DWORD)s);
                line("chosen", (DWORD)ChoosePixelFormat(dc, &held));
            }
        }
    }
    put("gl2formats: exit\r\n");
    ExitProcess(42);
}
