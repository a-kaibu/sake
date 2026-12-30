/* mciGetErrorStringW と waveOutGetErrorTextW の文と、短い入れ物 (32 ビットと x64)。 */
#include "out.h"

typedef unsigned int UINT;

IMPORT BOOL WINAPI mciGetErrorStringW(DWORD error, unsigned short *text, UINT size);
IMPORT UINT WINAPI waveOutGetErrorTextW(UINT error, unsigned short *text, UINT size);
IMPORT UINT WINAPI waveOutGetErrorTextA(UINT error, char *text, UINT size);

#define MARK 1234u

static unsigned short wide[300];
static char narrow[300];

/* 文の読み込みは初めての成功で最後のエラーを 0 にするので、呼ぶ順に意味がある。 */
static void ansi(const char *name, UINT error) {
    UINT result;
    SetLastError(MARK);
    result = waveOutGetErrorTextA(error, narrow, 300);
    put(name);
    put("=");
    put_hex(result);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void ask(const char *name, DWORD error, UINT size) {
    DWORD i;
    BOOL result;
    for (i = 0; i < 300; i++) {
        wide[i] = 0xCCCC;
    }
    SetLastError(MARK);
    result = mciGetErrorStringW(error, wide, size);
    put(name);
    put("=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(GetLastError());
    for (i = 0; i < 300 && wide[i] != 0 && wide[i] != 0xCCCC; i++) {
    }
    put(" length=");
    put_hex(i);
    put(" first=");
    put_hex(wide[0]);
    put("\r\n");
}

static void wave(const char *name, UINT error, UINT size) {
    DWORD i;
    UINT result;
    for (i = 0; i < 300; i++) {
        wide[i] = 0xCCCC;
    }
    SetLastError(MARK);
    result = waveOutGetErrorTextW(error, wide, size);
    put(name);
    put("=");
    put_hex(result);
    put(" error=");
    put_hex(GetLastError());
    for (i = 0; i < 300 && wide[i] != 0 && wide[i] != 0xCCCC; i++) {
    }
    put(" length=");
    put_hex(i);
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mcierrorw: start\r\n");
    ask("wide", 0x107, 300);
    ask("wide.none", 1, 300);
    ask("wide.short", 0x107, 5);
    ansi("ansi.first", 5);
    ansi("ansi.again", 5);
    wave("wave", 5, 300);
    wave("wave.none", 100, 300);
    wave("wave.short", 5, 5);
    wave("wave.zero", 5, 0);
    put("mcierrorw: end\r\n");
    ExitProcess(42);
}
