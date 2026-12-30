const windowsMedia=require('./windows-media.cjs')
const {app,BrowserWindow,screen,ipcMain,dialog,Menu}=require('electron')
const {server,port,origin}=require('./server.cjs')
const {choose,operatorDisplay}=require('./displays.cjs')
const path=require('node:path'),fs=require('node:fs')
// Isolate the experiment before acquiring the single-instance lock.
const labProfile=path.join(app.getPath('appData'),'Kadr-Rust-Lab-0312')
app.setPath('userData',labProfile)
app.setPath('sessionData',labProfile)
let stopDisk=()=>{},checkCapture=()=>{}
let control,stage,pref,enabled=true,config,timer,checkTimer,quitting=false
function topology(){
 const list=screen.getAllDisplays(),primary=screen.getPrimaryDisplay().id
 const target=choose(list,primary,pref)
 return {list,primary,target,operator:operatorDisplay(list,primary,target)}
}
function describe(){
 const {list,primary,target}=topology()
 return {screens:list.map((d,i)=>({id:d.id,name:(i+1)+' · '+(d.label||'Монитор')+'  '+d.size.width+'×'+d.size.height+(d.id===primary?' · основной':'')})),id:target?.id??null,enabled}
}
function moveControl(display){
 if(!control||control.isDestroyed()||!display)return
 const b=display.workArea
 if(screen.getDisplayMatching(control.getBounds()).id!==display.id){
  if(control.isMaximized())control.unmaximize()
  control.setBounds({x:b.x+10,y:b.y+10,width:Math.max(500,b.width-20),height:Math.max(400,b.height-20)})
  control.maximize()
 }
}
function position(){
 clearTimeout(checkTimer)
 const {target,operator}=topology()
 if(!target||!enabled){
  if(stage&&!stage.isDestroyed())stage.destroy()
  if(!target)moveControl(operator)
  return
 }
 moveControl(operator)
 if(!stage||stage.isDestroyed())return
 if(stage.isFullScreen())stage.setFullScreen(false)
 stage.hide()
 stage.setBounds(target.bounds)
 stage.showInactive()
 stage.setFullScreen(true)
 stage.setAlwaysOnTop(true,'screen-saver')
 // При смене DPI Windows может пересчитать координаты после показа окна.
 const w=stage
 checkTimer=setTimeout(()=>{
  if(quitting||stage!==w||w.isDestroyed())return
  const actual=w.getBounds(),desired=target.bounds
  const mismatch=['x','y','width','height'].some(k=>Math.abs(actual[k]-desired[k])>1)
  if(mismatch||!w.isFullScreen()){
   if(w.isFullScreen())w.setFullScreen(false)
   w.setBounds(desired)
   w.setAlwaysOnTop(true,'screen-saver')
  }
 },500)
 control.focus()
}
function notify(){
 checkCapture()
 if(control&&!control.isDestroyed()&&!quitting)control.webContents.send('screens',describe())
}
function changed(){
 clearTimeout(timer)
 timer=setTimeout(()=>{if(!quitting){position();notify()}},350)
}
function launch(){
 config=path.join(app.getPath('userData'),'display.json')
 try{pref=JSON.parse(fs.readFileSync(config,'utf8'))}catch{}
 const {operator}=topology()
 Menu.setApplicationMenu(null)
 control=new BrowserWindow({...operator.workArea,title:'Кадр',backgroundColor:'#101116',show:false,
 webPreferences:{autoplayPolicy:'no-user-gesture-required',sandbox:true,contextIsolation:true,nodeIntegration:false,backgroundThrottling:false,preload:path.join(__dirname,'preload.cjs')}})
 control.once('ready-to-show',()=>{control.maximize();control.show()})
 control.on('closed',()=>{quitting=true;app.quit()})
 const wc=control.webContents
 wc.on('will-prevent-unload',event=>{
  const answer=dialog.showMessageBoxSync(control,{type:'warning',title:'КАДР',message:'Закрыть КАДР?',
   detail:'Идёт выступление или сохранение проекта. Показ будет остановлен. Несохранённые изменения могут быть потеряны.',
   buttons:['Остаться','Закрыть КАДР'],defaultId:0,cancelId:0})
  if(answer===1)event.preventDefault()
 })
 wc.on('will-navigate',(e,address)=>{if(address!==origin+'/')e.preventDefault()})
 wc.setWindowOpenHandler(({url,frameName})=>{
  const {target}=topology()
  if((target&&!enabled)||url!=='about:blank'||frameName!=='kadrOutput'||(stage&&!stage.isDestroyed()))return {action:'deny'}
  if(!target)return {action:'allow',overrideBrowserWindowOptions:{show:false,width:640,height:396,title:'Тест видео',webPreferences:{backgroundThrottling:false}}}
  return {action:'allow',overrideBrowserWindowOptions:{...target.bounds,show:false,frame:false,autoHideMenuBar:true,skipTaskbar:true,backgroundColor:'#000000',hasShadow:false,fullscreenable:true,thickFrame:false}}
 })
 wc.on('did-create-window',w=>{
  stage=w
  w.webContents.setWindowOpenHandler(()=>({action:'deny'}))
  w.webContents.on('will-navigate',e=>e.preventDefault())
  w.on('closed',()=>{if(stage===w)stage=null})
 })
 function handler(name,fn){ipcMain.handle(name,(event,...args)=>{
  if(event.sender!==wc||event.senderFrame!==wc.mainFrame)throw Error('Недоступно')
  return fn(...args)
 })}
 stopDisk=require('./monitor.cjs')(wc,handler)
 checkCapture=require('./capture.cjs').installCapture(control,handler,topology,()=>stage)
 handler('displays',describe)
 handler('storageSpace',async()=>{
  try{const s=await fs.promises.statfs(labProfile);return s.bavail*s.bsize}catch{return null}
 })
 handler('presentation',async(ext,data)=>{
  try{return {pdf:await require('./presentations.cjs').convert(ext,data,app.getPath('temp'))}}
  catch(e){return {error:e.code?'Проверьте место и доступ к временной папке.':e.message}}
 })
 handler('windowsMedia',(id,cmd)=>cmd==='close'?windowsMedia.close():windowsMedia.query(id,cmd))
 handler('select',id=>{
  const d=screen.getAllDisplays().find(d=>d.id===id)
  if(!d||screen.getAllDisplays().length<2)return describe()
  enabled=true;pref={id:d.id,label:d.label};checkCapture()
  try{fs.writeFileSync(config,JSON.stringify(pref))}catch{dialog.showErrorBox('Кадр','Не удалось запомнить выбор монитора.')}
  position();return describe()
 })
 handler('stop',()=>{enabled=false;position();return describe()})
 handler('reveal',()=>{if(!topology().target&&stage&&!stage.isDestroyed())stage.showInactive();else position();return describe()})
 for(const name of ['display-added','display-removed','display-metrics-changed'])screen.on(name,changed)
 wc.on('render-process-gone',()=>{if(stage&&!stage.isDestroyed())stage.destroy()})
 control.loadURL(origin+'/')
}
if(!app.requestSingleInstanceLock())app.quit()
else{
 app.on('second-instance',()=>{if(control&&!control.isDestroyed()){control.restore();control.focus()}})
 app.whenReady().then(()=>{
  server.once('error',()=>{dialog.showErrorBox('Кадр','Закройте предыдущую версию КАДР и её консоль. Порт 48731 занят.');app.quit()})
  server.listen(port,'0.0.0.0',launch)
 })
 app.on('before-quit',()=>{stopDisk();windowsMedia.close();quitting=true;clearTimeout(timer);if(stage&&!stage.isDestroyed())stage.destroy()})
}
