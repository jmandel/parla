# TinyASR

A speech recogniser by dkaraush and contributors, GPL-3.0-or-later: https://github.com/dkaraush/tinyasr, commit
`39021c5372df3d311c9968583c60331e03ab097b`. `web/scripts/build-transcribe.sh` fetches its weights by address and checksum.

Changed, each with a comment "parla":

- without tinylid (which language is spoken) and without the C interface;
- `ignore_turns`: it no longer asks at every pause whether the speaker has finished. That took two thirds of the time of 10 s of speech and
  changed the word errors by less than their range;
- a word also tells the log-probability of its least certain piece. In the beam search that is the probability among the pieces, given that one comes at
  this moment: hesitating about the moment is not doubt about the word.
