/*
 * crypt32 の CryptStringToBinaryA に、読める前置きの後ろへ部品を並べた全ての文字列を読ませる格子 (一行の書き方は guest/cryptcell.h)。
 * 読めない行の多い格子は、読めた行と読めない行の数だけを書く。f と g は 17 番目からのバイトだけを書く。
 *
 * - p: `AQgP` の後ろの詰め物と余り。BASE64 (1)・BASE64URI (d) と、それぞれに CRYPT_STRING_STRICT を足したもの。
 * - n: 3 バイトの行の、字の列。HEXASCII (5) と HEX_ANY (8)。
 * - f: 16 バイトの行の続き。HEXASCII (5)。
 * - g: 番地の付いた 16 バイトの行の続き。HEXADDR (a) と HEXASCIIADDR (b)。
 * - i: 番地の始まり。HEXADDR (a) と HEXASCIIADDR (b)。
 */
#include "cryptcell.h"

#define SIXTEEN "01 02 03 04 05 06 07 08 09 0a 0b 0c 0d 0e 0f 10"

static const char *const PADS[5] = {"=", "A", "!", "-", "\n"};
static const char *const NARROW[5] = {" ", ".", "\t", "\r", "03"};
static const char *const AFTER[6] = {" ", ".", "\r\n", "03", "0010", "................"};
static const char *const PLACES[7] = {"0", "000", "00000000", " ", ",", "\n", "03"};
void entry(void) {
    static const DWORD PAD_FORMATS[] = {1, 0xD, 1 | STRICT, 0xD | STRICT};
    static const DWORD NARROW_FORMATS[] = {5, 8};
    static const DWORD FULL_FORMATS[] = {5};
    static const DWORD PLACE_FORMATS[] = {0xA, 0xB};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cryptline: start\r\n");
    grid('p', "AQgP", "", PADS, 5, 4, PAD_FORMATS, 4, FALSE);
    grid('n', "01 08 0f", "", NARROW, 5, 4, NARROW_FORMATS, 2, FALSE);
    shown_from = 16;
    grid('f', SIXTEEN, "", AFTER, 6, 3, FULL_FORMATS, 1, FALSE);
    grid('g', "0000\t" SIXTEEN, "", AFTER, 6, 3, PLACE_FORMATS, 2, TRUE);
    shown_from = 0;
    grid('i', "", "", PLACES, 7, 3, PLACE_FORMATS, 2, TRUE);
    put("cryptline: end\r\n");
    ExitProcess(42);
}
