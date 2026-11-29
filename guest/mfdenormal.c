/* 待つ x87 の例外 (#MF、guest/mf.h): 非正規化数の相手と、それより後の順位の例外を待たせて FWAIT を始め、STATUS_FLOAT_INVALID_OPERATION で終わる (Windows は非正規化数の相手を無効な演算と同じ番号にする)。 */
#define MF_FLAGS 0x3A
#include "mf.h"
