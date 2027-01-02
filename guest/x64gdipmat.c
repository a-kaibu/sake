/*
 * x64 の GDI+ の起動と行列の入れ物。行列を作る・複製する・消す、要素を読み書きする、恒等と等しいかを問う。
 *
 * REAL の引数は XMM レジスタで渡り、行列のポインタと起動の印は 8 バイト。値は全て REAL のビット列で書く。
 */
#include "gdiplus.h"

int _fltused = 1;

IMPORT DWORD WINAPI GdipCreateMatrix(GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateMatrix2(float m11, float m12, float m21, float m22, float dx, float dy, GPOBJ *made);
IMPORT DWORD WINAPI GdipCloneMatrix(GPOBJ matrix, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteMatrix(GPOBJ matrix);
IMPORT DWORD WINAPI GdipSetMatrixElements(GPOBJ matrix, float m11, float m12, float m21, float m22, float dx, float dy);
IMPORT DWORD WINAPI GdipGetMatrixElements(GPOBJ matrix, REAL *elements);
IMPORT DWORD WINAPI GdipIsMatrixIdentity(GPOBJ matrix, BOOL *answer);
IMPORT DWORD WINAPI GdipIsMatrixEqual(GPOBJ matrix, GPOBJ other, BOOL *answer);

/* ポインタの出力先の始めの値。下の 4 バイトだけを書けば上が残り、そのポインタを使う呼び出しで分かる。 */
#define UNWRITTEN ((GPOBJ)0xffffffff00000000ull)
#define MATRICES 12u

static const REAL CELLS[MATRICES][6] = {
    {ONE, 0, 0, ONE, 0, 0},
    {ONE, 0, 0, ONE, 0x40600000, 0xc0e80000},
    {0x40000000, 0, 0, 0xbf000000, 0, 0},
    {0, 0, 0, 0, 0, 0},
    {0x80000000, 0x80000000, 0x80000000, 0x80000000, 0x80000000, 0x80000000},
    {ONE, 0x80000000, 0x80000000, ONE, 0x80000000, 0x80000000},
    {0x3f800001, 0, 0, 0x3f7fffff, 0, 0},
    {ONE, 0x33d6bf95, 0x33d6bf95, ONE, 0, 0},
    {ONE, 0x3727c5ac, 0x3727c5ac, ONE, 0x40000000, 0x40400000},
    {ONE, 0, 0, ONE, 0x33d6bf95, 0x33d6bf95},
    {0x7fc00001, 0, 0, ONE, 0, 0},
    {0x7f800000, 0, 0, ONE, 0x00000001, 0xff800000},
};

static float as_float(REAL bits) {
    union {
        REAL bits;
        float value;
    } both;
    both.bits = bits;
    return both.value;
}

static void elements(const char *name, GPOBJ matrix) {
    REAL got[7] = {UNSET, UNSET, UNSET, UNSET, UNSET, UNSET, UNSET};
    DWORD status = GdipGetMatrixElements(matrix, got);
    say(name);
    say_words(&status, 1);
    say_words(got, 7);
    say("\r\n");
}

static void one(const char *name, DWORD status) {
    say(name);
    say_words(&status, 1);
    say("\r\n");
}

static void asked(const char *name, DWORD status, BOOL answer) {
    say(name);
    say_words(&status, 1);
    say_words((DWORD *)&answer, 1);
    say("\r\n");
}

void entry(void) {
    GPOBJ made[MATRICES];
    GPOBJ copy;
    __UINTPTR_TYPE__ token;
    DWORD i;
    DWORD j;
    BOOL answer;
    DWORD status;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    copy = UNWRITTEN;
    one("before.create", GdipCreateMatrix(&copy));
    token = gp_start();
    one("create.null", GdipCreateMatrix(NULL));
    copy = UNWRITTEN;
    one("create", GdipCreateMatrix(&copy));
    elements("identity.elements", copy);
    one("delete", GdipDeleteMatrix(copy));
    one("delete.null", GdipDeleteMatrix(NULL));
    for (i = 0; i < MATRICES; i++) {
        const REAL *cell = CELLS[i];
        made[i] = UNWRITTEN;
        one("create2", GdipCreateMatrix2(as_float(cell[0]), as_float(cell[1]), as_float(cell[2]), as_float(cell[3]), as_float(cell[4]), as_float(cell[5]), &made[i]));
        elements("elements", made[i]);
        answer = (BOOL)UNSET;
        status = GdipIsMatrixIdentity(made[i], &answer);
        asked("identity", status, answer);
        copy = UNWRITTEN;
        one("clone", GdipCloneMatrix(made[i], &copy));
        answer = (BOOL)UNSET;
        status = GdipIsMatrixEqual(made[i], copy, &answer);
        asked("equal.clone", status, answer);
        one("delete", GdipDeleteMatrix(copy));
    }
    for (i = 0; i < MATRICES; i++) {
        for (j = 0; j < MATRICES; j++) {
            answer = (BOOL)UNSET;
            status = GdipIsMatrixEqual(made[i], made[j], &answer);
        asked("equal", status, answer);
        }
    }
    for (i = 0; i < MATRICES; i++) {
        const REAL *cell = CELLS[MATRICES - 1 - i];
        one("set", GdipSetMatrixElements(made[i], as_float(cell[0]), as_float(cell[1]), as_float(cell[2]), as_float(cell[3]), as_float(cell[4]), as_float(cell[5])));
        elements("set.elements", made[i]);
    }
    one("get.null", GdipGetMatrixElements(made[0], NULL));
    one("clone.null", GdipCloneMatrix(made[0], NULL));
    GdiplusShutdown(token);
    elements("after.elements", NULL);
    say("x64gdipmat: exit\r\n");
    gp_flush();
    ExitProcess(42);
}
