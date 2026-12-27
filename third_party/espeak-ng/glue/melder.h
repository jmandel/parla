/*
	The few things that Praat's copy of eSpeak NG takes from Praat's own library, so that its source can stay
	unchanged. Part of Parla (GPL-3.0-or-later). Names and behaviour follow Praat (melder/, dwsys/FileInMemory.cpp).
*/
#ifndef PARLA_MELDER_H
#define PARLA_MELDER_H

#include <stddef.h>
#include <stdint.h>
#include <sys/stat.h>

typedef intptr_t integer;
typedef const char *conststring8;

/* Ends this synthesis: an exception, or in WebAssembly the end of the instance. */
[[noreturn]] void parla_fail (const char *message);

#define Melder_assert(condition) \
	do { if (! (condition)) parla_fail ("Assertion failed: " #condition); } while (0)
#define Melder_throw(...)  parla_fail ("eSpeak NG found an error in its data.")
#define Melder_crash(...)  parla_fail ("eSpeak NG met an unknown kind of marker.")
#define trace(...)  ((void) 0)
#define my  me ->

/* All strings are UTF-8 here. */
inline const char *Melder_peek8to32_u (const char *string) { return string; }
inline const char *Melder_peek32to8_fileSystem (const char *string) { return string; }

enum class kMelder_string { STARTS_WITH };
bool Melder_stringMatchesCriterion (const char *string, kMelder_string, const char *criterion, bool caseSensitive);

struct MelderString {
	integer length;
	char string [400];
};
void MelderString_copy (MelderString *me, const char *string);
void MelderString_appendCharacter (MelderString *me, char character);

#endif
