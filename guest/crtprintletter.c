/*
 * msvcrt.dll の _snprintf と sprintf_s の書式の字。行の形は printletter.h。
 */
#define NAME "crtprintletter"
#define UNIT char
#define SNPRINT _snprintf
#define SPRINT_S sprintf_s
#include "printletter.h"
