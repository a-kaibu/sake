/* 待つ x87 の例外 (#MF、guest/mf.h): 上位桁あふれと、それより後の順位の例外を待たせて FWAIT を始め、STATUS_FLOAT_OVERFLOW で終わる。 */
#define MF_FLAGS 0x38
#include "mf.h"
