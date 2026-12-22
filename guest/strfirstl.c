/* 終わりが初めを指す StrRStrIA が初めのときの、初めての準備 (guest/strfirst.h)。 */
#include "strfirst.h"

static void ask(void) {
    answer("StrRStrIA.start", StrRStrIA(ansi_path, ansi_path, "b") != NULL);
    ASK_ANSI("StrStrA", "ab", "b");
    ASK_FOLDED("StrStrIA", "ab", "b");
}
