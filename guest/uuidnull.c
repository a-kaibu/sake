/* rpcrt4 の初期化を、最初に呼ぶ NULL の UuidFromStringA が起こすか (guest/uuidstart.h)。 */
#define FIRST UuidFromStringA(NULL, &id)
#include "uuidstart.h"
