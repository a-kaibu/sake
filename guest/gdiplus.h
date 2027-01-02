/* GDI+ (gdiplus.dll の平らな API) を測るゲストが使う宣言と、まとめて書き出す出力。SDK のヘッダには依存しない。
 *
 * REAL の引数は DWORD のビット列で渡す (x86 の stdcall では同じ並び)。浮動小数点の命令を通さないので、NaN も非正規化数も
 * 決めたビットのまま渡り、`_fltused` も要らない。 */
#ifndef SAKE_GUEST_GDIPLUS_H
#define SAKE_GUEST_GDIPLUS_H

#include "out.h"

typedef DWORD REAL;
typedef void *GPOBJ;

typedef struct {
    DWORD version;
    LPVOID callback;
    BOOL suppress_thread;
    BOOL suppress_codecs;
} STARTUPINPUT;

IMPORT DWORD WINAPI GdiplusStartup(__UINTPTR_TYPE__ *token, const STARTUPINPUT *input, void *output);
IMPORT void WINAPI GdiplusShutdown(__UINTPTR_TYPE__ token);

#define MARK 1234u
#define ONE 0x3f800000u
#define UNSET 0xccccccccu

/* 出力の溜め。一字ごとに WriteFile を呼ぶと、何万もの値を書くゲストが遅くなる。 */
static char gp_buffer[4096];
static DWORD gp_used;

static void gp_flush(void) {
    DWORD written = 0;
    if (gp_used != 0) {
        WriteFile(out, gp_buffer, gp_used, &written, NULL);
        gp_used = 0;
    }
}

static void say(const char *text) {
    while (*text != 0) {
        if (gp_used == sizeof gp_buffer) {
            gp_flush();
        }
        gp_buffer[gp_used++] = *text++;
    }
}

/* 8 桁の 16 進。 */
static void say_hex(DWORD value) {
    char digits[9];
    int i;
    for (i = 0; i < 8; i++) {
        DWORD nibble = (value >> (28 - 4 * i)) & 0xFu;
        digits[i] = (char)(nibble < 10 ? '0' + nibble : 'a' + (nibble - 10));
    }
    digits[8] = 0;
    say(digits);
}

static void say_dec(DWORD value) {
    char digits[11];
    int at = 10;
    digits[10] = 0;
    do {
        at--;
        digits[at] = (char)('0' + value % 10u);
        value /= 10u;
    } while (value != 0);
    say(digits + at);
}

/* 状態の番号と、変わっていれば最後のエラー。呼ぶ前に SetLastError(MARK) をする。 */
static void say_status(DWORD status) {
    DWORD error = GetLastError();
    say_dec(status);
    if (error != MARK) {
        say("!");
        say_hex(error);
    }
    SetLastError(MARK);
}

static inline void say_words(const DWORD *words, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        say(" ");
        say_hex(words[i]);
    }
}

static void end_line(void) {
    say("\r\n");
}

/* `<名前>=<状態>`。 */
static inline void refused(const char *name, DWORD status) {
    say(name);
    say("=");
    say_status(status);
    end_line();
}

/* 種から決まる疑似乱数 (線形合同法の上位)。 */
static DWORD gp_seed = 1;
static inline DWORD next_random(void) {
    gp_seed = gp_seed * 1103515245u + 12345u;
    return gp_seed >> 16;
}

/* 指数を [low, high] に収めた、符号と仮数が疑似乱数の REAL。 */
static inline REAL random_real(DWORD low, DWORD high) {
    DWORD mantissa = ((next_random() & 0x7fu) << 16) | (next_random() & 0xffffu);
    DWORD exponent = low + next_random() % (high - low + 1u);
    return ((next_random() & 1u) << 31) | (exponent << 23) | mantissa;
}

static __UINTPTR_TYPE__ gp_start(void) {
    STARTUPINPUT input = {1, NULL, FALSE, FALSE};
    __UINTPTR_TYPE__ token = 0;
    GdiplusStartup(&token, &input, NULL);
    SetLastError(MARK);
    return token;
}

#endif
