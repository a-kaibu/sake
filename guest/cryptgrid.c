/*
 * crypt32 の CryptStringToBinaryA に、7 つの部品を 1 つから 4 つまで並べた全ての文字列を読ませる格子 (一行の書き方は guest/cryptcell.h)。
 *
 * - b: BASE64 (1) と BASE64URI (d) と、CRYPT_STRING_STRICT を足した BASE64。
 * - h: HEX (4)。
 * - t: HEXASCII (5)・HEXADDR (a)・HEXASCIIADDR (b)・HEX_ANY (8)。
 */
#include "cryptcell.h"

static const char *const BASE64[7] = {"A", "/", "=", "-", "\n", "!", "g"};
static const char *const HEX[7] = {"0", "a", " ", "g", "-", ",", "\r"};
static const char *const COLUMNS[7] = {"0102", "03", " ", "\t", "\r\n", ".", "-"};

void entry(void) {
    static const DWORD BASE64_FORMATS[] = {1, 0xD, 1 | STRICT};
    static const DWORD HEX_FORMATS[] = {4};
    static const DWORD COLUMN_FORMATS[] = {5, 0xA, 0xB, 8};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cryptgrid: start\r\n");
    grid('b', "", "", BASE64, 7, 4, BASE64_FORMATS, 3, FALSE);
    grid('h', "", "", HEX, 7, 4, HEX_FORMATS, 1, FALSE);
    grid('t', "", "", COLUMNS, 7, 4, COLUMN_FORMATS, 4, FALSE);
    put("cryptgrid: end\r\n");
    ExitProcess(42);
}
