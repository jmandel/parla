warning('off', 'all');
save_default_options('-v7'); % as MATLAB does
addpath(genpath('/work/free-speech'));
addpath('/work/wave_viewer', '/work/rules', '/parity/octave');
session = '/work/session';
mkdir(session); mkdir([session '/trials']);
fs = 16000;

% file, from (s), to (s), peak level, order, pre-emphasis, threshold, window, user events, good
cases = {
  'sentence_male',   0.20, 0.95, 0.5,  13,  0,    0.0271, 'more narrowband', [],          1
  'sentence_male',   1.00, 1.70, 0.5,  11,  0,    0.0271, 'more narrowband', [0.2 0.45],  1
  'sentence_female', 0.10, 0.80, 0.4,  9,  -0.3,  0.02,   'more narrowband', [0.25],      1
  'sentence_female', 0.70, 1.40, 0.6,  10,  0.6,  0.01,   'narrowband',      [0.5 0.15],  1
  'voice_high',      0.00, 0.60, 0.3,  8,   1.5,  0.05,   'more narrowband', [],          1
  'voice_low',       0.10, 0.75, 1.0,  17,  0,    0.0271, 'less narrowband', [0.1 0.6],   1
  'voice_creaky',    0.00, 0.60, 0.4,  12,  0,    0.1,    'more narrowband', [0.2 0.3 0.5], 1
  'voice_low',       0.00, 0.50, 0.02, 14,  0,    0.0271, 'more narrowband', [],          1
  'sentence_male',   0.90, 1.50, 0.5,  13,  0,    0.0271, 'more narrowband', [0.2 0.4],   0
  'sentence_female', 0.30, 0.95, 0.5,  20, -1.25, 0.003,  'more narrowband', [],          1
};
n = rows(cases);
words = {'bed', 'dad', 'heed'};
vowels = {'EH', 'AE', 'IY'};
expt.name = 'comparison'; expt.snum = 'sp001'; expt.gender = 'female'; expt.ntrials = n;
expt.words = words; expt.vowels = vowels; expt.conds = {'baseline', 'hold'};
expt.allWords = mod(0:n-1, 3) + 1; expt.allVowels = expt.allWords; expt.allConds = 1 + ((1:n) > 5);
expt.listWords = words(expt.allWords); expt.listVowels = vowels(expt.allVowels); expt.listConds = expt.conds(expt.allConds);
expt.shiftMags = 125 * ((1:n) > 5); expt.shiftAngles = zeros(1, n);
expt.timing.stimdur = 0.7;
for i = 1:n
  c = cases(i, :);
  [y, rate] = audioread(['/audio/' c{1} '.wav']);
  y = y(:, 1);
  t = (c{2}:1/fs:c{3})';
  y = interp1((0:length(y)-1)' / rate, y, t, 'linear', 0);
  data(i).signalIn = round(y / max(abs(y)) * c{4} * 32768) / 32768;
  data(i).fmts = zeros(3, 4);
  data(i).params = struct('sr', fs, 'frameLen', 32);
  p = get_sigproc_defaults(struct('nlpc', c{5}, 'preemph', c{6}, 'ampl_thresh4voicing', c{7}, 'ms_framespec_form', c{8}));
  e = struct('is_good_trial', c{10});
  if ~isempty(c{9})
    e.user_event_times = c{9};
    e.user_event_names = arrayfun(@(k) sprintf('uev%d', k), 1:numel(c{9}), 'UniformOutput', false);
  end
  trialparams = struct('sigproc_params', p, 'event_params', e);
  sigmat = struct();
  save('-v7', sprintf('%s/trials/%d.mat', session, i), 'sigmat', 'trialparams');
end
sigproc_params = get_sigproc_defaults(struct('ms_framespec_form', 'more narrowband', 'nlpc', 11));
save('-v7', [session '/expt.mat'], 'expt');
save('-v7', [session '/data.mat'], 'data');
save('-v7', [session '/wave_viewer_params.mat'], 'sigproc_params');

waverunner(session, [], [], 0);
gen_dataVals_from_wave_viewer(session, 'trials', 0);

load([session '/dataVals.mat']);
U.warnText = 0; U.warnPanel = 0;
U.sigs2plot = {'f1', 'f2'}; U.nSigs = 2; U.dataVals = dataVals; U.expt = expt;
U.errorParams = struct('shortThresh', 0.1, 'longThresh', 1, 'jumpThresh', 200, 'fishyThresh', [200 1100], ...
  'lateThresh_ratio', 0.96, 'lateThresh_absolute', 1.5);
errors = get_dataVals_errors(U, dataVals);
save('-v7', [session '/errors.mat'], 'errors');
disp(errors);

% The amplitude is most of the size: keep it whole in two trials. dataVals has the vowels of all.
for i = 3:n
  name = sprintf('%s/trials/%d.mat', session, i);
  load(name);
  sigmat = rmfield(sigmat, {'ampl', 'ampl_taxis'});
  save('-v7', name, 'sigmat', 'trialparams');
end
