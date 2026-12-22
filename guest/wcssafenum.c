/*
 * msvcrt.dll の _itow_s・_ltow_s・_ultow_s・_i64tow_s・_ui64tow_s。行の形は safedigits.h。
 */
#define NAME "wcssafenum"
#define UNIT unsigned short
#define INT_S _itow_s
#define LONG_S _ltow_s
#define ULONG_S _ultow_s
#define I64_S _i64tow_s
#define U64_S _ui64tow_s
#include "safedigits.h"
