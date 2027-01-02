/*
 * oleaut32 の VARIANT の計算の答えの置き場所: 前に入っていたオブジェクトと予約の語と、元の値の予約の語がどうなるか。
 *
 * - 番号.計算 (和・差・積・商・整数の商・剰余・右の値の符号の反転) : PAIRS の並びの組の計算。Release が呼ばれれば a-、
 *   続けて HRESULT、予約の三語、種類、中身の二語 (文字列は番地でなく長さ。前に入っていた番地の上の半分が残れば + と下の半分)、最後のエラー。
 * - 終わりの数行は、読めない文字列と変えられない種類の、どちらを先に断るか。
 */
#include "varvalue.h"

static const Compute COMPUTES[] = {VarAdd, VarSub, VarMul, VarDiv, VarIdiv, VarMod};
static const WCHAR HALF[] = {'2', '.', '5', 0}, WORD[] = {'a', 'b', 'c', 0}, TRUE_TEXT[] = {'T', 'r', 'u', 'e', 0}, FALSE_TEXT[] = {'f', 'a', 'l', 's', 'e', 0}, HASHED[] = {'#', 'T', 'R', 'U', 'E', '#', 0};
static Unknown object = {UNKNOWN, 'a', 1};

static const Sample PAIRS[][2] = {
    {{3, 0, 0, 0, 0, 7, NULL}, {2, 0, 0, 0, 0, 7, NULL}},
    {{2, 0, 0, 0, 0, 0x7FFF, NULL}, {2, 0, 0, 0, 0, 0x7FFF, NULL}},
    {{17, 0, 0, 0, 0, 7, NULL}, {17, 0, 0, 0, 0, 2, NULL}},
    {{11, 0, 0, 0, 0, 0xFFFF, NULL}, {2, 0, 0, 0, 0, 1, NULL}},
    {{3, 0, 0, 0, 0, 0x7FFFFFFF, NULL}, {3, 0, 0, 0, 0, 0x7FFFFFFF, NULL}},
    {{20, 0, 0, 0, 0, 7, NULL}, {20, 0, 0, 0, 0, 2, NULL}},
    {{20, 0, 0, 0, 0x7FFFFFFF, 0xFFFFFFFF, NULL}, {20, 0, 0, 0, 0x7FFFFFFF, 0xFFFFFFFF, NULL}},
    {{4, 0, 0, 0, 0, 0x40200000, NULL}, {4, 0, 0, 0, 0, 0x3FC00000, NULL}},
    {{4, 0, 0, 0, 0, 0x7F7FFFFF, NULL}, {4, 0, 0, 0, 0, 0x7F7FFFFF, NULL}},
    {{5, 0, 0, 0, 0x40040000, 0, NULL}, {5, 0, 0, 0, 0x3FF80000, 0, NULL}},
    {{5, 0, 0, 0, 0x7FEFFFFF, 0xFFFFFFFF, NULL}, {5, 0, 0, 0, 0x7FEFFFFF, 0xFFFFFFFF, NULL}},
    {{6, 0, 0, 0, 0, 15000, NULL}, {6, 0, 0, 0, 0, 10000, NULL}},
    {{6, 0, 0, 0, 0, 15000, NULL}, {2, 0, 0, 0, 0, 2, NULL}},
    {{2, 0, 0, 0, 0, 2, NULL}, {6, 0, 0, 0, 0, 15000, NULL}},
    {{6, 0, 0, 0, 0, 15000, NULL}, {5, 0, 0, 0, 0x40040000, 0, NULL}},
    {{6, 0, 0, 0, 0, 15000, NULL}, {20, 0, 0, 0, 0, 2, NULL}},
    {{7, 0, 0, 0, 0x40E57C00, 0, NULL}, {2, 0, 0, 0, 0, 2, NULL}},
    {{7, 0, 0, 0, 0x41469240, 0xE0000000, NULL}, {7, 0, 0, 0, 0x41469240, 0xE0000000, NULL}},
    {{14, 1, 0, 0, 0, 25, NULL}, {14, 1, 0x80, 0, 0, 15, NULL}},
    {{14, 1, 0, 0, 0, 25, NULL}, {2, 0, 0, 0, 0, 2, NULL}},
    {{8, 0, 0, 0, 0, 0, HALF}, {8, 0, 0, 0, 0, 0, HALF}},
    {{8, 0, 0, 0, 0, 0, HALF}, {2, 0, 0, 0, 0, 2, NULL}},
    {{0, 0, 0, 0, 0, 0, NULL}, {0, 0, 0, 0, 0, 0, NULL}},
    {{0, 0, 0, 0, 0, 0, NULL}, {3, 0, 0, 0, 0x5555, 7, NULL}},
    {{3, 0, 0, 0, 0x5555, 7, NULL}, {0, 0, 0, 0, 0, 0, NULL}},
    {{0, 0, 0, 0, 0, 0, NULL}, {17, 0, 0, 0, 0x5555, 0x777, NULL}},
    {{0, 0, 0, 0, 0, 0, NULL}, {20, 0, 0, 0, 1, 7, NULL}},
    {{0, 0, 0, 0, 0, 0, NULL}, {4, 0, 0, 0, 0x5555, 0x3FC00000, NULL}},
    {{0, 0, 0, 0, 0, 0, NULL}, {5, 0, 0, 0, 0x40040000, 0, NULL}},
    {{0, 0, 0, 0, 0, 0, NULL}, {6, 0, 0, 0, 0, 15000, NULL}},
    {{0, 0, 0, 0, 0, 0, NULL}, {7, 0, 0, 0, 0x40040000, 0, NULL}},
    {{0, 0, 0, 0, 0, 0, NULL}, {14, 1, 0x80, 0, 0, 25, NULL}},
    {{14, 1, 0x80, 0, 0, 25, NULL}, {0, 0, 0, 0, 0, 0, NULL}},
    {{0, 0, 0, 0, 0, 0, NULL}, {8, 0, 0, 0, 0, 0, HALF}},
    {{8, 0, 0, 0, 0, 0, HALF}, {0, 0, 0, 0, 0, 0, NULL}},
    {{0, 0, 0, 0, 0, 0, NULL}, {11, 0, 0, 0, 0, 0xFFFF, NULL}},
    {{1, 0, 0, 0, 0, 0, NULL}, {3, 0, 0, 0, 0, 7, NULL}},
    {{14, 1, 0, 0, 0, 25, NULL}, {1, 0, 0, 0, 0, 0, NULL}},
    {{3, 0, 0, 0, 0, 7, NULL}, {2, 0, 0, 0, 0, 0, NULL}},
    {{14, 1, 0, 0, 0, 25, NULL}, {14, 0, 0, 0, 0, 0, NULL}},
    {{14, 0, 0, 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF, NULL}, {14, 0, 0, 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF, NULL}},
    {{6, 0, 0, 0, 0x7FFFFFFF, 0xFFFFFFFF, NULL}, {6, 0, 0, 0, 0x7FFFFFFF, 0xFFFFFFFF, NULL}},
    {{10, 0, 0, 0, 0, 7, NULL}, {3, 0, 0, 0, 0, 7, NULL}},
    {{3, 0, 0, 0, 0, 7, NULL}, {15, 0, 0, 0, 0, 7, NULL}},
    {{3, 0, 0, 0, 0, 7, NULL}, {16, 0, 0, 0, 0, 7, NULL}},
    /* 断る順: 読めない文字列と、変えられない種類と、範囲の外の値。 */
    {{8, 0, 0, 0, 0, 0, WORD}, {3, 0, 0, 0, 0, 7, NULL}},
    {{8, 0, 0, 0, 0, 0, WORD}, {10, 0, 0, 0, 0, 7, NULL}},
    {{8, 0, 0, 0, 0, 0, WORD}, {15, 0, 0, 0, 0, 7, NULL}},
    {{15, 0, 0, 0, 0, 7, NULL}, {8, 0, 0, 0, 0, 0, WORD}},
    {{8, 0, 0, 0, 0, 0, WORD}, {19, 0, 0, 0, 0, 0x80000000, NULL}},
    {{19, 0, 0, 0, 0, 0x80000000, NULL}, {8, 0, 0, 0, 0, 0, WORD}},
    {{19, 0, 0, 0, 0, 0xFFFFFFFF, NULL}, {3, 0, 0, 0, 0, 1, NULL}},
    {{21, 0, 0, 0, 1, 0, NULL}, {8, 0, 0, 0, 0, 0, WORD}},
    {{8, 0, 0, 0, 0, 0, WORD}, {21, 0, 0, 0, 1, 0, NULL}},
    {{5, 0, 0, 0, 0x7FEFFFFF, 0xFFFFFFFF, NULL}, {8, 0, 0, 0, 0, 0, WORD}},
    {{8, 0, 0, 0, 0, 0, WORD}, {5, 0, 0, 0, 0x7FEFFFFF, 0xFFFFFFFF, NULL}},
    {{5, 0, 0, 0, 0x7FEFFFFF, 0xFFFFFFFF, NULL}, {10, 0, 0, 0, 0, 7, NULL}},
    {{5, 0, 0, 0, 0x7FEFFFFF, 0xFFFFFFFF, NULL}, {15, 0, 0, 0, 0, 7, NULL}},
    {{8, 0, 0, 0, 0, 0, WORD}, {9, 0, 0, 0, 0, 0, NULL}},
    {{9, 0, 0, 0, 0, 0, NULL}, {8, 0, 0, 0, 0, 0, WORD}},
    {{8, 0, 0, 0, 0, 0, WORD}, {1, 0, 0, 0, 0, 0, NULL}},
    {{20, 0, 0, 0, 1, 0, NULL}, {1, 0, 0, 0, 0, 0, NULL}},
    {{21, 0, 0, 0, 1, 0, NULL}, {20, 0, 0, 0, 0, 3, NULL}},
    {{20, 0, 0, 0, 0, 7, NULL}, {16, 0, 0, 0, 0, 3, NULL}},
    /* VT_EMPTY と、2 バイトの整数。 */
    {{0, 0, 0, 0, 0, 0, NULL}, {2, 0, 0, 0, 0x5555, 0x70007, NULL}},
    {{2, 0, 0, 0, 0x5555, 0x70007, NULL}, {0, 0, 0, 0, 0, 0, NULL}},
    {{11, 0, 0, 0, 0x5555, 0x7FFFF, NULL}, {0, 0, 0, 0, 0, 0, NULL}},
    {{17, 0, 0, 0, 0x5555, 0x777, NULL}, {0, 0, 0, 0, 0, 0, NULL}},
    {{6, 0, 0, 0, 0, 15000, NULL}, {0, 0, 0, 0, 0, 0, NULL}},
    {{7, 0, 0, 0, 0x40040000, 0, NULL}, {0, 0, 0, 0, 0, 0, NULL}},
    /* VT_I4 の積の種類の語と、通貨の積の範囲の外。 */
    {{2, 0, 0, 0, 0, 7, NULL}, {3, 0, 0, 0, 0, 7, NULL}},
    {{17, 0, 0, 0, 0, 7, NULL}, {3, 0, 0, 0, 0, 7, NULL}},
    {{3, 0, 0, 0, 0, 7, NULL}, {11, 0, 0, 0, 0, 0xFFFF, NULL}},
    {{3, 0, 0, 0, 0, 7, NULL}, {20, 0, 0, 0, 0, 7, NULL}},
    {{3, 0, 0, 0, 0, 7, NULL}, {5, 0, 0, 0, 0x40040000, 0, NULL}},
    {{6, 0, 0, 0, 0x7FFFFFFF, 0xFFFFFFFF, NULL}, {2, 0, 0, 0, 0, 2, NULL}},
    {{3, 0, 0, 0, 0, 2, NULL}, {6, 0, 0, 0, 0x7FFFFFFF, 0xFFFFFFFF, NULL}},
    {{6, 0, 0, 0, 0x80000000, 0, NULL}, {17, 0, 0, 0, 0, 3, NULL}},
    {{6, 0, 0, 0, 0x7FFFFFFF, 0xFFFFFFFF, NULL}, {20, 0, 0, 0, 0, 2, NULL}},
    {{6, 0, 0, 0, 0, 20000, NULL}, {20, 0, 0, 0, 0x7FFFFFFF, 0xFFFFFFFF, NULL}},
    {{6, 0, 0, 0, 0x7FFFFFFF, 0xFFFFFFFF, NULL}, {6, 0, 0, 0, 0, 20000, NULL}},
    {{6, 0, 0, 0, 0x80000000, 0, NULL}, {6, 0, 0, 0, 0, 20000, NULL}},
    {{6, 0, 0, 0, 0x7FFFFFFF, 0xFFFFFFFF, NULL}, {5, 0, 0, 0, 0x7FEFFFFF, 0xFFFFFFFF, NULL}},
    /* 真偽の値の綴りと、数と、日時の形の文字列。 */
    {{8, 0, 0, 0, 0, 0, FALSE_TEXT}, {8, 0, 0, 0, 0, 0, TRUE_TEXT}},
    {{8, 0, 0, 0, 0, 0, HASHED}, {8, 0, 0, 0, 0, 0, TRUE_TEXT}},
    {{8, 0, 0, 0, 0, 0, TRUE_TEXT}, {17, 0, 0, 0, 0, 1, NULL}},
    {{0, 0, 0, 0, 0, 0, NULL}, {8, 0, 0, 0, 0, 0, TRUE_TEXT}},
    /* 単精度の答えと、2 バイトの答えの範囲の外。 */
    {{4, 0, 0, 0, 0, 0x7F7FFFFF, NULL}, {4, 0, 0, 0, 0, 1, NULL}},
    {{2, 0, 0, 0, 0, 0x8000, NULL}, {2, 0, 0, 0, 0, 0xFFFF, NULL}},
    {{9, 0, 0, 0, 0, 0, NULL}, {15, 0, 0, 0, 0, 0, NULL}},
    {{1, 0, 0, 0, 0, 0, NULL}, {9, 0, 0, 0, 0, 0, NULL}},
    {{9, 0, 0, 0, 0, 0, NULL}, {1, 0, 0, 0, 0, 0, NULL}},
    {{1, 0, 0, 0, 0, 0, NULL}, {8, 0, 0, 0, 0, 0, WORD}},
    {{1, 0, 0, 0, 0, 0, NULL}, {5, 0, 0, 0, 0x7FEFFFFF, 0xFFFFFFFF, NULL}},
    {{0, 0, 0, 0, 0, 0, NULL}, {1, 0, 0, 0, 0, 0, NULL}},
    {{8, 0, 0, 0, 0, 0, WORD}, {8, 0, 0, 0, 0, 0, HALF}},
    {{8, 0, 0, 0, 0, 0, WORD}, {0, 0, 0, 0, 0, 0, NULL}},
    {{0, 0, 0, 0, 0, 0, NULL}, {10, 0, 0, 0, 0, 7, NULL}},
    /* 参照の符号の反転 (右の値)。中身は NULL。 */
    {{3, 0, 0, 0, 0, 7, NULL}, {13, 0, 0, 0, 0, 0, NULL}},
    {{3, 0, 0, 0, 0, 7, NULL}, {24, 0, 0, 0, 0, 0, NULL}},
    {{3, 0, 0, 0, 0, 7, NULL}, {36, 0, 0, 0, 0, 0, NULL}},
    /* 無限と NaN。 */
    {{5, 0, 0, 0, 0x7FF00000, 0, NULL}, {2, 0, 0, 0, 0, 1, NULL}},
    {{2, 0, 0, 0, 0, 1, NULL}, {5, 0, 0, 0, 0xFFF00000, 0, NULL}},
    {{5, 0, 0, 0, 0x7FF80000, 0, NULL}, {5, 0, 0, 0, 0x3FF00000, 0, NULL}},
    {{4, 0, 0, 0, 0, 0x7F800000, NULL}, {4, 0, 0, 0, 0, 0x3F800000, NULL}},
    {{4, 0, 0, 0, 0, 0x7FC00000, NULL}, {4, 0, 0, 0, 0, 0x3F800000, NULL}},
    {{2, 0, 0, 0, 0, 1, NULL}, {4, 0, 0, 0, 0, 0xFF800000, NULL}},
    {{7, 0, 0, 0, 0x7FF00000, 0, NULL}, {2, 0, 0, 0, 0, 1, NULL}},
    {{2, 0, 0, 0, 0, 1, NULL}, {7, 0, 0, 0, 0x7FF80000, 0, NULL}},
    /* VT_I8 と、変えて読む整数。 */
    {{22, 0, 0, 0, 0, 7, NULL}, {20, 0, 0, 0, 0, 3, NULL}},
    {{23, 0, 0, 0, 0, 0xFFFFFFF9, NULL}, {20, 0, 0, 0, 0, 3, NULL}},
    {{19, 0, 0, 0, 0, 0xFFFFFFF9, NULL}, {20, 0, 0, 0, 0, 3, NULL}},
    {{20, 0, 0, 0, 0, 7, NULL}, {21, 0, 0, 0, 0xFFFFFFFF, 0xFFFFFFFE, NULL}},
    {{20, 0, 0, 0, 0x80000000, 0, NULL}, {20, 0, 0, 0, 0xFFFFFFFF, 0xFFFFFFFF, NULL}},
    {{20, 0, 0, 0, 0x80000000, 0, NULL}, {2, 0, 0, 0, 0, 0xFFFF, NULL}},
    {{3, 0, 0, 0, 0, 0xFFFFFFFF, NULL}, {20, 0, 0, 0, 0x80000000, 0, NULL}},
    {{3, 0, 0, 0, 0, 0x80000000, NULL}, {3, 0, 0, 0, 0, 0xFFFFFFFF, NULL}},
    {{6, 0, 0, 0, 0, 0, NULL}, {20, 0, 0, 0, 0x80000000, 0, NULL}},
    {{20, 0, 0, 0, 0x40000000, 0, NULL}, {20, 0, 0, 0, 0, 2, NULL}},
    {{20, 0, 0, 0, 0xC0000000, 0, NULL}, {3, 0, 0, 0, 0, 2, NULL}},
    {{3, 0, 0, 0, 0, 0xFFFFFFFE, NULL}, {20, 0, 0, 0, 0xC0000000, 0, NULL}},
    {{20, 0, 0, 0, 1, 0, NULL}, {20, 0, 0, 0, 0, 0x80000000, NULL}},
    {{20, 0, 0, 0, 0x80000000, 1, NULL}, {20, 0, 0, 0, 0xFFFFFFFF, 0xFFFFFFFF, NULL}},
    {{6, 0, 0, 0, 0, 1, NULL}, {20, 0, 0, 0, 0x80000000, 0, NULL}},
    {{6, 0, 0, 0, 0x80000000, 0, NULL}, {20, 0, 0, 0, 0, 1, NULL}},
    {{20, 0, 0, 0, 0xFFFFFFFF, 0xFFFFFFFF, NULL}, {6, 0, 0, 0, 0x40000000, 0, NULL}},
    {{6, 0, 0, 0, 0x40000000, 0, NULL}, {20, 0, 0, 0, 0xFFFFFFFF, 0xFFFFFFFE, NULL}},
    {{6, 0, 0, 0, 0x80000000, 0, NULL}, {3, 0, 0, 0, 0, 1, NULL}},
    {{6, 0, 0, 0, 0x80000000, 0, NULL}, {6, 0, 0, 0, 0, 10000, NULL}},
};

/* 読む値。DECIMAL でなければ予約の語に印を付ける。 */
static void marked(VARIANT *value, const Sample *from) {
    sample(value, from);
    if (from->type != 14) {
        value->spare[0] = 0x4444;
        value->spare[1] = 0x5555;
        value->spare[2] = 0x6666;
    }
}

/*
 * 値が 4 バイトより短い種類 (VT_I2・VT_BOOL・VT_UI1) は、前に入っていた番地の上の半分が残る。ほかの種類は値を丸ごと書くので、番地と同じ上の半分を持つ値が
 * 出ても残りではない (実行ファイルの置き場所は走るたびに違い、0x200000 に置かれた実機の run で 74.0 の値が番地の残りに読めた)。
 */
static int narrower_than_a_word(VARTYPE type) {
    return type == 2 || type == 11 || type == 17;
}

void entry(void) {
    DWORD i, j, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("varspot: start\r\n");
    for (i = 0; i < sizeof PAIRS / sizeof PAIRS[0]; i++) {
        for (j = 0; j < 7; j++) {
            VARIANT first, second, result;
            HRESULT got;
            DWORD error;
            marked(&first, &PAIRS[i][0]);
            marked(&second, &PAIRS[i][1]);
            result.type = VT_UNKNOWN;
            result.spare[0] = 0x1111;
            result.spare[1] = 0x2222;
            result.spare[2] = 0x3333;
            result.data[0] = (DWORD)&object;
            result.data[1] = 0x7777;
            object.count = 3;
            add_number(i);
            add('.');
            add_number(j);
            SetLastError(MARK);
            got = j < 6 ? COMPUTES[j](&first, &second, &result) : VarNeg(&second, &result);
            error = GetLastError();
            add('=');
            add_number((DWORD)got);
            /* 文字列から VT_EMPTY を引いた答えの、後ろの二つの予約の語は決まっていない。 */
            for (k = 0; k < (got == 0 && j == 1 && first.type == VT_BSTR && second.type == 0 ? 1u : 3u); k++) {
                add(' ');
                add_number(result.spare[k]);
            }
            add(' ');
            add_number(result.type);
            add(' ');
            if (result.type == VT_BSTR) {
                add_number(((const DWORD *)result.data[0])[-1]);
            } else if (result.data[0] == (DWORD)&object) {
                add_text("same");
            } else if (narrower_than_a_word(result.type) && result.data[0] >> 16 == (DWORD)&object >> 16) {
                /* 番地の上の半分が残った。 */
                add('+');
                add_number(result.data[0] & 0xFFFF);
            } else {
                add_number(result.data[0]);
            }
            add(' ');
            add_number(result.data[1]);
            add_error(error);
            finish();
            VariantClear(&first);
            VariantClear(&second);
        }
    }
    put("varspot: end\r\n");
    ExitProcess(42);
}
