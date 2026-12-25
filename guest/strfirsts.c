/* 続きの字の違う StrStrA が初めのときの、初めての準備 (guest/strfirst.h)。 */
#include "strfirst.h"

static void ask(void) {
    ASK_ANSI("StrStrA.short", "a", "ab");
    ASK_FOLDED("StrStrIA", "ab", "b");
}
