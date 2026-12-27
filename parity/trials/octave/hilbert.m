function z = hilbert(x)
% The analytic signal by the discrete Fourier transform of the whole signal.
n = length(x);
h = zeros(size(x));
h(1) = 1;
if mod(n, 2) == 0
  h(2:n/2) = 2;
  h(n/2+1) = 1;
else
  h(2:(n+1)/2) = 2;
end
z = ifft(fft(x) .* h);
end
