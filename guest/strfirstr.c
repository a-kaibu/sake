/* StrRStrIA が初めのときの、初めての準備 (guest/strfirst.h)。 */
#include "strfirst.h"

static void ask(void) {
    ASK_LAST("StrRStrIA", "ab", "c");
    ASK_ANSI("StrStrA", "ab", "b");
    ASK_FOLDED("StrStrIA", "ab", "b");
}
