/*
 * crypt32 の CryptStringToBinaryA の、見出しの書式 (CRYPT_STRING_BASE64HEADER) の格子 (一行の書き方は guest/cryptcell.h)。
 * 読めない行の多い格子は、読めた行と読めない行の数だけを書く。
 *
 * - q: 見出しの始まりから。
 * - k: `BEGIN X-----AQgP-----END X-----` の前。
 * - l: `-----BEGIN X-----AQgP` と `-----END X-----` の間。
 * - v: `-----BEGIN X-----` の後ろ。CRYPT_STRING_STRICT を足したものも。
 */
#include "cryptcell.h"

static const char *const MARKS[6] = {"-----BEGIN ", "X", "-----", "-----END ", "AQgP", "\n"};
static const char *const BODY[8] = {"-----END X-----", "-----", "-", "\n", "AQgP", "A", "=", "-----BEGIN "};
static const char *const FRONT[5] = {"-", "--", "X", "\n", "-----"};
static const char *const BEHIND[6] = {"-", "--", "\n", " ", "A", "="};

void entry(void) {
    static const DWORD FORMATS[] = {0, 0 | STRICT};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crypthead: start\r\n");
    grid('q', "", "", MARKS, 6, 4, FORMATS, 1, TRUE);
    grid('k', "", "BEGIN X-----AQgP-----END X-----", FRONT, 5, 4, FORMATS, 1, TRUE);
    grid('l', "-----BEGIN X-----AQgP", "-----END X-----", BEHIND, 6, 3, FORMATS, 1, FALSE);
    grid('v', "-----BEGIN X-----", "", BODY, 8, 3, FORMATS, 2, TRUE);
    put("crypthead: end\r\n");
    ExitProcess(42);
}
