"""Compte les .unwrap() (ou, avec MOTIF=expect, les .expect()) hors tests.

Lancer depuis la racine : python scripts/compter_unwrap.py [sortie.json]
"""
import glob,re,collections,sys,json,os
PATTERN='.expect(' if os.environ.get('MOTIF')=='expect' else '.unwrap()'
def strip_tests(text):
    L=text.split('\n'); out=[]; i=0
    while i<len(L):
        l=L[i]
        if re.match(r'\s*#\[cfg\(test\)\]',l) or re.match(r'\s*#\[test\]',l):
            j=i+1
            while j<len(L) and L[j].strip().startswith('#['): j+=1
            # item header: find ';' or '{'
            depth=0; started=False; k=j
            while k<len(L):
                s=re.sub(r'"(\\.|[^"\\])*"','""',L[k]); s=re.sub(r"'(\\.|[^'\\])'","''",s); s=s.split('//')[0]
                for ch in s:
                    if ch=='{': depth+=1; started=True
                    elif ch=='}': depth-=1
                if not started and s.rstrip().endswith(';'): break
                if started and depth<=0: break
                k+=1
            i=k+1; continue
        out.append((i+1,l)); i+=1
    return out
testfile=re.compile(r'(_tests?\.rs|/tests/|/tests\.rs|test_support\.rs|/benches/|/examples/|_test_support|/bin/)')
# files only declared under cfg(test)
testonly=set()
for f in glob.glob('crates/**/*.rs',recursive=True):
    t=open(f,encoding='utf-8',errors='ignore').read()
    for m in re.finditer(r'#\[cfg\(test\)\]\s*(?:#\[path\s*=\s*"([^"]+)"\]\s*)?(?:pub(?:\([a-z]+\))?\s+)?mod\s+(\w+)\s*;',t):
        import os
        d=os.path.dirname(f); name=m.group(1) or None
        base=os.path.basename(f)
        stem=os.path.splitext(base)[0]
        cands=[]
        if name: cands.append(os.path.join(d,name))
        else:
            cands+= [os.path.join(d,m.group(2)+'.rs'),os.path.join(d,m.group(2),'mod.rs')]
            if stem not in('lib','main','mod'): cands+=[os.path.join(d,stem,m.group(2)+'.rs')]
        for c in cands: testonly.add(os.path.normpath(c))
res=[];kinds=collections.Counter()
for f in glob.glob('crates/**/*.rs',recursive=True):
    g=f.replace('\\','/')
    if 'third_party' in g or testfile.search(g) or __import__('os').path.normpath(f) in testonly: continue
    for n,l in strip_tests(open(f,encoding='utf-8',errors='ignore').read()):
        if l.strip().startswith('//'): continue
        c=len(re.findall(r'\.expect\(\s*"',l)) if PATTERN=='.expect(' else l.count(PATTERN)
        if c: res.append((g,n,l.strip()))
if len(sys.argv)>1: json.dump(res,open(sys.argv[1],'w'))
cnt=collections.Counter(g for g,_,_ in res)
print(len(res),"lignes;",len(cnt),"fichiers")
for g,c in cnt.most_common(30):print(c,g)
