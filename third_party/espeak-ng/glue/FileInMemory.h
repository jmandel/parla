/* Reading eSpeak's data from memory: the part of Praat's dwsys/FileInMemory.h that eSpeak uses. Part of Parla. */
#ifndef PARLA_FILE_IN_MEMORY_H
#define PARLA_FILE_IN_MEMORY_H

#include "melder.h"

struct structFileInMemory {
	struct Name {
		const char *characters;
		const char *get () const { return characters; }
	} string;
	const unsigned char *data;
	integer size;
	integer position;
	bool atEnd;
};
typedef structFileInMemory *FileInMemory;

/* Counts from 1, as in Praat. */
struct structFileInMemorySet {
	integer size;
	struct Files {
		structFileInMemory *files;
		FileInMemory operator[] (integer i) const { return & files [i - 1]; }
	} at;
};
typedef structFileInMemorySet *FileInMemorySet;

FileInMemory FileInMemory_fopen (FileInMemory me, const char *mode);
FileInMemory FileInMemorySet_fopen (FileInMemorySet me, const char *name, const char *mode);
int FileInMemory_fclose (FileInMemory me);
int FileInMemory_fseek (FileInMemory me, integer offset, int origin);
char *FileInMemory_fgets (char *buffer, int size, FileInMemory me);
size_t FileInMemory_fread (void *buffer, size_t size, size_t count, FileInMemory me);
int FileInMemory_fgetc (FileInMemory me);
int FileInMemorySet_stat (FileInMemorySet me, const char *path, struct stat *status);

#endif
