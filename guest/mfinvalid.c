/* 待つ x87 の例外 (#MF、guest/mf.h): 無効な演算 (SF は無し、ほかの例外も全て)を待たせて FWAIT を始め、STATUS_FLOAT_INVALID_OPERATION で終わる。 */
#define MF_FLAGS 0x3F
#include "mf.h"
