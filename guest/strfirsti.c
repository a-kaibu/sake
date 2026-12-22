/* StrStrIA が初めのときの、初めての準備 (guest/strfirst.h)。 */
#include "strfirst.h"

static void ask(void) {
    ASK_ANSI("StrStrA.nothing", "", "a");
    ASK_FOLDED("StrStrIA", "ab", "c");
    ASK_ANSI("StrStrA.empty", "ab", "");
    ASK_ANSI("StrStrA", "ab", "a");
    ASK_PATH();
}
