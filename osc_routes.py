"""Compares two logs of the tests `probe::probe_part_N` (the commit 0f53d138d2597e536a369b6ac1bfeae62f5a79d5 put last on two heads, run by
`osc-adv-978.yml`): what `fragment.copy` and `function.extract` write for the same selections.

Usage: python3 -I osc_routes.py BASE.log HEAD.log   (each with its colour codes taken out)
"""
import sys
import re,json,collections
def load(sha):
    out={};other=0
    for l in open(sha,encoding="utf-8",errors="replace"):
        m=re.search(r"PROBE ([A-Z]) (\d+) ?(\[[\d, ]*\])? ?(.*)$",l.rstrip("\n"))
        if not m: other+= "PROBE" in l; continue
        k,at,nodes,rest=m.groups()
        try: v=json.loads(rest)
        except Exception: v=rest
        out[(k,int(at),nodes)]=v
    return out,other
a,oa=load(sys.argv[1]); b,ob=load(sys.argv[2])
print("lines",len(a),len(b),"unread",oa,ob, collections.Counter(k[0] for k in a), collections.Counter(k[0] for k in b), "keys same", a.keys()==b.keys())
def count(d):
    c=collections.Counter()
    for (k,at,n),v in d.items():
        if k=="E" and "error" not in v:
            c["written"]+=1; c["routes made"]+=len(v["made"]["wires"]); c["routes caller"]+=len(v["caller"]["wires"])
            for side in("in_made","in_caller"):
                for code in {x[0] for x in v[side]}: c[side+" "+code]+=1
        elif k=="E": c["E "+v["error"]]+=1
        elif k=="C" and isinstance(v,dict): c["copies"]+=1; c["routes copy"]+=len(v["wires"])
        elif k=="C": c["C "+v]+=1
    return c
ca,cb=count(a),count(b)
for k in sorted(set(ca)|set(cb)): print(f"{k:28} {ca[k]:7} {cb[k]:7}")
d=collections.Counter(); ex=collections.defaultdict(list)
for key in a:
    x,y=a[key],b.get(key)
    if x==y or key[0] in "PX": continue
    if key[0]=="C":
        kinds=[]
        if x["head"]!=y["head"] or x["body"]!=y["body"]: kinds.append("body")
        if x["nodes"]!=y["nodes"]: kinds.append("nodes")
        if x["wires"]!=y["wires"]:
            X,Y=[w.split(" via")[0] for w in x["wires"]],[w.split(" via")[0] for w in y["wires"]]
            kinds.append("points" if X==Y else "fewer" if set(Y)<set(X) else "more" if set(X)<set(Y) else "wires")
            if X!=Y and any(w in y["wires"] or w.split(" via")[0] not in Y for w in x["wires"]) and any(w.split(" via")[0] in Y and w not in y["wires"] for w in x["wires"]): kinds.append("+points")
    elif "error" in x or "error" in y: kinds=["error"]
    else:
        kinds=[f"{s} {p}" for s in("made","caller") for p in("head","body","wires","nodes") if x[s][p]!=y[s][p]]
        if x["renamed"]!=y["renamed"]: kinds.append("renamed")
    t=(key[0]," ".join(kinds)); d[t]+=1; ex[t].append(key)
for t,n in d.most_common(): print(n,t,ex[t][:3])

print("== New codes of `check`")
for key in a:
    if key[0]!="E" or "error" in a[key] or "error" in b[key]: continue
    for s in("in_caller","in_made"):
        x={c[0] for c in a[key][s]}; y={c[0] for c in b[key][s]}
        if y-x or (s=="in_made" and y): print(key,s,"main",a[key][s],"new",b[key][s])

print("== Routes lost, by where they went and whether the base was clean")
import collections
c=collections.Counter(); ex=collections.defaultdict(list)
def E(ws): return collections.Counter(w.split(" via")[0] for w in ws)
for key in a:
    x,y=a[key],b[key]
    if key[0]!="E" or "error" in x: continue
    bad={l for s in("in_caller","in_made") for _,l in x[s]}
    for s in("made","caller"):
        for w in (E(x[s]["wires"])-E(y[s]["wires"])):
            other="caller" if s=="made" else "made"
            f,t=w.split(" -> ")
            kind=(s,"moved to the "+other if w in E(y[other]["wires"]) and w not in E(x[other]["wires"]) else "gone","f==t" if f==t else "f!=t", "main had codes" if bad else "main clean")
            c[kind]+=1; ex[kind].append((key[1],key[2],w))
        for w in (E(y[s]["wires"])-E(x[s]["wires"])):
            c[(s,"new")]+=1
for k,n in c.most_common(): print(n,k,ex[k][:4])
