const {BrowserWindow,desktopCapturer,session}=require('electron')
const {randomUUID}=require('node:crypto')

function webAddress(text){
 if(typeof text!=='string'||text.length>4096)throw Error('URL')
 const u=new URL(text)
 if(!['https:','http:'].includes(u.protocol)||u.username||u.password||u.port==='48731')throw Error('URL')
 return u.href
}

function installCapture(control,handler,topology,stageWindow){
 const wc=control.webContents
 let browser,permission,screenId
 const sources=new Map()
 let listing=0
 const guest=session.fromPartition('kadr-site-'+randomUUID())
 guest.setPermissionRequestHandler((_wc,_kind,reply)=>reply(false))
 guest.setPermissionCheckHandler(()=>false)
 guest.setDisplayMediaRequestHandler((_request,reply)=>reply(null))
 guest.on('will-download',event=>event.preventDefault())
 guest.webRequest.onBeforeRequest((details,reply)=>{
  let u
  try{u=new URL(details.url)}catch{return reply({cancel:true})}
  reply({cancel:u.port==='48731'||!['https:','http:','data:','blob:','wss:','ws:','about:'].includes(u.protocol)})
 })
 function closeBrowser(){
  const w=browser;browser=null
  if(w&&!w.isDestroyed())w.destroy()
 }
 function reset(){
  listing++;permission=null;screenId=null;sources.clear();closeBrowser()
 }
 function sourceLost(){
  reset()
  if(!wc.isDestroyed())wc.send('capture-lost')
 }
 function checkDisplay(){
  if(screenId&&String(topology().target?.id)===screenId)sourceLost()
 }
 function openBrowser(address){
  const href=webAddress(address)
  closeBrowser()
  const {x,y,width,height}=topology().operator.workArea
  const w=browser=new BrowserWindow({x:x+20,y:y+20,width:Math.max(480,width-80),height:Math.max(320,height-80),
   title:'КАДР · Браузер',autoHideMenuBar:true,show:false,
   webPreferences:{session:guest,sandbox:true,contextIsolation:true,nodeIntegration:false,backgroundThrottling:false,disableDialogs:true}})
  const page=w.webContents
  page.setAudioMuted(true)
  page.setWindowOpenHandler(()=>({action:'deny'}))
  page.on('will-navigate',(e,url)=>{try{webAddress(url)}catch{e.preventDefault()}})
  page.on('page-title-updated',e=>{e.preventDefault();w.setTitle('КАДР · '+new URL(page.getURL()||href).host)})
  page.on('render-process-gone',()=>{if(browser===w)sourceLost()})
  w.on('closed',()=>{
   if(browser===w){browser=null;sourceLost()}
  })
  page.loadURL(href).catch(()=>{if(browser===w&&!wc.isDestroyed())wc.send('site-error')})

 }
 handler('captureList',async kind=>{
  if(!['screen','window'].includes(kind))return []
  const generation=++listing
  const all=await desktopCapturer.getSources({types:[kind],thumbnailSize:{width:0,height:0}})
  if(generation!==listing)return []
  const hidden=[control,stageWindow(),browser].filter(w=>w&&!w.isDestroyed()).map(w=>w.getMediaSourceId().split(':')[1])
  sources.clear()
  const {target,list}=topology(),rows=[]
  for(const src of all){
   if(kind==='window'&&hidden.includes(src.id.split(':')[1]))continue
   if(kind==='screen'&&target&&(!src.display_id||src.display_id===String(target.id)))continue
   const token=randomUUID(),d=list.find(d=>String(d.id)===src.display_id)
   sources.set(token,src)
   rows.push({token,name:kind==='screen'&&d?(list.indexOf(d)+1)+' · '+(d.label||src.name)+' '+d.size.width+'×'+d.size.height:src.name})
  }
  return rows
 })
 handler('capturePrepare',(kind,value)=>{
  permission=null
  if(kind==='site'){
   openBrowser(value)
   permission={kind,expires:Date.now()+4000}
  }else{
   const src=sources.get(value)
   if(!src||!['window','screen'].includes(kind)||!src.id.startsWith(kind+':'))return false
   if(kind==='screen'&&topology().target&&(!src.display_id||src.display_id===String(topology().target.id)))return false
   permission={kind,src,expires:Date.now()+4000}
  }
  sources.clear()
  return true
 })
 wc.session.setDisplayMediaRequestHandler((req,reply)=>{
  const grant=permission
  permission=null
  if(!grant||Date.now()>grant.expires||req.frame!==wc.mainFrame||!req.userGesture||!req.videoRequested||req.audioRequested)return reply(null)
  const video=grant.kind==='site'?browser?.webContents.mainFrame:grant.src
  if(!video)return reply(null)
  if(grant.kind==='screen'){
   if(topology().target&&(!video.display_id||video.display_id===String(topology().target.id)))return reply(null)
   screenId=video.display_id
  }
  reply({video})
 })
 handler('captureFocus',()=>{if(browser&&!browser.isDestroyed()){browser.show();browser.focus()}})
 handler('captureClose',reset)
 wc.on('render-process-gone',reset)
 wc.on('destroyed',reset)
 return checkDisplay
}
module.exports={installCapture}
