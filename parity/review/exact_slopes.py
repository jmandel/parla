"""Prints Praat's dwsys/SlopeSelector.cpp (given as the argument) changed so that `getKth_TheilSen` sorts all slopes. Praat 7.0.04
linked with it gives one reproducible "Get CPPS" with "Robust slow", for comparison with praatrs: compile it with the flags of Praat's
makefile and link it in front of dwsys/libdwsys.a."""
import sys
s = open(sys.argv[1]).read()
h = "void structSlopeSelector :: getKth_TheilSen (integer k, double& kth, double& kp1th) {\n\ttry {\n"
assert s.count(h) == 1
s = s.replace(h, h + """		if (true) { std::vector<double> all;
			for (integer i = 1; i <= numberOfPoints; i ++) for (integer j = i + 1; j <= numberOfPoints; j ++)
				all.push_back ((yp [i] - yp [j]) / (xp [i] - xp [j]));
			std::sort (all.begin(), all.end());
			kth = all [k - 1]; kp1th = k < (integer) all.size() ? all [k] : kth; return; }
""").replace('#include "SlopeSelector.h"', '#include <vector>\n#include <algorithm>\n#include "SlopeSelector.h"', 1)
sys.stdout.write(s)
