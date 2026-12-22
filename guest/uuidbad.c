/* rpcrt4 の初期化を、最初に呼ぶ 読めない文字列の UuidFromStringA が起こすか (guest/uuidstart.h)。 */
#define FIRST UuidFromStringA("0", &id)
#include "uuidstart.h"
