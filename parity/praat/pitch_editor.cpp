/* pitch_editor.cpp
	Praat 7.0.04 with five more commands for a selected Pitch: those of its PitchEditor, which only a person with a window
	can give. They call Praat's own functions. Where the editor has the code itself (foned/PitchArea.cpp, Copyright (C)
	1992-2025 Paul Boersma), that code is copied here. See build.sh.

	This code is free software; you can redistribute it and/or modify it under the terms of the GNU General Public License
	as published by the Free Software Foundation; either version 3 of the License, or (at your option) any later version.
*/
#include "praatM.h"
#include "Pitch.h"

FORM (MODIFY_Pitch_step, U"Pitch: Step", nullptr) {
	REAL (tmin, U"left Time range (s)", U"0.0")
	REAL (tmax, U"right Time range (s)", U"0.0")
	POSITIVE (step, U"Step", U"2.0")
	OK
DO
	MODIFY_EACH (Pitch)
		Pitch_step (me, step, 0.1, tmin, tmax);
	MODIFY_EACH_END
}

FORM (MODIFY_Pitch_unvoice, U"Pitch: Unvoice", nullptr) {
	REAL (tmin, U"left Time range (s)", U"0.0")
	REAL (tmax, U"right Time range (s)", U"0.0")
	OK
DO
	MODIFY_EACH (Pitch)
		const integer ileft = Melder_clippedLeft (1_integer, Sampled_xToHighIndex (me, tmin));
		const integer iright = Melder_clippedRight (Sampled_xToLowIndex (me, tmax), my nx);
		for (integer iframe = ileft; iframe <= iright; iframe ++) {
			const Pitch_Frame frame = & my frames [iframe];
			for (integer cand = 1; cand <= frame -> nCandidates; cand ++)
				if (frame -> candidates [cand]. frequency == 0.0)
					std::swap (frame -> candidates [1], frame -> candidates [cand]);
		}
	MODIFY_EACH_END
}

/* What a click does: `v_mouse` finds the candidate nearest to the click and swaps it with the first. */
FORM (MODIFY_Pitch_choose, U"Pitch: Choose candidate", nullptr) {
	NATURAL (frameNumber, U"Frame number", U"1")
	REAL (frequency, U"Frequency (Hz)", U"0.0")
	OK
DO
	MODIFY_EACH (Pitch)
		my checkIndex (frameNumber);
		const Pitch_Frame bestFrame = & my frames [frameNumber];
		double minimumDf = 1e30;
		integer bestCandidate = -1;
		for (integer icand = 1; icand <= bestFrame -> nCandidates; icand ++) {
			const double df = frequency - bestFrame -> candidates [icand]. frequency;
			if (fabs (df) < minimumDf) {
				minimumDf = fabs (df);
				bestCandidate = icand;
			}
		}
		if (bestCandidate != -1)
			std::swap (bestFrame -> candidates [1], bestFrame -> candidates [bestCandidate]);
	MODIFY_EACH_END
}

FORM (MODIFY_Pitch_changeCeiling, U"Pitch: Change ceiling", nullptr) {
	POSITIVE (ceiling, U"Ceiling (Hz)", U"600.0")
	OK
DO
	MODIFY_EACH (Pitch)
		Pitch_setCeiling (me, ceiling);
	MODIFY_EACH_END
}

FORM (MODIFY_Pitch_pathFinder, U"Pitch: Path finder", nullptr) {
	REAL (silenceThreshold, U"Silence threshold", U"0.03")
	REAL (voicingThreshold, U"Voicing threshold", U"0.45")
	REAL (octaveCost, U"Octave cost", U"0.01")
	REAL (octaveJumpCost, U"Octave-jump cost", U"0.35")
	REAL (voicedUnvoicedCost, U"Voiced/unvoiced cost", U"0.14")
	POSITIVE (ceiling, U"Ceiling (Hz)", U"600.0")
	BOOLEAN (pullFormants, U"Pull formants", false)
	OK
DO
	MODIFY_EACH (Pitch)
		Pitch_pathFinder (me, silenceThreshold, voicingThreshold,
				octaveCost, octaveJumpCost, voicedUnvoicedCost, ceiling, pullFormants);
	MODIFY_EACH_END
}

int main (int argc, char *argv []) {
	try {
		praat_init (U"Praat", U"7.0.04", 70004, 2026, 11, 25, U"paul.boersma", U"uva.nl", argc, argv);
		INCLUDE_LIBRARY (praat_uvafon_init)
		praat_addAction1 (classPitch, 0, U"Step...", nullptr, 0, MODIFY_Pitch_step);
		praat_addAction1 (classPitch, 0, U"Unvoice...", nullptr, 0, MODIFY_Pitch_unvoice);
		praat_addAction1 (classPitch, 0, U"Choose candidate...", nullptr, 0, MODIFY_Pitch_choose);
		praat_addAction1 (classPitch, 0, U"Change ceiling...", nullptr, 0, MODIFY_Pitch_changeCeiling);
		praat_addAction1 (classPitch, 0, U"Path finder...", nullptr, 0, MODIFY_Pitch_pathFinder);
		praat_run ();
	} catch (MelderError) {
		Melder_flushError (U"Praat stopped.");
	}
	return 0;
}
