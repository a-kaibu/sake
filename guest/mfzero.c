/* 待つ x87 の例外 (#MF、guest/mf.h): 0 での割り算と、それより後の順位の例外を待たせて FWAIT を始め、STATUS_FLOAT_DIVIDE_BY_ZERO で終わる。 */
#define MF_FLAGS 0x3E
#include "mf.h"
