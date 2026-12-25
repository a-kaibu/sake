/* StrStrA が初めの字の後の違う字を比べるとき (と、空の文字列と空の探す側が準備をしないか)の、初めての準備 (guest/strfirst.h)。 */
#include "strfirst.h"

static void ask(void) {
    ASK_FOLDED("StrStrIA.nothing", "", "a");
    ASK_LAST("StrRStrIA.empty", "ab", "");
    ASK_ANSI("StrStrA.empty", "ab", "");
    ASK_ANSI("StrStrA.missing", "ab", "c");
    ASK_ANSI("StrStrA.short", "a", "ab");
    ASK_ANSI("StrStrA.second", "ab", "ac");
    ASK_FOLDED("StrStrIA", "ab", "c");
}
