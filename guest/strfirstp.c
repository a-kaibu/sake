/* PathRemoveFileSpecA が初めのときの、初めての準備 (guest/strfirst.h)。 */
#include "strfirst.h"

static void ask(void) {
    ASK_PATH();
    ASK_ANSI("StrStrA", "ab", "a");
    ASK_FOLDED("StrStrIA", "ab", "c");
}
