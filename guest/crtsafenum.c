/*
 * msvcrt.dll の _itoa_s・_ltoa_s・_ultoa_s・_i64toa_s・_ui64toa_s。行の形は safedigits.h。
 */
#define NAME "crtsafenum"
#define UNIT char
#define INT_S _itoa_s
#define LONG_S _ltoa_s
#define ULONG_S _ultoa_s
#define I64_S _i64toa_s
#define U64_S _ui64toa_s
#include "safedigits.h"
