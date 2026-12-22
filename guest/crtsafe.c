/*
 * msvcrt.dll の strcpy_s・strcat_s・strncpy_s・strncat_s・strtok_s。行の形は safetext.h。
 */
#define NAME "crtsafe"
#define UNIT char
#define COPY strcpy_s
#define CAT strcat_s
#define COPY_N strncpy_s
#define CAT_N strncat_s
#define TOKEN strtok_s
#include "safetext.h"
