/* 待つ x87 の例外 (#MF、guest/mf.h): 不正確だけを待たせて FWAIT を始め、STATUS_FLOAT_INEXACT_RESULT で終わる。 */
#define MF_FLAGS 0x20
#include "mf.h"
