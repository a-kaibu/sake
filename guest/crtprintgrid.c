/*
 * msvcrt.dll の _snprintf と sprintf_s の書式の読み取り。行の形は printgrid.h。
 */
#define NAME "crtprintgrid"
#define UNIT char
#define SNPRINT _snprintf
#define SPRINT_S sprintf_s
#include "printgrid.h"
