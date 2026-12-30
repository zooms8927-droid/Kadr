const fs=require('node:fs'),path=require('node:path')
const {spawn}=require('node:child_process')
const {createInterface}=require('node:readline')
let child=null,pending=null
function close(phase='closed',code){
 const c=child;child=null
 if(c)c.kill()
 if(pending)pending({error:'failed',phase,code})
}
function query(id,cmd){
 if(process.platform!=='win32'||id!=='kadr-media-keys'||!['toggle','next','prev'].includes(cmd))return {error:'failed'}
 if(pending)return {error:'busy'}
 if(!child){
  const ps=path.join(process.env.SystemRoot,'System32','WindowsPowerShell','v1.0','powershell.exe')
  const code=fs.readFileSync(path.join(__dirname,'windows-media.ps1'),'utf8')
  const c=child=spawn(ps,['-NoLogo','-NoProfile','-NonInteractive','-Command',code],{windowsHide:true,stdio:['pipe','pipe','ignore']})
  const done=reason=>{if(child===c)close('powershell',reason?.code??(typeof reason==='number'?reason:undefined))}
  c.on('error',done);c.on('close',done);c.stdin.on('error',done)
  createInterface({input:c.stdout}).on('line',line=>{
   if(child!==c||!pending)return
   try{pending(JSON.parse(line))}catch{if(child===c)close('format')}
  })
 }
 return new Promise(resolve=>{
  const timeout=setTimeout(()=>close('timeout'),12000)
  pending=r=>{clearTimeout(timeout);pending=null;resolve(r)}
  child.stdin.write(JSON.stringify({cmd})+'\n')
 })
}
module.exports={query,close}
