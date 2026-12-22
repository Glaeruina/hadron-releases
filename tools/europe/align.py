import sys, difflib, os
sys.path.insert(0, os.path.dirname(__file__))
from cmp_msg_lib import read, show
usa, eu, name, suf = sys.argv[1:5]
_, _, a = read(f"{usa}/data/msg/{name}.cbmg")
enc, _, b = read(f"{eu}/data/msg/{name}.cbmg{suf}")
sm = difflib.SequenceMatcher(None, a, b, autojunk=False)
for op, i1, i2, j1, j2 in sm.get_opcodes():
    if op == "equal": print(f"= USA {i1}..{i2} -> EU {j1}..{j2}")
    elif op == "replace" and i2 - i1 == j2 - j1: print(f"~ {i2-i1} changés USA {i1}..{i2}")
    else:
        print(f"{op} USA {i1}..{i2} EU {j1}..{j2}")
        for j in range(j1, min(j2, j1 + 3)): print("    EU+", j, repr(show(b[j], enc)))
        for i in range(i1, min(i2, i1 + 3)): print("    USA-", i, repr(show(a[i], 1)))
