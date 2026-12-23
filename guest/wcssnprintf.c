/*
 * msvcrt.dll の _snwprintf・_vsnwprintf・swprintf_s・vswprintf_s・_snwprintf_s・_vsnwprintf_s・_scwprintf・_vscwprintf。行の形は safeprint.h。
 */
#define NAME "wcssnprintf"
#define UNIT unsigned short
#define SNPRINT _snwprintf
#define VSNPRINT _vsnwprintf
#define SPRINT_S swprintf_s
#define VSPRINT_S vswprintf_s
#define SNPRINT_S _snwprintf_s
#define VSNPRINT_S _vsnwprintf_s
#define SCPRINT _scwprintf
#define VSCPRINT _vscwprintf
#include "safeprint.h"
