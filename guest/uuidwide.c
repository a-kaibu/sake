/* rpcrt4 の初期化を、最初に呼ぶ UuidFromStringW が起こすか (guest/uuidstart.h)。 */
#define FIRST UuidFromStringW(L"01234567-89ab-cdef-0123-456789abcdef", &id)
#include "uuidstart.h"
