function y = round(x, digits)
% MATLAB's has a number of decimals.
if nargin < 2, digits = 0; end
y = builtin('round', x * 10^digits) / 10^digits;
end
