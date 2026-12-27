//! Praat's text file for a Pitch (Pitch_def.h, by Paul Boersma): what "Save as text file" and "Save as short text file"
//! write, and what "Read from file" reads.
use super::{Candidate, Pitch, PitchFrame};
use crate::{
    textgrid::{number, praat_text, Reader},
    Error, Result, Sampled,
};
use std::fmt::Write;

impl Pitch {
    /// `short` leaves out the names, and takes a quarter of the space.
    pub fn to_praat(&self, short: bool) -> String {
        let mut out = String::from("File type = \"ooTextFile\"\nObject class = \"Pitch 1\"\n\n");
        let mut line = |indent: usize, name: &str, value: Option<f64>| {
            // Writing to a string cannot fail.
            let _ = match (short, value) {
                (true, None) => Ok(()),
                (true, Some(x)) => writeln!(out, "{}", number(x)),
                // Praat ends the title of a list with a space.
                (false, None) if name.ends_with("[]") => writeln!(out, "{:indent$}{name}: ", ""),
                (false, None) => writeln!(out, "{:indent$}{name}:", ""),
                (false, Some(x)) => writeln!(out, "{:indent$}{name} = {} ", "", number(x)),
            };
        };
        let Sampled {
            xmin,
            xmax,
            nx,
            dx,
            x1,
        } = self.axis;
        line(0, "xmin", Some(xmin));
        line(0, "xmax", Some(xmax));
        line(0, "nx", Some(nx as f64));
        line(0, "dx", Some(dx));
        line(0, "x1", Some(x1));
        line(0, "ceiling", Some(self.ceiling));
        line(0, "maxnCandidates", Some(self.max_candidates as f64));
        line(0, "frames []", None);
        for (i, frame) in self.frames.iter().enumerate() {
            line(4, &format!("frames [{}]", i + 1), None);
            line(8, "intensity", Some(frame.intensity));
            line(8, "nCandidates", Some(frame.candidates.len() as f64));
            line(8, "candidates []", None);
            for (k, candidate) in frame.candidates.iter().enumerate() {
                line(12, &format!("candidates [{}]", k + 1), None);
                line(16, "frequency", Some(candidate.frequency));
                line(16, "strength", Some(candidate.strength));
            }
        }
        out
    }

    /// Long or short.
    pub fn from_praat(bytes: &[u8]) -> Result<Pitch> {
        let text = praat_text(bytes, "Pitch")?;
        let mut r = Reader::new(&text);
        r.header("Pitch")?;
        let (xmin, xmax) = (r.real("the start time")?, r.real("the end time")?);
        let nx = r.count("the number of frames")?;
        let (dx, x1) = (
            r.real("the time step")?,
            r.real("the time of the first frame")?,
        );
        let ceiling = r.real("the ceiling")?;
        let max_candidates = r.count("the number of candidates")?;
        if !(xmin < xmax && nx > 0 && dx > 0.0) {
            return Err(Error::Format {
                message: "The times of this Pitch file are not valid.".into(),
                line: None,
            });
        }
        // Counts come from the file, so they never reserve memory: a wrong one runs into the end of the file.
        let mut frames = Vec::new();
        for _ in 0..nx {
            let intensity = r.real("the intensity of a frame")?;
            let mut candidates = Vec::new();
            for _ in 0..r.count("the number of candidates of a frame")? {
                candidates.push(Candidate {
                    frequency: r.real("the frequency of a candidate")?,
                    strength: r.real("the strength of a candidate")?,
                });
            }
            if candidates.is_empty() {
                return r.fail("A frame has no candidates");
            }
            frames.push(PitchFrame {
                intensity,
                candidates,
            });
        }
        Ok(Pitch {
            axis: Sampled {
                xmin,
                xmax,
                nx,
                dx,
                x1,
            },
            ceiling,
            max_candidates,
            frames,
        })
    }
}
