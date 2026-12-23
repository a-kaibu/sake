/*
 * crypt32 の CryptStringToBinaryA に、行の終わりの近くの部品を並べた全ての文字列を読ませる格子 (一行の書き方は guest/cryptcell.h)。
 * どの書式でも読めない行は数だけを書く。
 *
 * - s: 番地の付いた 3 バイトの行の続き。HEXADDR (a) と HEXASCIIADDR (b)。
 * - e: 番地の付いた 16 バイトの行の続きの、行の終わりの字と区切り。HEXADDR (a) と HEXASCIIADDR (b)。17 番目からのバイトだけを書く。
 * - u: 番地の無い 16 バイトの行の続きの、行の終わりの字と区切り。HEXASCII (5)。17 番目からのバイトだけを書く。
 * - d: 見出しの前の `-` と他の字。CERTIFICATE (0)。
 * - c・p・h・b: 前置きの後ろに一つ置いて読める字の全て。HEXASCII (5)・HEXASCIIADDR (b)・HEX (4)・BASE64 (1)。
 */
#include "cryptcell.h"

#define SIXTEEN "01 02 03 04 05 06 07 08 09 0a 0b 0c 0d 0e 0f 10"

static const char *const SHORT[6] = {" ", "...", "\r\n", "\t", "0010", "03"};
static const char *const ENDS[7] = {"\r", "\n", "-", ",", ".", "0010", "\t03"};
static const char *const LEADS[4] = {"-", "\n", "x", "---"};

/* `head` の後ろに置いて読める字を、値の小さい順に並べる。 */
static void units(char mark, const char *head, DWORD format) {
    DWORD unit;
    add(mark);
    add_text("=");
    for (unit = 1; unit < 256; unit++) {
        char text[16];
        unsigned char bytes[ROOM];
        DWORD size = ROOM, at = 0;
        while (head[at] != 0) {
            text[at] = head[at];
            at++;
        }
        text[at++] = (char)unit;
        text[at] = 0;
        if (CryptStringToBinaryA(text, 0, format, bytes, &size, NULL, NULL)) {
            add_hex(unit, 2);
        }
    }
    finish();
}

void entry(void) {
    static const DWORD PLACE_FORMATS[] = {0xA, 0xB};
    static const DWORD UNIT_FORMATS[] = {5};
    static const DWORD HEAD_FORMATS[] = {0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crypttail: start\r\n");
    grid('s', "0000\t01 08 0f", "", SHORT, 6, 3, PLACE_FORMATS, 2, TRUE);
    grid('d', "", "-----BEGIN X-----AQgP-----END X-----", LEADS, 4, 4, HEAD_FORMATS, 1, TRUE);
    shown_from = 16;
    grid('e', "0000\t" SIXTEEN, "", ENDS, 7, 3, PLACE_FORMATS, 2, TRUE);
    grid('u', SIXTEEN, "", ENDS, 7, 3, UNIT_FORMATS, 1, TRUE);
    units('c', "01 ", 5);
    units('p', "0000\t01 ", 0xB);
    units('h', "", 4);
    units('b', "AQ", 1);
    put("crypttail: end\r\n");
    ExitProcess(42);
}
