/* Classes of characters as Praat has them (kar/wctype_portable.h). Part of Parla. */
#include <wchar.h>

int iswalpha_portable (wint_t character);
int iswalnum_portable (wint_t character);
int iswpunct_portable (wint_t character);
int iswdigit_portable (wint_t character);
int iswspace_portable (wint_t character);
int iswlower_portable (wint_t character);
int iswupper_portable (wint_t character);
