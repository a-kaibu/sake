/*
 * msvcrt.dll の _snwprintf と swprintf_s の書式の読み取り。行の形は printgrid.h。
 */
#define NAME "wcsprintgrid"
#define UNIT unsigned short
#define SNPRINT _snwprintf
#define SPRINT_S swprintf_s
#include "printgrid.h"
