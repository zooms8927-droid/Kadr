const fs=require('node:fs/promises')
const path=require('node:path')
const {pathToFileURL}=require('node:url')
const {execFile}=require('node:child_process')
const run=require('node:util').promisify(execFile)
const extensions='ppt pptx pptm pps ppsx ppsm pot potx potm odp otp fodp sxi sti'.split(' ')
const limit=256*1024*1024
let busy=false
async function convert(ext,data,temp){
 if(!extensions.includes(ext)||!(data instanceof Uint8Array)||!data.length||data.length>limit)
  throw Error('Некорректный файл или размер больше 256 МБ.')
 // Не отдаём произвольный текст офисному автоопределению формата.
 const head=Buffer.from(data.buffer,data.byteOffset,Math.min(data.length,512))
 if(ext==='fodp'?!head.toString().trimStart().startsWith('<'):
    !(head.subarray(0,4).toString('hex')==='504b0304'||head.subarray(0,8).toString('hex')==='d0cf11e0a1b11ae1'))
  throw Error('Файл повреждён или не соответствует расширению. Попробуйте экспорт в PDF.')
 if(busy)throw Error('Дождитесь окончания импорта.')
 busy=true
 let dir
 try{
  dir=await fs.mkdtemp(path.join(temp,'kadr-slides-'))
  const input=path.join(dir,'slides.'+ext),output=path.join(dir,'slides.pdf')
  await fs.writeFile(input,data)
  const options={windowsHide:true,timeout:120000,cwd:dir}
  async function result(){
   const size=(await fs.stat(output)).size
   if(size>limit||size<5)throw Error()
   const pdf=await fs.readFile(output)
   if(pdf.toString('ascii',0,5)!=='%PDF-')throw Error()
   return pdf
  }
  for(const root of new Set([process.env.ProgramW6432,process.env.ProgramFiles,process.env['ProgramFiles(x86)']])){
   if(!root)continue
   const office=path.join(root,'LibreOffice','program','soffice.com')
   try{await fs.access(office)}catch{continue}
   try{
    await run(office,['-env:UserInstallation='+pathToFileURL(path.join(dir,'profile')).href,
     '--headless','--norestore','--convert-to','pdf:impress_pdf_Export','--outdir',dir,input],options)
    return await result()
   }catch{await fs.rm(output,{force:true})}
   break
  }
  if(/^(ppt|pps|pot|odp)/.test(ext)){
   try{
    const shell=path.join(process.env.SystemRoot,'System32','WindowsPowerShell','v1.0','powershell.exe')
    const script=await fs.readFile(path.join(__dirname,'presentation.ps1'),'utf8')
    await run(shell,['-NoProfile','-NonInteractive','-Command',script],
     {...options,env:{...process.env,KADR_INPUT:input,KADR_OUTPUT:output}})
    return await result()
   }catch{}
  }
  throw Error('Не удалось преобразовать. Проверьте файл и установку LibreOffice Impress или PowerPoint. Можно добавить PDF из DeckCraft или другого редактора.')
 }finally{
  busy=false
  if(dir)await fs.rm(dir,{recursive:true,force:true,maxRetries:4}).catch(()=>{})
 }
}
module.exports={extensions,convert}
