const http=require('node:http'), fs=require('node:fs'),os=require('node:os'),crypto=require('node:crypto')
const port=48731, origin='http://127.0.0.1:'+port
let pictures={}
let clients=new Set(),key='',state={},updated=0
function addresses(){
 try{return Object.values(os.networkInterfaces()).flat().filter(i=>!i.internal&&i.family==='IPv4').map(i=>'http://'+i.address+':'+port+'/phone#'+key)}catch{return []}
}
function serve(req,res){
 const u=req.url,local=req.socket.remoteAddress==='127.0.0.1'&&req.headers.host==='127.0.0.1:'+port
 const fail=()=>{res.writeHead(403);res.end()}
 res.setHeader('Cache-Control','no-store');res.setHeader('X-Frame-Options','DENY')
 if(req.headers.origin&&req.headers.origin!=='http://'+req.headers.host)return fail()
 if(req.method==='GET'){
 if(u==='/events'&&local){
 res.writeHead(200,{'Content-Type':'text/event-stream'});res.write(': connected\n\n')
 clients.add(res);res.on('close',()=>{clients.delete(res);if(!clients.size)key=''});return}
 const file=u==='/'?'index.html':u==='/phone'?'phone.html':u.slice(1)
 if((!local&&u!=='/phone')||!['index.html','phone.html','style.css','app.js','qrcode.js','pdf.min.mjs','pdf.worker.min.mjs'].includes(file))return fail()
 res.setHeader('Content-Type',file.endsWith('html')?'text/html; charset=utf-8':file.endsWith('css')?'text/css':'text/javascript')
 return fs.createReadStream(__dirname+'/web/'+file).pipe(res)
 }
 if(req.method!=='POST'||req.headers['content-type']!=='application/json')return fail()
 let data=''
 req.setEncoding('utf8');req.on('data',d=>{data+=d;if(data.length>(local?2400000:32000))req.destroy()})
 req.on('end',()=>{
 try{
 const obj=JSON.parse(data)
 if(local&&u==='/enable'){pictures={};key=obj.on?crypto.randomBytes(16).toString('hex'):'';return res.end(JSON.stringify(addresses()))}
 if(local&&u==='/frames'){obj.stamp=Date.now();pictures=obj;return res.end('{}')}
 if(local&&u==='/state'){state=obj;updated=Date.now();return res.end('{}')}
 if(!key||obj.key!==key||!clients.size||Date.now()-updated>5000)return fail()
 if(state.role==='helper'){
  if(u==='/catalog'||u==='/preview')return fail()
  if(u==='/read'){
   const {role,teams,points,board,timer,roster}=state
   return res.end(JSON.stringify({role,teams,points,board,timer,roster}))
  }
 }
 if(u==='/catalog')return res.end(JSON.stringify({id:state.catalogId,rows:state.catalog||[]}))
 if(u==='/preview')return res.end(JSON.stringify(pictures))
 if(u==='/cmd'&&state.role==='helper'&&!/^(ping$|point:|timer(Start|Stop|Pause)$|duration:|countdown:|layout:|score$)/.test(obj.cmd))return fail()
 if(u==='/cmd'&&/^(ping|seekBack|seekForward|macro:[a-f0-9-]{36}:[0-9]{1,6}|pick:[a-f0-9-]{36}:[0-9]{1,6}|prev|next|take|directOn|directOff|advanceOn|advanceOff|yaPrev|yaToggle|yaNext|mPrev|mNext|(?:cue|song|upSong|downSong)[0-9]{1,6}|pause|duck|music|stop|hold|hide|score|layout:(?:full:[01]|size:(?:[3-9]|1[0-6])|place:[0-8])|timerStart|timerPause|timerStop|(?:duration|countdown):[0-9]{1,5}|point:[a-f0-9-]{36}:[0-9]{1,2}:[+-]|pad[0-9]|pad1[01])$/.test(obj.cmd)){
 for(const c of clients)c.write('data: '+obj.cmd+'\n\n')
 return res.end('{}')}
 if(u==='/read'){const {catalog,...view}=state;return res.end(JSON.stringify({...view,stamp:pictures.rev===state.rev?pictures.stamp:0}))}
 }catch{}
 fail()
 })
}
module.exports={server:http.createServer(serve),port,origin}
