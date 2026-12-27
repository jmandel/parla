% The lab's tools on /work/whole: a session with trials/ whose settings and marks are to be used.
warning('off', 'all');
save_default_options('-v7');
addpath(genpath('/work/free-speech'));
addpath('/work/wave_viewer', '/parity/octave');
session = '/work/whole';
load([session '/data.mat']);
for i = 1:numel(data)
  if isinteger(data(i).signalIn), data(i).signalIn = double(data(i).signalIn) / 32768; end
end
save([session '/data.mat'], 'data');
waverunner(session, [], [], 0);
gen_dataVals_from_wave_viewer(session, 'trials', 0);
