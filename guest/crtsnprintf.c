/*
 * msvcrt.dll の _snprintf・_vsnprintf・sprintf_s・vsprintf_s・_snprintf_s・_vsnprintf_s・_scprintf・_vscprintf。行の形は safeprint.h。
 */
#define NAME "crtsnprintf"
#define UNIT char
#define SNPRINT _snprintf
#define VSNPRINT _vsnprintf
#define SPRINT_S sprintf_s
#define VSPRINT_S vsprintf_s
#define SNPRINT_S _snprintf_s
#define VSNPRINT_S _vsnprintf_s
#define SCPRINT _scprintf
#define VSCPRINT _vscprintf
#include "safeprint.h"
