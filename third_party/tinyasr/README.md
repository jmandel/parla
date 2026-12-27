# TinyASR

A speech recogniser by dkaraush and contributors, GPL-3.0-or-later: https://github.com/dkaraush/tinyasr, commit
`39021c5372df3d311c9968583c60331e03ab097b`. `web/scripts/build-transcribe.sh` fetches its weights by address and checksum.

Changed, each with a comment "parla":

- without tinylid (which language is spoken) and without the C interface;
- a word also tells the log-probability of its least certain piece. In the beam search that is the probability among the pieces, given that one comes at
  this moment: hesitating about the moment is not doubt about the word.
