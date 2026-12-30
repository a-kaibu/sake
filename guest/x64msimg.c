/* x64 の msimg32 の三つと gdi32 の同じ関数。始めに DC の無い呼び出しを六つ書き、続けて 32 ビットと同じ描画 (guest/msimg.c) を通す。 */
#define entry drawings
#include "msimg.c"
#undef entry

static void refused(const char *name, BOOL answer) {
    DWORD error = GetLastError();
    line(name, (DWORD)answer);
    line(" error", error);
}

void entry(void) {
    BOOL answer;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(1234);
    answer = AlphaBlend(0, 0, 0, 1, 1, 0, 0, 0, 1, 1, 0x00FF0000u);
    refused("alpha", answer);
    SetLastError(1234);
    answer = TransparentBlt(0, 0, 0, 1, 1, 0, 0, 0, 1, 1, 0);
    refused("transparent", answer);
    SetLastError(1234);
    answer = GradientFill(0, 0, 0, 0, 0, 0);
    refused("gradient", answer);
    SetLastError(1234);
    answer = GdiAlphaBlend(0, 0, 0, 1, 1, 0, 0, 0, 1, 1, 0x00FF0000u);
    refused("gdi-alpha", answer);
    SetLastError(1234);
    answer = GdiTransparentBlt(0, 0, 0, 1, 1, 0, 0, 0, 1, 1, 0);
    refused("gdi-transparent", answer);
    SetLastError(1234);
    answer = GdiGradientFill(0, 0, 0, 0, 0, 0);
    refused("gdi-gradient", answer);
    drawings();
}
