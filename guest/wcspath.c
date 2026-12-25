/* msvcrt.dll の _wsplitpath・_wsplitpath_s。行の形は pathparts.h。 */
#define NAME "wcspath"
#define UNIT unsigned short
#define SPLIT _wsplitpath
#define SPLIT_S _wsplitpath_s
#define MAKE _wmakepath
#define MAKE_S _wmakepath_s
#include "pathparts.h"
