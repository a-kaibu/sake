/*
 * msvcrt.dll の wcscpy_s・wcscat_s・wcsncpy_s・wcsncat_s・wcstok_s。行の形は safetext.h。
 */
#define NAME "wcssafe"
#define UNIT unsigned short
#define COPY wcscpy_s
#define CAT wcscat_s
#define COPY_N wcsncpy_s
#define CAT_N wcsncat_s
#define TOKEN wcstok_s
#include "safetext.h"
