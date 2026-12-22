/*
 * SystemParametersInfoA(SPI_GETANIMATION) の uiParam と cbSize の組を確かめるゲスト (user32)。体験版 c02c の Inno Setup の
 * 子 trial.tmp (Delphi の VCL) は uiParam 0 と cbSize 8 の ANIMATIONINFO で呼ぶ (プロセスで最初の SystemParametersInfoA。その前に
 * GetSystemMetrics(SM_CXSCREEN) を呼んでいる。同じく先に呼んで、一度だけの準備を済ませる)。
 *
 * 最初の行はその呼び方。続けて uiParam と cbSize の他の組と NULL の出力先で呼ぶ。各行の前に最後のエラーを 1234 にし、
 * 0xEE で埋めた出力先 (先頭の 4 バイトは cbSize) の、答え、最後のエラー、書き換わった最後のバイトまでの 4 バイトずつを書く
 * (書き方は guest/spi.c と同じ。ただし TRUE のときの iMinAnimate は PC の設定で違うので、書いたかだけ)。
 */
#include "out.h"

IMPORT BOOL WINAPI SystemParametersInfoA(unsigned action, unsigned param, void *out, unsigned flags);
IMPORT int WINAPI GetSystemMetrics(int index);

#define MARK 1234u
#define SIZE 64
#define ANIMATION 0x48u

static unsigned char buffer[SIZE];

static void call(const char *name, unsigned param, DWORD size_field, int with_buffer) {
    int i;
    int last = -1;
    BOOL got;
    for (i = 0; i < SIZE; i++) {
        buffer[i] = 0xEE;
    }
    buffer[0] = (unsigned char)size_field;
    buffer[1] = (unsigned char)(size_field >> 8);
    buffer[2] = (unsigned char)(size_field >> 16);
    buffer[3] = (unsigned char)(size_field >> 24);
    SetLastError(MARK);
    got = SystemParametersInfoA(ANIMATION, param, with_buffer ? buffer : NULL, 0);
    put(name);
    put("=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(GetLastError());
    for (i = 0; i < SIZE; i++) {
        if (buffer[i] != 0xEE) {
            last = i;
        }
    }
    put(" words:");
    for (i = 0; i <= last; i += 4) {
        DWORD word = (DWORD)buffer[i] | (DWORD)buffer[i + 1] << 8 | (DWORD)buffer[i + 2] << 16 | (DWORD)buffer[i + 3] << 24;
        put(" ");
        if (got && i == 4) {
            /* 成功したときの iMinAnimate は PC の設定 (視覚効果) で違うので、書いたかだけを書く。 */
            put(word != 0xEEEEEEEEu ? "written" : "kept");
        } else {
            put_hex(word);
        }
    }
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("spianim: start\r\n");
    GetSystemMetrics(0);
    call("vcl.0.8", 0, 8, 1);
    call("again.0.8", 0, 8, 1);
    call("sized.8.8", 8, 8, 1);
    call("param.4.8", 4, 8, 1);
    call("param.16.8", 16, 8, 1);
    call("param.1.8", 1, 8, 1);
    call("size.8.0", 8, 0, 1);
    call("size.8.4", 8, 4, 1);
    call("size.8.16", 8, 16, 1);
    call("size.0.0", 0, 0, 1);
    call("size.0.16", 0, 16, 1);
    call("null.0", 0, 8, 0);
    call("null.8", 8, 8, 0);
    put("spianim: exit\r\n");
    ExitProcess(42);
}
