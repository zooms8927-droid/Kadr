// Offline format and browser syntax checks. No Electron profile or server needed.
const fs=require('node:fs'),assert=require('node:assert/strict')
const phone=fs.readFileSync(__dirname+'/src/phone.html','utf8')
const original=__dirname+'/../resources/app/web/phone.html'
if(fs.existsSync(original)){
 const ids=s=>new Set([...s.matchAll(/ id="([^"]+)"/g)].map(m=>m[1]))
 const now=ids(phone)
 for(const id of ids(fs.readFileSync(original,'utf8'))) assert(now.has(id),id)
 console.log('phone contains all original control IDs')
}
new Function(phone.match(/<script>([\s\S]+?)<\/script>/)[1])
console.log('phone JS syntax OK')
for(const name of process.argv.slice(2)){
 const data=fs.readFileSync(name),n=data.readUInt32LE(0)
 assert(n<=32*1024*1024)
 const meta=JSON.parse(data.subarray(4,n+4))
 assert.equal(meta.version,1)
 let pos=n+4
 const files=meta.index.map(([length,type,name])=>{
 assert(Number.isSafeInteger(length)&&length>=0&&typeof name==='string')
 const bytes=data.subarray(pos,pos+=length)
 return new File([bytes],name,{type})
 })
 const h=JSON.parse(meta.header,(k,v)=>{
 if(!v||typeof v!=='object'||!Object.hasOwn(v,'blob'))return v
 assert(files[v.blob]);return files[v.blob]
 })
 const names=h.teams.concat(h.extraTeams||[])
 assert(pos===data.length&&Array.isArray(h.items)&&h.pads.length===12&&names.length>=2&&names.length<=12)
 assert(names.every(t=>typeof t==='string'&&t.length<=20))
 assert(h.breakFile&&!h.breakFile.sourceCue)
 assert([...h.items,h.breakFile].every(x=>x&&!Object.hasOwn(x,'videoKey')&&typeof x.name==='string'&&(!x.file||x.file instanceof File)))
 assert((h.queue||[]).every(x=>x instanceof File))
 console.log('v1 OK',h.items.length,'items',files.length,'files',names.length,'teams')
}
