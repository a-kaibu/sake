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

IMPORT int WINAPI SetICMMode(HDC dc, int mode);
IMPORT HANDLE WINAPI SetColorSpace(HDC dc, HANDLE space);

static DWORD space[LENGTH_W / 4];
static DWORD got[LENGTH_W / 4];

/* 32 ビットの DIB セクションを選んだメモリ DC。 */
static HDC section_dc(void) {
    static BITMAPINFO256 info;
    LPVOID bits;
    HDC memory = CreateCompatibleDC(NULL);
    info.header.size = 40;
    info.header.width = 2;
    info.header.height = 2;
    info.header.planes = 1;
    info.header.bit_count = 32;
    SelectObject(memory, CreateDIBSection(NULL, &info, 0, &bits, NULL, 0));
    return memory;
}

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
    /* sRGB の名前を求めた後の、DIB の DC での色の管理。 */
    ANSWER("icm.section", SetICMMode(section_dc(), 2));
    {
        HDC memory = CreateCompatibleDC(NULL);
        SetColorSpace(memory, plain);
        ANSWER("icm.plain", SetICMMode(memory, 2));
        ANSWER("icm.plain.off", SetICMMode(memory, 1));
        ANSWER("icm.plain.again", SetICMMode(memory, 2));
        ANSWER("icm.plain.off.again", SetICMMode(memory, 1));
        SetColorSpace(memory, named);
        ANSWER("icm.named", SetICMMode(memory, 2));
        ANSWER("icm.named.off", SetICMMode(memory, 1));
        SetColorSpace(memory, plain);
        ANSWER("icm.plain.back", SetICMMode(memory, 2));
    }
    ExitProcess(42);
}
