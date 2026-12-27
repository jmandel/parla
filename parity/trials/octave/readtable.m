function t = readtable(name, varargin)
% A struct with one column of numbers per column of the file; what is not a number is NaN.
if any(strcmp(varargin, ',')), separator = ','; else, separator = "\t"; end
lines = strsplit(strtrim(fileread(name)), "\n");
names = strsplit(strtrim(lines{1}), separator);
values = cellfun(@(l) cellfun(@str2double, strsplit(l, separator)), lines(2:end), 'UniformOutput', false);
values = vertcat(values{:});
for i = 1:numel(names)
  t.(names{i}) = values(:, i);
end
end
