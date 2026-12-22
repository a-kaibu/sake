/*
 * msvcrt.dll の _snwprintf と swprintf_s の書式の字。行の形は printletter.h。
 */
#define NAME "wcsprintletter"
#define UNIT unsigned short
#define SNPRINT _snwprintf
#define SPRINT_S swprintf_s
#include "printletter.h"
