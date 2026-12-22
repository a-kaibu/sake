/* rpcrt4 の初期化を、最初に呼ぶ UuidCreate が起こすか (guest/uuidstart.h)。 */
#define FIRST UuidCreate(&id)
#include "uuidstart.h"
