/*
	Speaks a text as Praat 7.0.04 does and collects the samples and the times of the words and phones:
	SpeechSynthesizer_generateSynthesisData and synthCallback in dwtools/SpeechSynthesizer.cpp, by David Weenink
	and Paul Boersma. Also eSpeak's data files, which are in memory. Part of Parla (GPL-3.0-or-later).

	eSpeak keeps everything in global variables, so there can be one synthesis at a time.
*/
#include "espeak__config.h"

#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <wchar.h>

#include "espeak_ng.h"
#include "speak_lib.h"
#include "espeak_praat.h"
#include "klatt.h"
#include "synthdata.h"
#include "synthesize.h"
#include "translate.h"
#include "voice.h"
#include "wavegen.h"

#ifdef __wasm__
	#include <time.h>
	#define EXPORT(name)  extern "C" __attribute__ ((export_name (#name)))
	#define TRY  {
	#define CATCH(value)  }
	/*
		The module gets nothing from its host: no clock, no files, no output. These take the place of functions of the
		C library that would ask the host.
	*/
	extern "C" {
		time_t time (time_t *) { return 0; }
		char *tmpnam (char *) { return nullptr; }
		int remove (const char *) { return -1; }
		#define REFUSE(name, ...)  int32_t __imported_wasi_snapshot_preview1_##name (__VA_ARGS__) { return 8; }
		REFUSE (fd_close, int32_t)
		REFUSE (fd_fdstat_get, int32_t, int32_t)
		REFUSE (fd_prestat_get, int32_t, int32_t)
		REFUSE (fd_prestat_dir_name, int32_t, int32_t, int32_t)
		REFUSE (fd_seek, int32_t, int64_t, int32_t, int32_t)
		REFUSE (fd_write, int32_t, int32_t, int32_t, int32_t)
		REFUSE (random_get, int32_t, int32_t)
		[[noreturn]] void __imported_wasi_snapshot_preview1_proc_exit (int32_t) { __builtin_trap (); }
	}
	[[noreturn]] void parla_fail (const char *) { __builtin_trap (); }
#else
	#define EXPORT(name)  extern "C"
	#define TRY  try {
	#define CATCH(value)  } catch (...) { return value; }
	struct Failure {};
	void parla_fail (const char *) { throw Failure (); }
#endif

/* `fopen` has this name in all of eSpeak's source, so that it never opens a real file, such as "./data/config". */
extern "C" FILE *parla_no_file (const char *, const char *) { return nullptr; }

template <typename T> struct List {
	T *items;
	size_t size, capacity;
	T *add (size_t n) {
		if (size + n > capacity) {
			const size_t wanted = 2 * (size + n);
			T *larger = static_cast <T *> (realloc (items, wanted * sizeof (T)));
			if (! larger)
				parla_fail ("Out of memory.");
			items = larger;
			capacity = wanted;
		}
		T *added = items + size;
		size += n;
		return added;
	}
};

/*
	The data files, sorted by name as in Praat.
*/

static List <structFileInMemory> files;
static structFileInMemorySet theFiles;

FileInMemorySet theEspeakPraatFileInMemorySet () {
	theFiles.size = (integer) files.size;
	theFiles.at.files = files.items;
	return & theFiles;
}

/* The first dictionary that eSpeak looked for and did not find. */
static char missing [100];

static FileInMemory find (const char *name) {
	for (size_t i = 0; i < files.size; i ++)
		if (strcmp (files.items [i].string.characters, name) == 0)
			return & files.items [i];
	return nullptr;
}

FileInMemory FileInMemory_fopen (FileInMemory me, const char *) {
	my position = 0;
	my atEnd = false;
	return me;
}

FileInMemory FileInMemorySet_fopen (FileInMemorySet, const char *name, const char *mode) {
	const FileInMemory file = find (name);
	if (file)
		return FileInMemory_fopen (file, mode);
	const size_t length = strlen (name);
	if (! missing [0] && length > 5 && strcmp (name + length - 5, "_dict") == 0)
		snprintf (missing, sizeof missing, "%s", name);
	errno = ENOENT;
	return nullptr;
}

int FileInMemory_fclose (FileInMemory) { return 0; }

int FileInMemory_fseek (FileInMemory me, integer offset, int origin) {
	const integer position = offset + ( origin == SEEK_SET ? 0 : origin == SEEK_CUR ? my position : my size );
	if (position < 0)
		return -1;
	my position = position;
	my atEnd = false;
	return 0;
}

char *FileInMemory_fgets (char *buffer, int size, FileInMemory me) {
	if (size <= 1 || my atEnd)
		return nullptr;
	int n = 0;
	while (n < size - 1 && my position < my size) {
		buffer [n ++] = (char) my data [my position ++];
		if (buffer [n - 1] == '\n')
			break;
	}
	buffer [n] = '\0';
	/* As in Praat, a line that ends without a newline is the last one, even if only the buffer was full. */
	my atEnd = n == 0 || buffer [n - 1] != '\n';
	return n > 0 ? buffer : nullptr;
}

size_t FileInMemory_fread (void *buffer, size_t size, size_t count, FileInMemory me) {
	const size_t left = my position < my size ? (size_t) (my size - my position) : 0;
	const size_t wanted = size * count;
	const size_t bytes = wanted < left ? wanted : left;
	if (bytes < wanted)
		my atEnd = true;
	if (bytes == 0)
		return 0;
	memcpy (buffer, my data + my position, bytes);
	my position += (integer) bytes;
	return bytes / size;
}

int FileInMemory_fgetc (FileInMemory me) {
	if (my position >= my size) {
		my atEnd = true;
		return EOF;
	}
	return my data [my position ++];
}

int FileInMemorySet_stat (FileInMemorySet, const char *path, struct stat *status) {
	if (const FileInMemory file = find (path)) {
		status -> st_mode = S_IFREG;
		status -> st_size = file -> size;
		return 0;
	}
	errno = ENOENT;
	return 1;
}

bool Melder_stringMatchesCriterion (const char *string, kMelder_string, const char *criterion, bool) {
	return strncmp (string, criterion, strlen (criterion)) == 0;
}

void MelderString_copy (MelderString *me, const char *string) {
	my length = snprintf (my string, sizeof my string, "%s", string);
	if (my length >= (integer) sizeof my string)
		parla_fail ("A path is too long.");
}

void MelderString_appendCharacter (MelderString *me, char character) {
	if (my length + 1 >= (integer) sizeof my string)
		parla_fail ("A path is too long.");
	my string [my length ++] = character;
	my string [my length] = '\0';
}

/*
	What the synthesis gives.
*/

struct Event {
	int32_t type;
	int32_t textPosition;   // in characters, from 1
	int32_t milliseconds;
	int32_t sample;
	char name [8];   // of a phone, in UTF-8; without a zero byte if it is that long
};

static List <short> samples;
static List <Event> events;
static int sampleRate;

static int callback (short *wave, int numberOfSamples, espeak_EVENT *event) {
	if (! wave)
		return 1;
	for (; event -> type != espeakEVENT_LIST_TERMINATED; event ++) {
		if (event -> type == espeakEVENT_SAMPLERATE) {
			sampleRate = event -> id.number;
			continue;
		}
		Event *mine = events.add (1);
		mine -> type = event -> type;
		mine -> textPosition = event -> text_position;
		mine -> milliseconds = event -> audio_position;
		mine -> sample = event -> sample;
		memset (mine -> name, 0, sizeof mine -> name);
		if (event -> type == espeakEVENT_PHONEME)
			memcpy (mine -> name, event -> id.string, sizeof mine -> name);
	}
	if (numberOfSamples > 0)
		memcpy (samples.add ((size_t) numberOfSamples), wave, sizeof (short) * (size_t) numberOfSamples);
	return 0;
}

/*
	The functions for Parla. Pointers stay valid until the next synthesis.
*/

EXPORT (parla_allocate) void *parla_allocate (size_t size) { return malloc (size); }
EXPORT (parla_free) void parla_free (void *memory) { free (memory); }

/* Neither the name nor the data are copied. Returns 0 if all is well. */
EXPORT (parla_add_file) int parla_add_file (const char *name, const unsigned char *data, size_t size) {
	TRY
		files.add (1);
		size_t i = files.size - 1;
		for (; i > 0 && strcmp (files.items [i - 1].string.characters, name) > 0; i --)
			files.items [i] = files.items [i - 1];
		files.items [i] = structFileInMemory { { name }, data, (integer) size, 0, false };
		return 0;
	CATCH (1)
}

/*
	What eSpeak remembers of earlier texts goes on in the next one, above all where it was in a table of variations of
	the pitch. So a text sounds slightly different each time. From here on, all is as after Praat has started.
	All of eSpeak's variables were compared for this; those that this does not reset do not change what follows.
*/
EXPORT (parla_restart) void parla_restart () {
	WavegenRestart ();
	KlattRestart ();
	SynthesizeRestart ();
}

/*
	`voice` is a language and a variant, such as "gmw/en-US+f1". `seed` is for the noise in breathy voices, for which
	Praat uses the time in seconds. Returns 0 if all is well, otherwise 1; 2 if a dictionary is missing (see below).
*/
EXPORT (parla_synthesise) int parla_synthesise (const char *voiceName, const char *text, int wordsPerMinute, int pitch, int range,
	int wordGap, int ssml, int phonemeCodes, int ipa, int seed)
{
	TRY
		samples.size = 0;
		events.size = 0;
		sampleRate = 0;
		missing [0] = '\0';
		espeak_ng_InitializePath (nullptr);
		espeak_ng_ERROR_CONTEXT context = nullptr;
		if (espeak_ng_Initialize (& context) != ENS_OK)
			return 1;
		espeak_ng_SetRandSeed (seed);
		option_phoneme_events = espeakINITIALIZE_PHONEME_EVENTS | ( ipa ? espeakINITIALIZE_PHONEME_IPA : 0 );
		espeak_ng_SetParameter (espeakRATE, wordsPerMinute, 0);
		espeak_ng_SetParameter (espeakPITCH, pitch, 0);
		espeak_ng_SetParameter (espeakRANGE, range, 0);
		/*
			As in Praat, whether this succeeds is ignored: eSpeak does not find "ira/fa-Latn", and speaks English.
		*/
		espeak_ng_SetVoiceByName (voiceName);
		espeak_ng_SetParameter (espeakWORDGAP, wordGap, 0);
		espeak_ng_SetParameter (espeakCAPITALS, 0, 0);
		espeak_ng_SetParameter (espeakPUNCTUATION, espeakPUNCT_NONE, 0);
		if (! missing [0]) {
			espeak_ng_InitializeOutput (ENOUTPUT_MODE_SYNCHRONOUS, 2048, nullptr);
			espeak_SetSynthCallback (callback);
			unsigned int identifier = 0;
			const unsigned int flags = espeakCHARS_UTF8 | ( ssml ? espeakSSML : 0 ) | ( phonemeCodes ? espeakPHONEMES : 0 );
			espeak_ng_Synthesize (text, strlen (text) + 1, 0, POS_CHARACTER, 0, flags, & identifier, nullptr);
		}
		espeak_ng_Terminate ();
		return missing [0] ? 2 : 0;
	CATCH (1)
}

EXPORT (parla_sample_rate) int parla_sample_rate () { return sampleRate; }
EXPORT (parla_samples) const short *parla_samples () { return samples.items; }
EXPORT (parla_number_of_samples) size_t parla_number_of_samples () { return samples.size; }
EXPORT (parla_events) const Event *parla_events () { return events.items; }
EXPORT (parla_number_of_events) size_t parla_number_of_events () { return events.size; }
EXPORT (parla_missing) const char *parla_missing () { return missing; }
