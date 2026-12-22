/* 続きの字も同じ StrStrA が初めのときの、初めての準備 (guest/strfirst.h)。 */
#include "strfirst.h"

static void ask(void) {
    ASK_ANSI("StrStrA.same", "ab", "ab");
    ASK_ANSI("StrStrA.short", "a", "ab");
    ASK_FOLDED("StrStrIA", "ab", "b");
}
