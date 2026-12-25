#include "internal.h"

/* ---- 道を部分に分ける関数と組み立てる関数 (_splitpath・_makepath の仲間) ----------------------- */

/* 部分の番号。装置・場所・名前・拡張子の順。 */
enum { DRIVE_PART, PLACE_PART, NAME_PART, KIND_PART, PART_COUNT };

#include "bytes.h"
#include "path.h"
#include "unnamed.h"
#include "units.h"
#include "path.h"
#include "unnamed.h"
