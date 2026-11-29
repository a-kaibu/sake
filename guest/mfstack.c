/* 待つ x87 の例外 (#MF、guest/mf.h): 無効な演算と SF (全ての例外も)を待たせて FWAIT を始め、STATUS_FLOAT_STACK_CHECK で終わる。 */
#define MF_FLAGS 0x7F
#include "mf.h"
