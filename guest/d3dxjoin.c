/*
 * ID3DXFont の DrawText が、字の並びを一度に描く場合。詰め幅のある書体と、黒い箱が送り幅をはみ出す字。
 *
 * 画素を全て書き出すので、テクスチャに置く箱と濃さが出る。場面ごとにフォントを作り直して、置いた所を初めから数える。
 */
#define D3DXGLYPH
#include "d3dxfont.c"
#include "d3dxdraw.h"

typedef HRESULT(WINAPI *PICK)(void *, UINT, void **, DWORD *, LONG *);
typedef void *(WINAPI *DC_OF)(void *);
IMPORT DWORD WINAPI GetGlyphIndicesW(void *, const WCHAR *, int, WORD *, DWORD);

/* 一つの文字列を新しいフォントで描く。 */
static void scene(INT height, const WCHAR *face, const WCHAR *text) {
    if (!created_font(height, face)) {
        return;
    }
    drawn("drawn", FAKE, text, -1, WIDE, 0);
    plain_font("Release", 2);
}

/* 一字を GetGlyphData で読む。並びを描いた升と比べる元になる。 */
static void single(INT height, const WCHAR *face, WCHAR letter) {
    WCHAR one[2] = {letter, 0};
    WORD index = 0;
    void *texture = NULL;
    DWORD box[4] = {0, 0, 0, 0};
    LONG cell[2] = {0, 0};
    if (!created_font(height, face)) {
        return;
    }
    GetGlyphIndicesW(((DC_OF)(*(void ***)font)[8])(font), one, 1, &index, 0);
    METHOD(font, 9, PICK)(font, index, &texture, box, cell);
    words("box", box, 4);
    words("cell", (const DWORD *)cell, 2);
    plain_font("Release", 2);
}

void entry(void) {
    static const WCHAR *const TEXTS[] = {L"f", L"j", L"fj", L"ff", L"fjf", L"(j)", L"To", L"AV", L"To AV. fj", L"fj fj", L"office"};
    static const WCHAR LETTERS[] = L"fjTo";
    static const WCHAR *const FACES[] = {L"Verdana", L"Segoe UI"};
    static const INT HEIGHTS[] = {-20, -32};
    DWORD i, face, height;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    page = 4;
    for (face = 0; face < 2; face++) {
        for (height = 0; height < 2; height++) {
            for (i = 0; LETTERS[i] != 0; i++) {
                single(HEIGHTS[height], FACES[face], LETTERS[i]);
            }
            for (i = 0; i < sizeof TEXTS / sizeof *TEXTS; i++) {
                scene(HEIGHTS[height], FACES[face], TEXTS[i]);
            }
        }
    }
    put("d3dxjoin: end\r\n");
    ExitProcess(42);
}
