/* PathRemoveFileSpecW が初めのときの、初めての準備 (guest/strfirst.h)。 */
#include "strfirst.h"

static void ask(void) {
    ASK_WIDE_PATH();
    ASK_ANSI("StrStrA", "ab", "b");
    ASK_FOLDED("StrStrIA", "ab", "b");
    ASK_PATH();
}
