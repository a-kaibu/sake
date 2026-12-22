/* rpcrt4 の初期化を、最初に呼ぶ UuidToStringW が起こすか (guest/uuidstart.h)。 */
#define FIRST UuidToStringW(&id, &units)
#include "uuidstart.h"
