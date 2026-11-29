/*
 * 文字から浮動小数点数の縦断シナリオ (msvcrt.dll の atof):
 *
 * - 空白、符号、小数点、指数 (e E d D)、読めない続き、数字の無い列、16 進数・inf・nan (読まない)。
 * - 丸め: 最も近い偶数、二つの double のちょうど中、21 桁より先の数字、非正規化数、あふれと消える値。
 * - 擬似乱数の数字の列 (1 から 25 桁、小数点と指数を含む)。同じ列を crates/sake/tests/atof.rs が
 *   求めて比べる。
 *
 * 値はビットの 16 進数で、errno と共に stdout に書き、最後に fflush する。
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

/* 浮動小数点数を使うオブジェクトが参照する印 (実行ファイルの起動の部品が置くもの)。 */
int _fltused = 0;

static void show(const char *name, const char *text) {
    double value;
    unsigned int bits[2];
    *_errno() = 0;
    value = atof(text);
    memcpy(bits, &value, sizeof(bits));
    fprintf(stdout, "%s=[", name);
    for (; *text != 0; text++) {
        if (*text < ' ') {
            fprintf(stdout, "\\x%02x", *text);
        } else {
            fputc(*text, stdout);
        }
    }
    fprintf(stdout, "] %08x%08x errno=%d\n", bits[1], bits[0], *_errno());
}

static const char *const fixed[] = {
    "0", "-0", "1", "-1", "  +2.5", "\t\n\v\f\r3", "1e10", "1E-5", "1d3", "1D-2", "1e", "1e+", "1e-x", ".5", "5.",
    ".", "-", "", "abc", "1.5abc", "0x10", "inf", "nan", "+-1", "1e309", "-1e309", "1e-400", "-1e-400",
    "4.9406564584124654e-324", "2.4703282292062327e-324", "2.4703282292062328e-324", "2.2250738585072011e-308",
    "2.2250738585072014e-308", "1.7976931348623157e308", "1.7976931348623158e308", "1.7976931348623159e308",
    "0.1", "0.3", "3.14159265358979323846", "9007199254740993", "9007199254740993.0000000000001",
    "9007199254740993.00001", "9007199254740995", "123456789012345678901234567890",
    "0.000000000000000000000000000001", "00000000000000000000000000001.5", "1000000000000000000000.5",
    "1e99999999999", "1e-99999999999", "  1 2", "1,5", "1_000", "0.0000000000000000000000000000000000000e999",
    "1234567890123456789012345e-25", "0.1234567890123456789012345678",
};

/* 擬似乱数の数字の列: 1 から 25 桁、ある位置に小数点、ある指数。 */
static void random_texts(void) {
    unsigned int seed = 2024u;
    int i;
    for (i = 0; i < 64; i++) {
        char text[48];
        int count;
        int point;
        int exponent;
        int at = 0;
        int k;
        seed = seed * 1103515245u + 12345u;
        count = (int)((seed >> 16) % 25u) + 1;
        seed = seed * 1103515245u + 12345u;
        point = (int)((seed >> 16) % (unsigned int)(count + 1));
        seed = seed * 1103515245u + 12345u;
        exponent = (int)((seed >> 16) % 661u) - 340;
        for (k = 0; k < count; k++) {
            if (k == point) {
                text[at++] = '.';
            }
            seed = seed * 1103515245u + 12345u;
            text[at++] = (char)('0' + (seed >> 16) % 10u);
        }
        text[at++] = 'e';
        if (exponent < 0) {
            text[at++] = '-';
            exponent = -exponent;
        }
        if (exponent >= 100) {
            text[at++] = (char)('0' + exponent / 100);
        }
        if (exponent >= 10) {
            text[at++] = (char)('0' + exponent / 10 % 10);
        }
        text[at++] = (char)('0' + exponent % 10);
        text[at] = 0;
        show("r", text);
    }
}

void entry(void) {
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    fprintf(stdout, "atof: start\n");
    for (i = 0; i < (int)(sizeof(fixed) / sizeof(fixed[0])); i++) {
        char name[16];
        name[0] = 'f';
        name[1] = (char)('0' + i / 10);
        name[2] = (char)('0' + i % 10);
        name[3] = 0;
        show(name, fixed[i]);
    }
    random_texts();
    fprintf(stdout, "atof: done\n");
    fflush(stdout);
    ExitProcess(42);
}
