function r = contains(text, patterns)
if ischar(text), text = {text}; end
if ischar(patterns), patterns = {patterns}; end
r = cellfun(@(t) any(cellfun(@(p) ~isempty(strfind(t, p)), patterns)), text);
end
