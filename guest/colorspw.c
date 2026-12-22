/*
 * プロセスで最初に色空間の W の関数を使うシナリオ (gdi32 の CreateColorSpaceW・GetLogColorSpaceW)。
 *
 * 最初の sRGB の色空間の名前を答えるときだけ変わる最後のエラーが、作る方と読む方と A と W のどれで付くかを分ける
 * (A で標準の色空間を読む方が先のときは guest/colorsp.c)。
 */
#include "answer.h"
#include "paint.h"

#define HEAD 17
#define LENGTH_A (HEAD * 4 + 260)
#define LENGTH_W (HEAD * 4 + 520)

IMPORT HANDLE WINAPI CreateColorSpaceW(const void *space);
IMPORT BOOL WINAPI GetLogColorSpaceA(HANDLE space, void *out, DWORD size);
IMPORT BOOL WINAPI GetLogColorSpaceW(HANDLE space, void *out, DWORD size);

static DWORD space[LENGTH_W / 4];
static DWORD got[LENGTH_W / 4];

void entry(void) {
    HANDLE plain;
    HANDLE named;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    space[0] = 0x50534F43u;
    space[1] = 0x400;
    space[2] = LENGTH_W;
    space[4] = 4;
    SetLastError(MARK);
    plain = CreateColorSpaceW(space);
    answered("plain", plain != NULL);
    ANSWER("plain.get.w", GetLogColorSpaceW(plain, got, LENGTH_W));
    ANSWER("plain.get.a", GetLogColorSpaceA(plain, got, LENGTH_A));
    space[3] = 0x73524742u;
    SetLastError(MARK);
    named = CreateColorSpaceW(space);
    answered("srgb", named != NULL);
    ANSWER("srgb.get.w", GetLogColorSpaceW(named, got, LENGTH_W));
    words(" name", got + HEAD, 40);
    ANSWER("srgb.get.w.again", GetLogColorSpaceW(named, got, LENGTH_W));
    ANSWER("srgb.get.a", GetLogColorSpaceA(named, got, LENGTH_A));
    ExitProcess(42);
}
