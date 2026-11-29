/*
 * waveOut のエラーの文の縦断シナリオ (winmm の waveOutGetErrorTextA):
 *
 * - MMSYSERR_* (0 から 21) と WAVERR_* (32 から 35) と、定義の無い番号の、返す値と書く文。
 * - 文より短いバッファは切り詰めて 0 で終える。大きさ 0 と NULL のバッファ。
 *
 * SDL 1.2 は waveOutOpen などが失敗すると、この文を SDL_SetError に渡す。
 */
#include "out.h"
#include "winmm.h"

IMPORT MMRESULT WINAPI waveOutGetErrorTextA(MMRESULT error, char *text, UINT size);

static char text[300];

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void fill(void) {
    UINT i;
    for (i = 0; i < sizeof(text); i++) {
        text[i] = 'Z';
    }
}

/* 返す値と、書いた文 (0 の前まで)、0 の後のバイトが変わっていないか。 */
static void show(const char *name, MMRESULT error, UINT size) {
    MMRESULT result;
    UINT n;
    fill();
    result = waveOutGetErrorTextA(error, text, size);
    put_value(name, error);
    put_value(" size", size);
    put_value(" result", result);
    for (n = 0; n < sizeof(text) && text[n] != 0 && text[n] != 'Z'; n++) {
    }
    put_value(" length", n);
    put_value(" ended", n < sizeof(text) && text[n] == 0);
    put_value(" after", n + 1 < sizeof(text) ? (DWORD)(unsigned char)text[n + 1] : 0);
    put(" text=");
    if (n < sizeof(text)) {
        text[n] = 0;
    }
    put(text);
    put("\r\n");
}

void entry(void) {
    MMRESULT error;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wavetext: start\r\n");
    for (error = 0; error <= 22; error++) {
        show("error", error, 256);
    }
    for (error = 32; error <= 36; error++) {
        show("error", error, 256);
    }
    show("error", 64, 256);
    show("error", 0xFFFFFFFFu, 256);
    show("short", 2, 10);
    show("one", 2, 1);
    show("zero", 2, 0);
    fill();
    line("null", waveOutGetErrorTextA(2, NULL, 10));
    line("null.zero", waveOutGetErrorTextA(2, NULL, 0));
    put("wavetext: done\r\n");
    ExitProcess(42);
}
