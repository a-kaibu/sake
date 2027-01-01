/*
 * ドライバーが挙げる画素の形式の一覧と、望みに対して選ぶ番号を確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "gl2program.h"

IMPORT int WINAPI DescribePixelFormat(HDC dc, int number, UINT size, PIXELFORMATDESCRIPTOR *held);

static const BYTE COLORS[] = {16, 24, 32};
static const BYTE DEPTHS[] = {0, 16, 24, 32};
/* 二枚、一枚、ビットマップと GDI、二枚はどちらでも、交換、写し。 */
static const DWORD FLAGS[] = {0x25u, 0x24u, 0x38u, 0x40000025u, 0x225u, 0x425u};
static const BYTE ASKED_COLORS[] = {0, 24, 32};

/* 望み `flags`・型・色・アルファ・累積・奥行き・ステンシルで選ぶ番号を書く。 */
static void asked(HDC dc, DWORD flags, BYTE type, DWORD bits) {
    static PIXELFORMATDESCRIPTOR held;
    int i;
    for (i = 0; i < (int)sizeof held; i++) {
        ((volatile BYTE *)&held)[i] = 0;
    }
    held.size = sizeof held;
    held.version = 1;
    held.flags = flags;
    held.pixel_type = type;
    held.color_bits = (BYTE)(bits >> 24);
    held.alpha_bits = (BYTE)((bits >> 20) & 15);
    held.accum_bits = (BYTE)((bits >> 16) & 15 ? 64 : 0);
    held.depth_bits = (BYTE)(bits >> 8);
    held.stencil_bits = (BYTE)bits;
    line("asked", flags);
    line("type", type);
    line("bits", bits);
    line("chosen", (DWORD)ChoosePixelFormat(dc, &held));
}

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
    for (i = 0; i < 6; i++) {
        for (c = 0; c < 3; c++) {
            for (d = 0; d < 32; d++) {
                DWORD bits = (DWORD)ASKED_COLORS[c] << 24;
                bits |= d & 1 ? 8u << 20 : 0;
                bits |= d & 2 ? 1u << 16 : 0;
                bits |= d & 4 ? 32u << 8 : 0;
                bits |= d & 8 ? 8u : 0;
                bits |= d & 16 ? 16u << 8 : 0;
                if ((d & 20) != 20) {
                    asked(dc, FLAGS[i], 0, bits);
                }
            }
        }
        asked(dc, FLAGS[i], 1, 8u << 24);
        asked(dc, FLAGS[i], 0, 16u << 24);
        asked(dc, FLAGS[i], 0, 64u << 24);
    }
    put("gl2formats: exit\r\n");
    ExitProcess(42);
}
