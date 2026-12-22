/* 空の探す側の StrStrIA が初めのときの、初めての準備 (guest/strfirst.h)。 */
#include "strfirst.h"

static void ask(void) {
    ASK_FOLDED("StrStrIA.empty", "ab", "");
    ASK_ANSI("StrStrA", "ab", "b");
    ASK_FOLDED("StrStrIA", "ab", "b");
}
