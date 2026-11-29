/* 待つ x87 の例外 (#MF、guest/mf.h): 下位桁あふれと不正確を待たせて FWAIT を始め、STATUS_FLOAT_UNDERFLOW で終わる。 */
#define MF_FLAGS 0x30
#include "mf.h"
