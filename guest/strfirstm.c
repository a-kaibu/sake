/* 初めの字の無い StrStrW が初めのときの、初めての準備 (guest/strfirst.h)。 */
#include "strfirst.h"

static void ask(void) {
    answer("StrStrW.missing", StrStrW(WIDE, WIDE_C) != NULL);
    answer("StrStrW.nothing", StrStrW(WIDE_NOTHING, WIDE_B) != NULL);
    answer("StrStrW.empty", StrStrW(WIDE, WIDE_NOTHING) != NULL);
    ASK_WIDE();
}
