#!/usr/bin/env python3
"""Compact the explicitly attributed KayKit GLBs; takes an upstream checkout."""
import json,struct,pathlib,sys
p=pathlib.Path(__file__).resolve().parent.parent/'assets'/'characters'
sources=next(pathlib.Path(sys.argv[1]).glob('addons/*/Characters/gltf'))
loadouts=[('Rogue',(0.78,.93,1)),('Rogue_Hooded',(1,.86,.7)),('Mage',(.89,1,.88)),('Knight',(.85,.90,1)),('Barbarian',(1,.86,.9)),('Rogue',(.82,1,.86))]
def pack(name,tint,i):
 b=(sources/(name+'.glb')).read_bytes()
 n=struct.unpack_from('<I',b,12)[0]; d=json.loads(b[20:20+n]); original=b[28+n:]
 # Drop fantasy equipment meshes but keep transforms needed by joints/animation.
 kept=set()
 for node in d['nodes']:
  if 'mesh' in node:
   if 'skin' in node or node.get('name','').endswith('_Cape'):
    kept.add(node['mesh'])
   else:
    del node['mesh']
 mesh_map={k:j for j,k in enumerate(sorted(kept))}
 d['meshes']=[d['meshes'][j] for j in sorted(kept)]
 for node in d['nodes']:
  if 'mesh' in node:node['mesh']=mesh_map[node['mesh']]
 d['animations']=[a for a in d['animations'] if a['name'] in ('Idle','Walking_A','Sit_Chair_Idle','Death_A_Pose')]
 acc=set()
 for m in d['meshes']:
  for prim in m['primitives']:
   acc.update(prim['attributes'].values());acc.add(prim['indices'])
 for a in d['animations']:
  for s in a['samplers']:acc.update([s['input'],s['output']])
 for s in d['skins']:acc.add(s['inverseBindMatrices'])
 acc_map={k:j for j,k in enumerate(sorted(acc))}
 d['accessors']=[d['accessors'][i] for i in sorted(acc)]
 for m in d['meshes']:
  for q in m['primitives']:
   q['attributes']={k:acc_map[v] for k,v in q['attributes'].items()}
   q['indices']=acc_map[q['indices']]
 for s in d['skins']:s['inverseBindMatrices']=acc_map[s['inverseBindMatrices']]
 for a in d['animations']:
  for s in a['samplers']:s['input'],s['output']=acc_map[s['input']],acc_map[s['output']]
 for material in d['materials']:
  if 'pbrMetallicRoughness' in material:
   material['pbrMetallicRoughness']['baseColorFactor']=[*tint,1]
 chunks=[]
 buf=bytearray()
 def append(view):
  while len(buf)%4:buf.append(0)
  off=view.get('byteOffset',0); end=off+view['byteLength']; new=dict(view,byteOffset=len(buf))
  buf.extend(original[off:end]); chunks.append(new)
 views=sorted({a['bufferView'] for a in d['accessors']} | {a['bufferView'] for a in d['images']})
 for j in views:append(d['bufferViews'][j])
 mapping={i:j for j,i in enumerate(views)}
 for item in d['accessors']+d['images']:item['bufferView']=mapping[item['bufferView']]
 d['bufferViews']=chunks
 while len(buf)%4:buf.append(0)
 d['buffers']=[{'byteLength':len(buf)}]
 data=json.dumps(d,separators=(',',':')).encode()
 data+=b' '*(-len(data)%4)
 file=struct.pack('<4sII',b'glTF',2,28+len(data)+len(buf))+struct.pack('<I4s',len(data),b'JSON')+data+struct.pack('<I4s',len(buf),b'BIN\0')+buf
 (p/f'guest-{i}.glb').write_bytes(file)
 print(name,len(file),len(d['meshes']))
for i,(name,tint) in enumerate(loadouts,1):pack(name,tint,i)
