const assert=require('node:assert/strict')
const {choose,operatorDisplay}=require('./resources/app/displays.cjs')
const one={id:345,label:'Primary'},two={id:637,label:'A'},three={id:12,label:'B'}
const list=[three,one,two]
assert.equal(choose([one],one.id),null)
assert.equal(choose([one,two],one.id),two)
assert.equal(choose(list,one.id,two),two)
assert.equal(choose(list,one.id,{id:333,label:'A'}),two)
assert.equal(choose([one,three],one.id,two),three)
assert.equal(operatorDisplay(list,one.id,two),one)
assert.equal(operatorDisplay(list,one.id,one),three)
console.log('monitor selection OK')
const fs=require('node:fs'),path=require('node:path')
const root=path.join(__dirname,'resources','app')
for(const name of ['monitor.cjs','capture.cjs','presentations.cjs','main.cjs','server.cjs','preload.cjs','windows-media.cjs','web/app.js']){
 require('node:child_process').execFileSync(process.execPath,['--check',path.join(root,name)])
}
for(const [page,js] of [['index.html','app.js'],['phone.html',null]]){
 const html=fs.readFileSync(path.join(root,'web',page),'utf8')
 const code=js?fs.readFileSync(path.join(root,'web',js),'utf8'):html.split('<script>')[1].split('</script>')[0]
 if(!js)new Function(code)
 const ids=[...html.matchAll(/\bid="([^"]+)"/g)].map(m=>m[1])
 assert.equal(ids.length,new Set(ids).size,page+': duplicate ids')
 for(const [,id] of code.matchAll(/\$\('([^']+)'\)/g))assert(ids.includes(id),page+' missing '+id)
}
console.log('script syntax and static UI IDs OK')

const {extensions,convert}=require('./resources/app/presentations.cjs')
const renderer=fs.readFileSync(path.join(root,'web/app.js'),'utf8')
assert.deepEqual(renderer.match(/const presentationTypes='([^']+)'/)[1].split(' '),extensions)
Promise.all([
 assert.rejects(convert('exe',new Uint8Array([1])),/Некорректный/),
 assert.rejects(convert('pptx',new Uint8Array([1])),/повреждён/),
 assert.rejects(convert('odp',new Uint8Array()),/Некорректный/)
]).then(()=>console.log('presentation filters OK'))

const serverCode=fs.readFileSync(path.join(root,'server.cjs'),'utf8')
const matcher=new RegExp(serverCode.split("u==='/cmd'&&/")[1].split('/.test(obj.cmd)')[0])
const roster=require('node:crypto').randomUUID()
for(const cmd of ['layout:full:1','layout:place:8','layout:size:16','timerStart','timerPause','timerStop','duration:60','countdown:120','point:'+roster+':11:+','point:'+roster+':2:-','yaToggle','score','hold','advanceOn','advanceOff','ping','seekForward','seekBack','macro:'+roster+':3'])assert(matcher.test(cmd),cmd)
for(const cmd of ['layout:full:2','layout:place:9','layout:size:17','capturePrepare','captureList','macro:2','seek:100','advanceNext','timerFoo','point:2:+','duration:-1','countdown:999999','point:'+roster+':1:x'])assert(!matcher.test(cmd),cmd)
console.log('phone command filters OK')
