const {spawn}=require('node:child_process')
const {createInterface}=require('node:readline')
const path=require('node:path')
module.exports=function monitor(wc,handler){
 const child=spawn(path.join(__dirname,'kadr-disk.exe'),[],{windowsHide:true,stdio:['pipe','pipe','ignore']})
 let running=true
 function stop(){
  if(!running)return
  running=false
  if(!wc.isDestroyed())wc.send('disk',null)
  if(child.exitCode===null)child.kill()
 }
 child.on('error',stop)
 child.stdin.on('error',stop)
 child.once('exit',stop)
 wc.once('destroyed',stop)
 handler('pressure',state=>{
  if(running&&['play','stop','stall'].includes(state))child.stdin.write(state+'\n')
 })
 createInterface({input:child.stdout}).on('line',line=>{
  if(!running||wc.isDestroyed())return
  const [busy,kib,ms,cleanup]=line.split(' ').map(Number)
  if(!Number.isInteger(busy)||busy< -1||busy>100||![128,256,512,1024,2048].includes(kib)||![85,120,200,250,500,750].includes(ms))return
  if([0,100,300,600,1500].includes(cleanup))wc.send('disk',{busy,kib,ms,cleanup})
 })
 return stop
}
