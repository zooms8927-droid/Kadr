const $=id=>document.getElementById(id),el=t=>document.createElement(t)
let alertTimer
function toast(t){$('toast').hidden=false;$('toast').textContent=t;clearTimeout(alertTimer);alertTimer=setTimeout(()=>$('toast').hidden=true,3500)}
const start={name:'Добро пожаловать',sub:'НАЧАЛО ВЕЧЕРА'},rest={name:'Перерыв',sub:'СКОРО ПРОДОЛЖИМ',dark:true}
let items=[start,{name:'Мы начинаем',sub:'ВСТРЕЧАЙТЕ',dark:true},{name:'Спасибо!',sub:'ДО НОВЫХ ВСТРЕЧ'}],sel=0,live=start,breakFile=rest,paused=false,board=false,win,teams=['Команда А','Команда Б'],points=[0,0],db,track,ready=false
const pads=Array(12).fill(null)
const chosen=()=>items[sel],opened=()=>!!win&&!win.closed
const current=()=>paused?breakFile:board?{name:'Табло · '+points.join(' : '),results:true}:live
const urls=new WeakMap(),posters=new WeakMap()
function url(f){if(!urls.has(f))urls.set(f,URL.createObjectURL(f));return urls.get(f)}
function media(item,mode='thumb'){
 if(!item)return el('div')
 if(item===captureItem)return streamView()
 if(item.sourceCue)return cueCard(item,mode)
 if(item.results===true&&board)return results()
 if(needsSlides(item)){const label=el('small');label.textContent=mode==='preview'?'Нажмите «Обработать презентацию»':extension(item.name).toUpperCase();return label}
 if(item.video&&mode==='thumb'){
  if(posters.has(item)){const photo=el('img');photo.src=posters.get(item);return photo}
  const icon=el('div');icon.className='clipIcon';icon.textContent='▶';return icon
 }
 if(item.file){
 const v=item.video?el('video'):el('img')
 if(item.video){
 v.muted=mode!=='air';v.loop=mode==='pause';v.playsInline=true;v.preload=mode==='air'?'auto':'metadata';v.controls=mode==='preview'
 if(mode==='preview'&&!posters.has(item))v.onloadeddata=()=>{
  const canvas=el('canvas');canvas.width=192;canvas.height=108
  const k=Math.min(192/v.videoWidth,108/v.videoHeight)
  if(!Number.isFinite(k))return
  const w=v.videoWidth*k,h=v.videoHeight*k
  canvas.getContext('2d').drawImage(v,(192-w)/2,(108-h)/2,w,h)
  posters.set(item,canvas.toDataURL('image/jpeg',.72))
  if(chosen()===item)groups[activeGroup]?.button?.querySelector('.thumb')?.replaceChildren(media(item))
 }
 if(mode!=='thumb')v.onerror=()=>toast('Не удалось открыть видео. Попробуйте MP4 H.264.')
 }
 v.src=url(item.file);return v
 }
 let a=el('div'),b=el('b'),e=el('em');a.className='art'+(item.dark?' dark':'');e.textContent=item.sub;b.textContent=item.name;a.append(e,b);return a
}

let catalogId="",catalog=[]
let groups=[],activeGroup=0,frameRevision=0
function groupOld(){
 let last=null
 for(const x of items){
  const m=x.name.match(/^(.+\.pdf) · (\d+)$/i)
  if(x.deck||!m||!x.file){last=null;continue}
  const page=Number(m[2])
  if(!last||last.title!==m[1]||last.page+1!==page)last={id:crypto.randomUUID(),title:m[1]}
  x.deck=last.id;x.title=m[1];last.page=page
 }
}
function showPre(){
 if(boundCue&&!captureItem&&!items.includes(boundCue))releaseSource()
 cueControls()
 $('repair').hidden=!needsSlides(chosen())
 const oldPreview=$('pre').querySelector('video[src]')
 if(oldPreview){oldPreview.pause();oldPreview.removeAttribute('src');oldPreview.load()}
 $('pre').replaceChildren(media(chosen(),'preview'));$('preName').textContent=labelOf(chosen())||'Нет файла';$('notes').value=chosen()?.notes||''
 activeGroup=groups.findIndex(g=>sel>=g.first&&sel<g.end)
 const group=groups[activeGroup]
 groups.forEach((g,i)=>g.button.classList.toggle('selected',i===activeGroup))
 if(group){folded.delete(items[group.first].block||'');filterRows();group.button.scrollIntoView({block:'nearest'})}
 $('execute').hidden=!validMacro(chosen());$('execute').title=chosen()?.macro?.name||''
 $('pages').hidden=!chosen()?.deck
 if(chosen()?.deck){
  const menu=$('slide')
  if(menu.dataset.id!==chosen().deck){
   menu.replaceChildren();menu.dataset.id=chosen().deck
   for(let j=group.first;j<group.end;j++)menu.add(new Option('Слайд '+(j-group.first+1)+' из '+(group.end-group.first),j))
  }
  menu.value=String(sel)
  $('backSlide').disabled=sel===group.first;$('fwdSlide').disabled=sel===group.end-1
 }
 refreshFrames();sync()
}
let direct=localStorage.getItem('kadr.direct')==='yes'
let advance=!direct&&localStorage.getItem('kadr.advance')==='yes'
function setAdvance(flag){
 if(flag&&direct)setDirect(false)
 advance=flag;$('advance').checked=flag
 localStorage.setItem('kadr.advance',flag?'yes':'no')
}
function setDirect(flag){
 if(flag&&advance)setAdvance(false)
 direct=flag;$('instant').checked=direct
 $('slideMode').classList.toggle('directOn',direct)
 localStorage.setItem('kadr.direct',flag?'yes':'no')
}
setDirect(direct)
setAdvance(advance)
$('advance').onchange=e=>{setAdvance(e.target.checked);sync()}
$('instant').onchange=e=>{setDirect(e.target.checked);sync()}
function chooseAt(i){
 if(!items[i])return
 sel=i;showPre()
 if(direct&&!chosen().sourceCue&&!needsSlides(chosen())&&!chosen().video&&!paused&&!board)actions.take()
}
$('slide').onchange=e=>chooseAt(+$('slide').value)
$('backSlide').onclick=()=>chooseAt(sel-1)
$('fwdSlide').onclick=()=>chooseAt(sel+1)
// Сценарий хранит плоский порядок страниц для совместимости с версией 1.
let blocks=[],folded=new Set(),shown=new Set(),undoStack=[],locked=false,drag=null,previousStill=null
let shareNotes=false,lastPhone=0
const workspace=$('workspace'),popup=$('popup'),body=$('workBody')
const id4=()=>crypto.randomUUID()
const labelOf=x=>x?.alias||x?.name
const groupName=x=>x.alias||x.title||x.name
const isStatic=x=>!!x&&!x.video&&!x.sourceCue&&!needsSlides(x)&&x!==captureItem&&!x.results
const blockOf=x=>blocks.find(b=>b.id===x?.block)
function node(tag,text,parent=body){
 const n=el(tag);if(text!=null)n.textContent=text;parent.append(n);return n
}
function button(text,action,parent=body){
 const b=node('button',text,parent);b.type='button';b.onclick=action;return b
}
function panel(title){
 popup.hidden=true;$('workTitle').textContent=title;body.replaceChildren()
 if(!workspace.open)workspace.showModal()
 workspace.scrollTop=0
}
$('workClose').onclick=()=>workspace.close()
function menu(anchor,entries){
 popup.replaceChildren()
 for(const entry of entries.filter(Boolean)){
  const [name,fn]=entry
  const b=button(name,()=>{popup.hidden=true;fn()},popup);b.disabled=!fn
 }
 popup.hidden=false
 const box=anchor.getBoundingClientRect?.()
 popup.style.left=Math.max(4,Math.min(innerWidth-popup.offsetWidth-8,box?.left??anchor.clientX))+'px'
 popup.style.top=Math.max(4,Math.min(innerHeight-popup.offsetHeight-8,box?.bottom??anchor.clientY))+'px'
 popup.querySelector('button:enabled')?.focus({preventScroll:true})
}
document.addEventListener('pointerdown',e=>{if(!popup.contains(e.target))popup.hidden=true},true)
window.addEventListener('blur',()=>popup.hidden=true)
function form(title,fields,submit,caption='Сохранить'){
 panel(title)
 const f=node('form'),inputs={}
 for(const [key,label,value,kind='text',min,max] of fields){
  const row=node('label',label,f),n=node(Array.isArray(kind)?'select':'input',null,row)
  if(Array.isArray(kind))for(const [id,title] of kind)n.add(new Option(title,id))
  else n.type=kind
  if(kind==='checkbox')n.checked=!!value
  else n.value=value??''
  if(kind==='text'){n.maxLength=80;n.required=true}
  if(kind==='number'){n.min=min;n.max=max;n.step='any';n.required=true}
  n.name=key;inputs[key]=n
 }
 const error=node('small','',f)
 node('button',caption,f).className='blue'
 f.onsubmit=e=>{
  e.preventDefault()
  const data={}
  for(const [key,n] of Object.entries(inputs))data[key]=n.type==='checkbox'?n.checked:n.type==='number'?n.valueAsNumber:n.value.trim()
  const message=submit(data)
  if(typeof message==='string'){error.textContent=message;return}
  workspace.close()
 }
 f.querySelector('input,select')?.focus()
 return inputs
}
function checkpoint(){
 const props=items.map(x=>[x,{alias:x.alias,macro:x.macro,clip:x.clip,block:x.block}])
 undoStack.push({props,sel,blocks:structuredClone(blocks),shown:new Set(shown)})
 if(undoStack.length>25)undoStack.shift()
}
function undo(){
 if(locked||!undoStack.length)return toast(locked?'Сначала завершите выступление':'Нет действий для отмены')
 const last=undoStack.pop()
 items=last.props.map(([item,copy])=>{Object.assign(item,copy);return item})
 sel=last.sel;blocks=last.blocks;shown=last.shown
 list();save();toast('Изменение сценария отменено')
}
function arrange(keep=chosen()){
 const rank=new Map(blocks.map((b,i)=>[b.id,i]))
 items.sort((a,b)=>(rank.get(a.block)??blocks.length)-(rank.get(b.block)??blocks.length))
 sel=Math.max(0,items.indexOf(keep));list();save()
}
function markPlayed(x){
 if(!x||!items.includes(x))return
 shown.add(x);markRows()
}
function markRows(){
 for(const g of groups){
  const played=items.slice(g.first,g.end).filter(x=>shown.has(x)).length
  g.button.classList.toggle('played',played===g.end-g.first)
  g.button.classList.toggle('partial',played>0&&played<g.end-g.first)
 }
}
function filterRows(){
 const q=$('findItem').value.trim().toLowerCase()
 for(const g of groups){
  const x=items[g.first]
  g.button.hidden=q?!(groupName(x)+' '+(blockOf(x)?.name||'')).toLowerCase().includes(q):folded.has(x.block||'')
 }
 for(const b of $('list').querySelectorAll('.blockHead')){
  b.classList.toggle('folded',folded.has(b.dataset.block))
  b.hidden=!!q&&!groups.some(g=>(items[g.first].block||'')===b.dataset.block&&!g.button.hidden)
 }
}
function searchItems(){
 $('findItem').hidden=false;$('findItem').focus();$('findItem').select()
}
$('findItem').oninput=filterRows
$('findItem').onkeydown=e=>{if(e.key==='Escape'){$('findItem').value='';$('findItem').hidden=true;filterRows()}}
function dropTarget(btn,source,accept){
 btn.draggable=!locked&&!!source
 btn.ondragstart=e=>{
  if(locked||!source)return e.preventDefault()
  drag=source;e.dataTransfer.setData('text/plain','КАДР');e.dataTransfer.effectAllowed='move'
 }
 btn.ondragend=()=>{drag=null;btn.classList.remove('drop')}
 btn.ondragover=e=>{if(!locked&&drag){e.preventDefault();btn.classList.add('drop')}}
 btn.ondragleave=()=>btn.classList.remove('drop')
 btn.ondrop=e=>{
  e.preventDefault();btn.classList.remove('drop')
  if(!locked&&drag)accept(drag,e.clientY>btn.getBoundingClientRect().top+btn.offsetHeight/2)
  drag=null
 }
}
function transfer(g,target,block,after=true){
 if(locked||!g||!groups.includes(g)||g===target)return
 const keep=chosen()
 checkpoint()
 const part=items.splice(g.first,g.end-g.first)
 part.forEach(x=>x.block=block)
 let to=target?(after?target.end:target.first):Infinity
 if(to>g.first)to-=part.length
 items.splice(to,0,...part);folded.delete(block);arrange(keep)
}
function moveBlock(b,to){
 const from=blocks.indexOf(b)
 if(locked||from<0||to<0||to>=blocks.length||from===to)return
 checkpoint();blocks.splice(from,1);blocks.splice(to,0,b);arrange()
}
function blockHeader(b){
 const id=b?.id||'',title=b?.name||'Без группы'
 const btn=button(title+'  ·  '+groups.filter(g=>(items[g.first].block||'')===id).length,()=>{
  if(folded.has(id))folded.delete(id);else folded.add(id)
  filterRows()
 },$('list'))
 btn.className='blockHead';btn.dataset.block=id;btn.style.borderLeftColor=b?.color||'#646b81';btn.title=title
 btn.oncontextmenu=e=>{
  e.preventDefault();e.stopPropagation()
  if(!b)return scenarioMenu(e)
  menu(e,[
   ['Отметить начало блока',()=>beginBlock(b)],
   ['Тайминг мероприятия',timingPanel],
   !locked&&['Изменить группу',()=>editBlock(b)],
   !locked&&['Выше',()=>moveBlock(b,blocks.indexOf(b)-1)],
   !locked&&['Ниже',()=>moveBlock(b,blocks.indexOf(b)+1)],
   !locked&&['Разгруппировать',()=>{checkpoint();blocks=blocks.filter(v=>v!==b);items.forEach(x=>{if(x.block===id)x.block=''});arrange()}]
  ])
 }
 dropTarget(btn,b?{b}:null,(source,after)=>{
  if(source.g)return transfer(source.g,null,id)
  const i=blocks.indexOf(source.b),j=blocks.indexOf(b)
  if(j<0)return moveBlock(source.b,blocks.length-1)
  if(i!==j)moveBlock(source.b,j+Number(after)-Number(i<j))
 })
}
function list(){
 $('list').replaceChildren();groups=[];$('slide').dataset.id=''
 for(let i=0;i<items.length;){
  const v=items[i],first=i++
  if(v.deck)while(items[i]?.deck===v.deck)i++
  const b=el('button'),g={first,end:i,button:b},t=el('div'),s=el('span'),sm=el('small')
  groups.push(g);t.className='frame thumb';t.append(media(v))
  sm.textContent=String(groups.length).padStart(2,'0')+'　'+(v.deck?(extension(v.title||'')||'PDF').toUpperCase()+' · '+(i-first)+' стр.':v.sourceCue?cueLabel(v.sourceCue.kind):needsSlides(v)?'Презентация':v.video?'Видео':v.file?'Фото':'Заставка')+(validMacro(v)?' · ◆':'')
  b.title=s.textContent=groupName(v);s.append(sm);b.append(t,s);b.onclick=()=>chooseAt(first)
  b.oncontextmenu=e=>{e.preventDefault();e.stopPropagation();materialMenu(e,g)}
  dropTarget(b,{g},(source,after)=>{if(source.g)transfer(source.g,g,v.block||'',after)})
 }
 for(const block of [...blocks,null]){
  if(blocks.length)blockHeader(block)
  for(const g of groups)if((items[g.first].block||'')===(block?.id||''))$('list').append(g.button)
 }
 catalogId=id4()
 catalog=groups.map(({first,end})=>({first,count:end-first,name:groupName(items[first]),block:blockOf(items[first])?.name||'',pdf:!!items[first].deck}))
 markRows();filterRows();showPre()
}
function move(d){
 const g=groups[activeGroup],other=groups[activeGroup+d]
 if(g&&other)transfer(g,other,items[other.first].block||'',d>0)
}
function removeGroup(g){
 if(locked||!g)return
 const keep=chosen(),chunk=items.slice(g.first,g.end)
 if(chunk[0].deck&&!confirm('Удалить всю презентацию из сценария?'))return
 checkpoint()
 if(chunk.includes(boundCue))stopSource()
 items.splice(g.first,g.end-g.first)
 sel=items.includes(keep)?items.indexOf(keep):Math.max(0,Math.min(g.first,items.length-1))
 list();save()
}
function duplicate(g){
 checkpoint()
 const deck=id4()
 const copy=items.slice(g.first,g.end).map(x=>({...x,...(x.deck?{deck}:{}),alias:(groupName(x).slice(0,72)+' · копия')}))
 items.splice(g.end,0,...copy);sel=g.end;list();save()
}
function editBlock(b,g){
 form(b?'Изменить группу':'Новая группа',[
  ['name','Название',b?.name],['color','Цвет',b?.color||'#648aff','color'],
  ['plan','Начало по плану',b?.plan,'time'],['notice','Напомнить за минут',b?.notice??5,'number',0,120]
 ],data=>{
  if(!data.name)return 'Укажите название'
  checkpoint()
  if(b)Object.assign(b,data)
  else{
   const block={...data,id:id4()};blocks.push(block)
   if(g)items.slice(g.first,g.end).forEach(x=>x.block=block.id)
  }
  arrange()
 })
}
function materialMenu(e,g){
 const x=items[g.first],part=items.slice(g.first,g.end),target=part.includes(chosen())?chosen():x
 menu(e,[
  ['В предпросмотр',()=>{sel=g.first;showPre()}],
  validMacro(target)&&['Выполнить команду',()=>executeMacro(target)],
  x.video&&!locked&&['Параметры видео',()=>videoSettings(x)],
  isStatic(target)&&!locked&&['Режиссёрская команда',()=>macroPanel(target)],
  [part.every(i=>shown.has(i))?'Снять отметку':'Отметить показанным',()=>{const remove=part.every(i=>shown.has(i));part.forEach(i=>remove?shown.delete(i):shown.add(i));markRows();sync()}],
  !locked&&['Переименовать',()=>form('Переименовать',[['name','Название в сценарии',groupName(x)]],d=>{
   if(!d.name)return 'Введите название'
   checkpoint();part.forEach(i=>i.alias=d.name);list();save()
  })],
  !locked&&['Дублировать',()=>duplicate(g)],
  !locked&&['Переместить в группу',()=>menu(e,[['＋ Новая группа',()=>editBlock(null,g)],...blocks.map(b=>[b.name,()=>transfer(g,null,b.id)]),['Без группы',()=>transfer(g,null,'')]])],
  !locked&&['Удалить',()=>removeGroup(g)],
  !locked&&['Отменить действие · Ctrl+Z',undoStack.length?undo:null]
 ])
}
function scenarioMenu(anchor){
 menu(anchor,[
  ['Поиск · Ctrl+F',searchItems],
  !locked&&['＋ Новая группа',()=>editBlock()],
  !locked&&['Шаблоны мероприятий',templates],
  !locked&&['Отменить действие · Ctrl+Z',undoStack.length?undo:null],
  ['Сбросить отметки показа',()=>{shown.clear();markRows();sync()}],
  ['Меню ведущего',()=>mainMenu($('tools'))]
 ])
}
$('more').onclick=()=>scenarioMenu($('more'))
$('list').oncontextmenu=e=>{e.preventDefault();scenarioMenu(e)}
// Захват доступен только на ПК. Потоки не входят в items, .kadr или превью телефона.
let captureItem=null,sourceStream=null,sourceVersion=0
const sourceDialog=$('sourceDialog'),sourcePreview=$('sourcePreview')
// В проекте только описание источника, разрешения и видеопотоки существуют до остановки.
let editingCue=null,boundCue=null,addingCue=false
const cueLabel=kind=>kind==='site'?'Браузер':'Окно'
function siteAddress(text){
 if(typeof text!=='string'||!text.trim()||text.length>4096)throw Error()
 const address=text.trim()
 const url=new URL(address.includes('://')?address:'https://'+address)
 if(url.href.length>4096||!['http:','https:'].includes(url.protocol)||url.username||url.password||url.port==='48731')throw Error()
 return url.href
}
function cueItem(kind,value,name,notes=''){
 if(kind!=='site'&&kind!=='window')throw Error()
 if(kind==='site')value=siteAddress(value)
 else if(typeof value!=='string'||value.length>2048)throw Error()
 return {name:name.trim().slice(0,80)||cueLabel(kind),sub:cueLabel(kind).toUpperCase(),dark:true,
  sourceCue:{kind,value},notes:typeof notes==='string'?notes:''}
}
function cueReady(item){
 return !!item&&item===boundCue&&!!sourceStream?.active
}
function cueCard(item,mode){
 if(mode==='preview'&&cueReady(item))return streamView()
 const card=el('div');card.className='cueCard'
 card.textContent=cueLabel(item.sourceCue.kind)
 if(mode!=='thumb'){
  const title=el('b'),info=el('small')
  title.textContent=labelOf(item)
  info.textContent='Подготовьте источник на ПК'
  card.append(title,info)
 }
 return card
}
function cueControls(){
 const cue=chosen()?.sourceCue
 $('editSource').hidden=!cue
 $('take').textContent=cue&&!cueReady(chosen())?'Подготовить':'В эфир'
}
function openSource(item=null,adding=false){
 if(!window.kadr?.capturePrepare)return toast('Откройте КАДР в Windows')
 if(sourceDialog.open)return
 if(captureItem){
  if(!confirm('Остановить текущий захват? Изображение источника будет убрано из эфира.'))return
  stopSource()
 }else if(boundCue)stopSource()
 editingCue=item;addingCue=adding
 $('sourceTake').textContent=adding?'Добавить и показать':'В эфир'
 const cue=item?.sourceCue
 $('sourceTitle').textContent=item?'Изменить источник':adding?'Добавить в сценарий':'Источник показа'
 $('sourceKind').querySelector('[value="screen"]').disabled=!!item||adding
 $('sourceKind').value=cue?.kind||'site'
 $('sourceName').value=item?.name||''
 $('siteUrl').value=cue?.kind==='site'?cue.value:''
 sourceDialog.showModal();chooseSource()
}
function updateSourceForm(){
 const kind=$('sourceKind').value,screen=kind==='screen'
 $('sourceSaveRow').hidden=screen||(locked&&!editingCue);$('sourceName').hidden=screen||locked
 $('sourceSave').textContent=editingCue?'Сохранить':'В сценарий'
 $('sourceHint').textContent=kind==='site'?'Адрес сохранится в файле сценария. Не используйте личные ссылки с ключами.':
  'В проекте сохранится заголовок окна. Можно выбрать окно перед показом.'
}
function saveSourceCue(){
 const kind=$('sourceKind').value
 if(kind==='screen')return
 if(locked){
  if(editingCue&&sourceStream?.active&&sourcePreview.readyState>=2){
   boundCue=editingCue;sourcePreview.srcObject=null;sourceDialog.close()
   $('sourceOpen').disabled=true;$('sourceStop').hidden=false;$('siteFocus').hidden=kind!=='site'
   $('sourceState').textContent='Подготовлено · '+labelOf(boundCue);showPre()
  }
  return
 }
 const select=$('sourceSelect')
 const value=kind==='site'?$('siteUrl').value:select.value?select.selectedOptions[0].text:select.selectedOptions[0]?.dataset.saved||''
 let item
 const name=$('sourceName').value.trim()||cueLabel(kind)+' '+(items.filter(x=>x.sourceCue?.kind===kind).length+1)
 try{item=cueItem(kind,value,name,editingCue?.notes)}
 catch{$('sourceMessage').textContent='Укажите корректный адрес HTTP или HTTPS без логина и пароля.';return}
 const at=editingCue?items.indexOf(editingCue):items.length
 if(at<0){$('sourceMessage').textContent='Материал уже удалён из сценария.';return}
 checkpoint();if(editingCue){item.block=editingCue.block;item.alias=editingCue.alias}
 items.splice(at,editingCue?1:0,item);sel=at
 if(sourceStream?.active&&sourcePreview.readyState>=2){
  boundCue=item;sourcePreview.srcObject=null
  $('sourceOpen').disabled=true;$('sourceStop').hidden=false;$('siteFocus').hidden=kind!=='site'
  $('sourceState').textContent='Подготовлено · '+item.name
 }
 sourceDialog.close();list();save()
}
function showCapture(kind,item){
 captureItem={name:labelOf(item)||{site:'Браузер КАДР',window:'Захват окна',screen:'Захват экрана'}[kind]}
 boundCue=item
 live=captureItem;paused=board=false;if(item)markPlayed(item)
 sourcePreview.srcObject=null;sourceDialog.close()
 $('sourceOpen').disabled=true;$('sourceStop').hidden=false;$('siteFocus').hidden=kind!=='site'
 $('sourceState').textContent='● '+live.name+' · захват включён'
 if(item===chosen()&&item){$('pre').replaceChildren(streamView());cueControls()}
 output(true)
}
$('addSource').onclick=()=>openSource(null,true)
$('editSource').onclick=()=>openSource(chosen())
$('sourceSave').onclick=saveSourceCue

function streamView(){
 const v=el('video');v.muted=true;v.playsInline=true;v.autoplay=true;v.srcObject=sourceStream
 return v
}
function releaseSource(){
 sourceVersion++
 sourceStream?.getTracks().forEach(t=>{t.onended=null;t.stop()})
 const previous=boundCue
 sourceStream=null;captureItem=null;boundCue=null
 if(previous&&chosen()===previous){$('pre').replaceChildren(cueCard(previous,'preview'));cueControls()}
 sourcePreview.srcObject=null
 $('sourceStop').hidden=$('siteFocus').hidden=true
 $('sourceOpen').disabled=false
 $('sourceState').textContent=''
 window.kadr?.captureClose?.().catch(()=>{})
}
function stopSource(message=''){
 const inShow=captureItem&&live===captureItem
 releaseSource()
 if(inShow){live=null;output(true)}else sync()
 if(sourceDialog.open)sourceDialog.close()
 if(message)toast(message)
}
function sourceBusy(locked){
 for(const id of ['sourceKind','siteUrl','sourceSelect','sourceRefresh'])$(id).disabled=locked
 $('sourcePreviewBtn').hidden=locked
 $('sourceChange').hidden=!locked
 $('sitePreviewFocus').hidden=true
 $('sourceTake').disabled=true
 $('sourceSave').disabled=locked
}
async function chooseSource(){
 const version=++sourceVersion,kind=$('sourceKind').value
 sourceBusy(false);updateSourceForm()
 $('siteUrl').hidden=kind!=='site'
 $('sourceList').hidden=kind==='site'
 $('sourceInfo').textContent={
  site:'Введите адрес сайта. После предпросмотра нажмите «Окно сайта», чтобы управлять страницей. Звук выключен.',
  window:'Выберите отдельное окно. Не сворачивайте его во время показа. Смена вкладки будет видна в зале.',
  screen:'В зале будет виден весь монитор, включая уведомления и пульт, если он открыт на этом экране. Экран зала исключён.'
 }[kind]
 $('sourceMessage').textContent='Только изображение. Проверьте его перед выходом в эфир.'
 $('sourcePreviewBtn').disabled=kind!=='site'
 if(kind==='site')return
 $('sourceSelect').replaceChildren(new Option('Выбрать окно перед показом',''))
 $('sourceSave').disabled=kind==='window'
 try{
  const rows=await window.kadr.captureList(kind)
  if(version!==sourceVersion)return
  const menu=$('sourceSelect')
  if(kind==='screen')menu.replaceChildren()
  for(const row of rows)menu.add(new Option(row.name,row.token))
  if(kind==='window'){
   const previous=editingCue?.sourceCue.kind==='window'?editingCue.sourceCue.value:''
   if(previous){
    const matches=rows.filter(row=>row.name===previous)
    if(matches.length===1)menu.value=matches[0].token
    else{
     const missing=new Option('Уточнить окно · '+previous,'')
     missing.dataset.saved=previous;menu.add(missing);menu.selectedIndex=menu.length-1
     $('sourceHint').textContent='Прежнее окно не найдено однозначно. Выберите нужное окно вручную.'
    }
   }
   $('sourceSave').disabled=false
  }
  $('sourcePreviewBtn').disabled=!rows.length
  if(!rows.length)$('sourceMessage').textContent='Нет доступных источников. Откройте нужное окно и нажмите «Обновить».'
 }catch{if(version===sourceVersion){$('sourceSave').disabled=false;$('sourceMessage').textContent='Не удалось получить список источников.'}}
}
$('sourceOpen').onclick=()=>openSource()
$('sourceKind').onchange=$('sourceRefresh').onclick=chooseSource
$('sourceChange').onclick=()=>{releaseSource();chooseSource()}
$('sourceCancel').onclick=()=>sourceDialog.close()
sourceDialog.onclose=()=>{if(sourceDialog.open)return;editingCue=null;addingCue=false;if(!captureItem&&!boundCue)releaseSource()}
$('sourceStop').onclick=()=>stopSource()
$('siteFocus').onclick=$('sitePreviewFocus').onclick=()=>window.kadr.captureFocus()
window.kadr?.onCaptureLost?.(()=>{if(sourceDialog.open||sourceStream)stopSource('Источник закрыт. Захват остановлен.')})
window.kadr?.onSiteError?.(()=>{if(sourceDialog.open||sourceStream)stopSource('Не удалось загрузить сайт. Проверьте адрес и подключение.')})
$('sourcePreviewBtn').onclick=async()=>{
 const kind=$('sourceKind').value,version=++sourceVersion
 let value=$('sourceSelect').value
 if(kind==='site'){
  try{value=siteAddress($('siteUrl').value)}catch{$('sourceMessage').textContent='Проверьте адрес сайта.';return}
 }else if(!value){$('sourceMessage').textContent='Выберите окно из списка для предпросмотра.';return}
 sourceBusy(true)
 $('sourceMessage').textContent='Подключение…'
 try{
  if(!await window.kadr.capturePrepare(kind,value))throw Error()
  if(version!==sourceVersion)return
  const stream=await navigator.mediaDevices.getDisplayMedia({video:{frameRate:{ideal:30,max:30}},audio:false})
  if(version!==sourceVersion){stream.getTracks().forEach(t=>t.stop());return}
  sourceStream=stream
  stream.getVideoTracks()[0].onended=()=>{if(sourceStream===stream)stopSource('Источник недоступен. Захват остановлен.')}
  sourcePreview.srcObject=stream
  await Promise.race([sourcePreview.play(),delay(15000).then(()=>{throw Error('timeout')})])
  if(version!==sourceVersion)return
  $('sourceMessage').textContent=opened()?'Предпросмотр без звука. Нажмите «В эфир» для показа.':'Подключите экран зала для показа.'
  $('sourceSave').disabled=false
  $('sourceHint').textContent=(kind==='site'?'Адрес':'Заголовок окна')+' сохранится в проекте. Подготовленный источник можно показать с ПК и телефона.'
  $('sitePreviewFocus').hidden=kind!=='site'
  $('sourceTake').disabled=!opened()
 }catch{
  if(version!==sourceVersion)return
  releaseSource();await chooseSource()
  $('sourceMessage').textContent='Не удалось открыть источник. Проверьте адрес или доступ к захвату и повторите.'
 }
}
$('sourceTake').onclick=()=>{
 if(!opened()||!sourceStream?.active||sourcePreview.readyState<2)return
 const kind=$('sourceKind').value
 if(editingCue||addingCue){
  saveSourceCue()
  if(sourceDialog.open)return
 }
 showCapture(kind,boundCue)
}

function poster(){$('poster').replaceChildren(media(breakFile,'poster'));$('pauseName').textContent=breakFile.name}
let mainVideo,auxVideo,position=0,run=true,mirror
function clearOutput(){
 finishTrial('смена')
 if(mainVideo){position=mainVideo.currentTime||0;mainVideo.pause();mainVideo=null}
 auxVideo?.pause();auxVideo=null;mirror=null
}
let videoError=''
function failVideo(v,e){
 if(v!==mainVideo||e?.name==='AbortError')return
 finishTrial('ошибка')
 videoError=e?.name==='NotAllowedError'?'Запуск заблокирован. Нажмите на окно зала.':'Ошибка видео. Проверьте файл и кодек.'
 toast(videoError);sync()
}
function finished(v){return v.done||v.ended||(v.duration>0&&Number.isFinite(v.duration)&&v.currentTime>=v.duration-.08)}
// Дать декодеру время на старт. Срок ограничен даже при ошибке загрузки.
let quietUntil=0
function prioritizePlayback(){pressure('play');lastPlaying=true;quietUntil=performance.now()+4000}
function playbackActive(){return [mainVideo,auxVideo].some(v=>v&&!v.paused&&!v.ended)}
async function waitForPlayback(phone=false){
 while(playbackActive()&&performance.now()<quietUntil+(phone&&$('variant').value==='B'&&freshSample()?.kib===128?4000:0))await delay(150)
}
function startVideo(v){
 if(v===mainVideo&&Math.abs(v.currentTime-clip(live).from)<.001){
  beginTrial(v)
  v.addEventListener('waiting',()=>{if(v===mainVideo&&v.currentTime>0)pressure('stall')})
 }
 prioritizePlayback()
 videoError=''
 if(finished(v)){v.done=false;v.currentTime=clip(live).from}
 run=true
 v.play().catch(e=>failVideo(v,e))
}
function timecode(t){
 const s=Math.floor(t||0)
 return Math.floor(s/60)+':'+String(s%60).padStart(2,'0')
}
function videoInfo(){
 if(!opened())return {label:'▶ Видео',info:'Откройте экран зала на компьютере'}
 if(paused&&live?.video&&!board)return {label:'▶ Продолжить видео',info:'Перерыв · '+timecode(position)}
 if(mainVideo){
  const v=mainVideo
  if(videoError||v.error)return {label:'↻ Повторить',info:videoError||'Ошибка видео'}
  const label=finished(v)?'↻ Сначала':v.paused?'▶ Продолжить':'Ⅱ Стоп-кадр'
  const state=finished(v)?'Завершено':v.paused?'Остановлено':v.readyState<3?'Загрузка':'Идёт видео'
  return {label,info:state+' · '+timecode(v.currentTime)+(Number.isFinite(v.duration)?' / '+timecode(v.duration):'')+(Number.isFinite(stopTime(v))?' · осталось '+timecode(Math.ceil(Math.max(0,stopTime(v)-v.currentTime))):'')}
 }
 return chosen()?.video?{label:'▶ Запустить видео',info:'Готово к запуску · '+chosen().name}:{label:'▶ Видео',info:'',inactive:true}
}
function output(reset=false){
 if(captureItem&&live!==captureItem)releaseSource()
 videoError=''
 clearOutput();if(reset){position=0;run=true}
 const item=current()
 if(item?.video)$('pre').querySelector('video')?.pause()
 $('liveName').textContent=labelOf(item)||'Чёрный экран'
 $('pause').textContent=paused?'▶　Продолжить':'Ⅱ　Пауза'
 $('pause').classList.toggle('active',paused);$('score').textContent=board?'Скрыть':'Показать'
 const view=item?.video&&opened()?el('canvas'):media(item,'monitor');$('live').replaceChildren(view)
 if(opened()){
 const box=win.document.getElementById('stage')
 const out=media(item,paused?'pause':'air')
 box.replaceChildren(out)
 if(item?.video){
 mirror=view;mirror.width=640;mirror.height=360
 if(paused){auxVideo=out;prioritizePlayback()}
 else{mainVideo=out;setupClip(out)}
 previousFrame=0;lastDraw=-Infinity;out.requestVideoFrameCallback(t=>drawMonitor(out,t))
 if(paused)out.play().catch(()=>{if(out.isConnected)toast('Ошибка видео заставки')})
 else{
  out.onerror=()=>failVideo(out)
  for(const name of ['playing','pause','ended','waiting'])out.addEventListener(name,()=>{if(out===mainVideo)sync()})
  if(run)startVideo(out)
 }
 }
 }
 paintTimer(true);sync()
}
function openStage(){
 if(opened()){win.focus();return}
 win=window.open('about:blank','kadrOutput','popup,width=1080,height=608')
 if(!win)return toast('Разрешите всплывающие окна в браузере')
 const d=win.document
 d.open();d.write('<!doctype html><meta charset="utf-8"><title>Кадр • Зал</title><link rel="stylesheet" href="/style.css"><style>body{margin:0;min-width:0;background:#000;overflow:hidden;cursor:none}#stage{width:100vw;height:100vh;border-radius:0;background:#000}.art b{font-size:min(8vw,15vh)}</style><div class="frame" id="stage"></div>');d.close()
 if(!window.kadr)d.ondblclick=()=>d.fullscreenElement?d.exitFullscreen():d.documentElement.requestFullscreen()
 d.onclick=()=>{let v=mainVideo||auxVideo;if(v?.paused&&!v.ended&&(run||paused))v.play().catch(()=>{})}
 win.onbeforeunload=()=>{clearOutput();if(captureItem){live=null;releaseSource();$('live').replaceChildren();$('liveName').textContent='Чёрный экран';paintTimer(true);sync()}}
 output()
 if(window.kadr)window.kadr.reveal().catch(()=>toast('Проверьте подключение монитора'))
 else toast('Перенесите окно на проектор и дважды щёлкните в нём')
}
function updateDisplays(info){
 const select=$('display')
 select.replaceChildren()
 const multi=info.screens.length>1
 if(multi){
  for(const d of info.screens)select.add(new Option(d.name,d.id))
  select.value=String(info.id);select.title=select.selectedOptions[0]?.textContent||'Монитор зала'
 }else select.add(new Option('Подключите второй экран',''))
 select.disabled=!multi
 $('screen').disabled=false
 if(multi&&info.enabled&&!opened())openStage()
 if(captureItem&&(!multi||!info.enabled))stopSource()
 if(sourceStream&&sourceDialog.open)$('sourceTake').disabled=!opened()
 if(!multi)toast('Для показа на одном мониторе нажмите «Экран зала»')
}
$('display').onchange=async e=>updateDisplays(await window.kadr.select(Number(e.target.value)))
$('screen').onclick=async()=>{
 if(!window.kadr||($('display').disabled&&!opened()))return openStage()
 if(opened()){
  clearOutput()
  updateDisplays(await window.kadr.stop())
 }else updateDisplays(await window.kadr.select(Number($('display').value)))
}
window.addEventListener('beforeunload',event=>{
 if(window.kadr&&(locked||revision!==committed)){event.preventDefault();event.returnValue=false;return}
 if(opened())win.close()
})
setInterval(()=>{
 if(window.kadr)$('screen').textContent=opened()?'Закрыть экран':'Открыть экран'
 $('hold').textContent=videoInfo().label
 $('clock').textContent=new Date().toLocaleTimeString('ru-RU')
 $('status').textContent=opened()?'● Экран подключён':'Экран не подключён'
},300)
let lastDraw=0,previousFrame=0
function drawMonitor(v,now){
 if(v!==(mainVideo||auxVideo))return
 v.requestVideoFrameCallback(t=>drawMonitor(v,t))
 if(v===mainVideo&&v.currentTime>=stopTime(v)&&!v.paused&&!v.seeking){endClip(v);return}
 if(v===mainVideo&&previousFrame&&now-previousFrame>120)pressure('stall')
 previousFrame=now
 if(mirror&&v.readyState>=2&&now-lastDraw>=55){
 lastDraw=now
 const ctx=mirror.getContext('2d'),scale=Math.min(640/v.videoWidth,360/v.videoHeight)
 if(Number.isFinite(scale)){
  const w=v.videoWidth*scale,h=v.videoHeight*scale
  ctx.clearRect(0,0,640,360);ctx.drawImage(v,(640-w)/2,(360-h)/2,w,h)
 }
 }
}
const actions={
 prev:()=>chooseAt(sel-1),next:()=>chooseAt(sel+1),directOn:()=>setDirect(true),directOff:()=>setDirect(false),
 advanceOn:()=>setAdvance(true),advanceOff:()=>setAdvance(false),
 take:()=>{
  if(!chosen())return
  if(chosen().sourceCue){
   if(!cueReady(chosen()))return openSource(chosen())
   if(!opened())return toast('Откройте экран зала на компьютере')
   return showCapture(chosen().sourceCue.kind,chosen())
  }
  if(needsSlides(chosen()))return toast('Сначала обработайте презентацию')
  if(isStatic(live))previousStill=live
  live=chosen();board=paused=false;output(true);markPlayed(live)
  // Только выбор. Не вызываем chooseAt и не запускаем следующий материал.
  if(advance&&!live.video&&sel+1<items.length){sel++;showPre()}
  if(!opened())toast('Откройте «Экран зала» для показа')
 },
 pause:()=>{paused=!paused;output()},hide:()=>{if(boundCue&&!captureItem)releaseSource();actions.timerStop();live=null;board=paused=false;output(true)},
 hold:()=>{
  if(!opened())return toast('Откройте экран зала на компьютере')
  if(paused&&live?.video&&!board){run=true;actions.pause();return}
  if(!mainVideo){if(chosen()?.video)actions.take();else toast('Выберите видео в сценарии');return}
  if(mainVideo.error){run=true;output(true);return}
  if(finished(mainVideo)){restartLive();return}
  if(mainVideo.paused)startVideo(mainVideo)
  else{run=false;mainVideo.pause()}
 },
 score:()=>{board=!board;paused=false;output()},zero:()=>resetPoints(),
 up:()=>move(-1),down:()=>move(1),del:()=>removeGroup(groups[activeGroup])
}
let timerLayout={full:false,size:6,place:2}
function changeLayout(key,value){
 if(!Number.isInteger(value))return
 if(key==='full'&&(value===0||value===1))timerLayout.full=!!value
 else if(key==='size'&&value>=3&&value<=16)timerLayout.size=value
 else if(key==='place'&&value>=0&&value<=8)timerLayout.place=value
 else return
 paintTimer(true);sync();save()
}
$('timerFull').onchange=e=>changeLayout('full',Number(e.target.checked))
$('timerPlace').onchange=e=>changeLayout('place',+e.target.value)
$('timerSize').oninput=e=>changeLayout('size',+e.target.value)
let timerDuration=60,remainingMs=0,deadline=0,timerVisible=false,lastTick=''
function clockText(sec){return String(Math.floor(sec/60)).padStart(2,'0')+':'+String(sec%60).padStart(2,'0')}
function remaining(){return deadline?Math.max(0,deadline-performance.now()):remainingMs}
function timerState(){return {layout:timerLayout,visible:timerVisible,running:!!deadline,duration:timerDuration,text:clockText(timerVisible?Math.ceil(remaining()/1000):timerDuration)}}
function paintTimer(force=false){
 if(deadline&&remaining()===0)deadline=remainingMs=0
 const t=timerState(),key=t.text+t.visible+t.running
 if(!force&&lastTick===key)return
 lastTick=key
 const {full,size,place}=timerLayout
 $('timerFull').checked=full
 $('timerSize').disabled=$('timerPlace').disabled=full
 $('timerSize').value=size;$('timerPlace').value=place
 $('timerScale').textContent=Math.round(size/6*100)+'%'
 $('remaining').textContent=t.text
 $('minutes').disabled=$('seconds').disabled=timerVisible
 $('timerStart').disabled=!!deadline
 $('timerStart').textContent=!deadline&&remainingMs?'Продолжить':'Пуск'
 $('timerPause').disabled=!deadline;$('timerStop').disabled=!timerVisible
 for(const box of [$('live'),opened()&&win.document.getElementById('stage')]){
  if(!box)continue
  box.style.setProperty('--timer-space',Math.max(10,size*1.35+4)+'cqw')
  box.dataset.timerRow=timerVisible&&!full?Math.floor(place/3):''
  let node=box.querySelector('.countdown')
  if(!timerVisible){node?.remove();continue}
  if(!node){node=el('div');node.className='countdown';box.append(node)}
  node.classList.toggle('whole',full)
  node.style.setProperty('--scale',size)
  node.style.setProperty('--x',[3,50,97][place%3]+'%')
  node.style.setProperty('--y',[4,50,96][Math.floor(place/3)]+'%')
  node.style.setProperty('--dx',-(place%3)*50+'%')
  node.style.setProperty('--dy',-Math.floor(place/3)*50+'%')
  node.textContent=t.text;node.classList.toggle('urgent',remaining()<=10000)
 }
 if(!force)sync()
}
function setDuration(sec){
 if(timerVisible||!Number.isInteger(sec)||sec<1||sec>35999)return false
 timerDuration=sec;$('minutes').value=Math.floor(sec/60);$('seconds').value=sec%60
 paintTimer(true);return true
}
function configure(){
 const previous=timerDuration
 const m=$('minutes').valueAsNumber,s=$('seconds').valueAsNumber
 if(!Number.isInteger(m)||!Number.isInteger(s)||m<0||m>599||s<0||s>59||!setDuration(m*60+s)){
  toast('Укажите от 00:01 до 599:59');return false
 }
 if(previous!==timerDuration)save()
 sync();return true
}
for(const id of ['minutes','seconds'])$(id).onchange=()=>{if(!timerVisible&&$('minutes').valueAsNumber*60+$('seconds').valueAsNumber>0)configure()}
actions.timerStart=()=>{
 if(deadline||(!timerVisible&&!configure()))return
 timerVisible=true;deadline=performance.now()+(remainingMs||timerDuration*1000);paintTimer()
}
actions.timerPause=()=>{if(deadline){remainingMs=remaining();deadline=0;paintTimer()}}
actions.timerStop=()=>{deadline=remainingMs=0;timerVisible=false;paintTimer(true);sync()}
setInterval(()=>{if(deadline)paintTimer()},100)
const teamName=i=>teams[i].trim()||'Команда '+(i+1)
let roster=crypto.randomUUID()
function results(){
 const grid=el('div'),cols=teams.length<=4?2:teams.length<=9?3:4
 grid.className='results';grid.style.gridTemplateColumns='repeat('+cols+',minmax(0,1fr))'
 const rows=Math.ceil(teams.length/cols)
 grid.style.gridTemplateRows='repeat('+rows+',minmax(0,1fr))'

 const order=teams.map((_,i)=>i)
 if(sortScore)order.sort((a,b)=>points[b]-points[a])
 order.forEach((i,place)=>{
  const card=el('div'),name=el('span'),score=el('b')
  name.textContent=teamName(i);score.textContent=points[i]
  name.style.fontSize='min('+(Math.min(7/cols,78/cols/name.textContent.length))+'cqw,'+(16/rows)+'cqh)'
  score.style.fontSize='min('+(20/cols)+'cqw,'+(42/rows)+'cqh)'
  const style=scoreStyle[i]
  card.style.borderBottom='.55cqw solid '+safeColor(style?.color)
  if(style?.logo){const img=el('img');img.src=url(style.logo);img.className='teamLogo';card.append(img)}
  if(reveal>=0&&place<teams.length-reveal){card.replaceChildren();name.textContent='•••';score.textContent=''}
  card.append(name,score);grid.append(card)
 })
 return grid
}
function scoreUpdate(){points.forEach((v,i)=>$('num'+i).textContent=v);if(board&&!paused)output();else sync()}
function changePoint(i,delta){
 if(!Number.isInteger(i)||i<0||i>=teams.length)return
 if(!Number.isInteger(delta)||Math.abs(delta)>99999)return
 recordScore(teamName(i)+' '+(delta>0?'+':'')+delta)
 points[i]=Math.max(0,points[i]+delta);scoreUpdate()
}
function drawTeams(){
 roster=crypto.randomUUID()
 $('teams').replaceChildren();$('addTeam').disabled=teams.length>=12
 teams.forEach((name,i)=>{
  const row=el('div'),input=el('input'),n=el('b')
  row.className='row';input.value=name;input.maxLength=20;input.placeholder='Команда '+(i+1)
  input.setAttribute('aria-label','Название команды '+(i+1))
  input.oninput=()=>{teams[i]=input.value;scoreUpdate();save()}
  input.onblur=()=>{if(input.value!==teamName(i)){input.value=teams[i]=teamName(i);scoreUpdate();save()}}
  row.oncontextmenu=e=>{e.stopPropagation();teamMenu(e,i)};input.readOnly=locked
  n.id='num'+i;n.textContent=points[i];row.append(input,n)
  for(const delta of [-1,1]){
   const b=el('button');b.textContent=delta>0?'+':'−';b.onclick=()=>changePoint(i,delta);row.append(b)
  }
  const remove=el('button');remove.textContent='×';remove.title='Удалить команду';remove.disabled=teams.length<=2
  remove.onclick=()=>{
   if(teams.length<=2||!confirm('Удалить «'+teamName(i)+'» вместе со счётом?'))return
   teams.splice(i,1);points.splice(i,1);scoreStyle.splice(i,1);scoreHistory=[];reveal=-1;drawTeams();scoreUpdate();save()
  }
  row.append(remove);$('teams').append(row)
 })
}
$('addTeam').onclick=()=>{
 if(teams.length>=12)return
 teams.push('Команда '+(teams.length+1));points.push(0);scoreStyle.push({color:'#648aff'});scoreHistory=[];reveal=-1;drawTeams();scoreUpdate();save()
 $('teams').lastElementChild.querySelector('input').select()
}
function restoreTools(obj){
 restoreExtras(obj?.extras)
 const l=obj?.timerLayout
 timerLayout={full:l?.full===true,size:Number.isInteger(l?.size)&&l.size>=3&&l.size<=16?l.size:6,
  place:Number.isInteger(l?.place)&&l.place>=0&&l.place<=8?l.place:2}
 timerVisible=false;deadline=remainingMs=0
 setDuration(obj?.timerDuration)||setDuration(60)
 points=teams.map(()=>0);drawTeams()
}
$('notes').oninput=()=>{if(chosen()&&!locked){chosen().notes=$('notes').value;save()}}
function pick(accept,multiple,cb){let input=el('input');input.type='file';input.multiple=multiple;input.accept=accept;input.onchange=()=>{if(input.files.length)cb([...input.files])};input.click()}
const formats='image/jpeg,image/png,image/webp,image/gif,video/mp4,video/webm'
const asset=file=>({file,name:file.name,video:file.type.startsWith('video/')||/\.(mp4|webm|m4v)$/i.test(file.name)})
const presentationTypes='ppt pptx pptm pps ppsx ppsm pot potx potm odp otp fodp sxi sti'.split(' ')
const extension=name=>name.toLowerCase().match(/\.([a-z0-9]+)$/)?.[1]
const needsSlides=x=>!!x?.file&&!x.deck&&presentationTypes.includes(extension(x.name))
async function readSlides(file,name,ext){
 const status=$('progress')
 let data
 if(ext==='pdf')data=await file.arrayBuffer()
 else{
  if(!window.kadr?.presentation)throw Error('Для импорта откройте Kadr.exe или добавьте PDF.')
  if(!file.size||file.size>256*1024*1024)throw Error('Размер презентации должен быть от 1 байта до 256 МБ.')
  status.textContent='Подготовка слайдов · '+ext.toUpperCase()
  const result=await window.kadr.presentation(ext,new Uint8Array(await file.arrayBuffer()))
  if(result.error)throw Error(result.error)
  data=result.pdf
 }
 const pdf=await import('./pdf.min.mjs')
 pdf.GlobalWorkerOptions.workerSrc='/pdf.worker.min.mjs'
 const task=pdf.getDocument({data,isEvalSupported:false})
 const deck=crypto.randomUUID(),pages=[]
 try{
  const doc=await task.promise
  for(let i=1;i<=doc.numPages;i++){
   status.textContent='Слайд '+i+' из '+doc.numPages
   const page=await doc.getPage(i),c=el('canvas'),v=page.getViewport({scale:1})
   const viewport=page.getViewport({scale:Math.min(1920/v.width,1440/v.height)})
   c.width=viewport.width;c.height=viewport.height
   await page.render({canvasContext:c.getContext('2d'),viewport}).promise
   const image=await new Promise(r=>c.toBlob(r,'image/png'))
   c.width=c.height=0;page.cleanup()
   if(!image)throw Error()
   pages.push({deck,title:name,name:name+' · '+i,file:image})
  }
  if(!pages.length)throw Error()
  return pages
 }catch{throw Error('Не удалось прочитать слайды. Проверьте файл и защиту паролем.')}
 finally{await task.destroy()}
}
async function addMaterials(files,old){
 if($('add').disabled)return
 const added=[],errors=[],status=$('progress')
 $('add').disabled=$('repair').disabled=$('import').disabled=true
 status.hidden=false
 try{
  for(const file of files){
   const name=old?.name||file.name,ext=extension(name)
   try{
    if(ext==='pdf'||presentationTypes.includes(ext))added.push(...await readSlides(file,name,ext))
    else if(/^(image|video)\//.test(file.type)||/^(jpe?g|png|gif|webp|mp4|webm|m4v)$/.test(ext))added.push(asset(file))
    else throw Error('Формат не поддерживается. Экспортируйте презентацию в PDF.')
   }catch(e){errors.push(name+' — '+e.message)}
  }
  if(added.length){
   const at=old?items.indexOf(old):items.length
   if(at<0)return
   if(locked)return
   checkpoint()
   if(old){added[0].notes=old.notes;for(const x of added)x.block=old.block}
   items.splice(at,old?1:0,...added)
   sel=at;list();save()
  }
 }finally{
  status.hidden=true;status.textContent=''
  $('add').disabled=$('repair').disabled=$('import').disabled=false
 }
 if(errors.length)alert('Не добавлены файлы\n'+errors.join('\n'))
}
$('add').onclick=()=>pick([formats,'application/pdf','.pdf',...presentationTypes.map(t=>'.'+t)].join(','),true,files=>addMaterials(files))
$('repair').onclick=()=>{
 const old=chosen()
 if(needsSlides(old))addMaterials([old.file],old)
}
function setPause(item){breakFile=item;poster();if(paused)output();save()}
$('setPause').onclick=()=>pick(formats,false,([f])=>presentationTypes.includes(extension(f.name))?toast('Добавьте презентацию через «＋ Файлы»'):setPause(asset(f)))
$('defaultPause').onclick=()=>setPause(rest)
// Большие ролики копируем один раз в файловое хранилище этого профиля.
// В IndexedDB остаются ссылки. Для экспорта всегда используются реальные Blob.
const delay=ms=>new Promise(resolve=>setTimeout(resolve,ms))
// Замеры остаются на ПК. В A Rust только измеряет, в B задаёт пределы OPFS.
let sample=null,trial=null,lastPlaying=false
const logRows=[]
function freshSample(){return sample&&performance.now()-sample.time<2000?sample:null}
function pressure(state){window.kadr?.pressure?.(state).catch(()=>{})}
function copyBudget(){
 const playing=playbackActive()
 const standard=playing?{kib:512,ms:250}:{kib:2048,ms:85}
 const data=freshSample()
 if($('variant').value==='A'||!data)return standard
 return {kib:Math.min(data.kib,standard.kib),ms:Math.max(data.ms,standard.ms)}
}
window.kadr?.onDisk?.(data=>{
 sample=data&&{...data,time:performance.now()}
 if(trial&&sample?.busy>=0)trial.disk.push(sample.busy)
})
setInterval(()=>{
 const now=playbackActive()
 if(now!==lastPlaying){lastPlaying=now;pressure(now?'play':'stop')}
 const d=freshSample(),b=copyBudget()
 if(!$('lab').hidden)$('diskStatus').textContent=d?'Диск '+(d.busy<0?'н/д':d.busy+'%')+' · '+b.kib+' КиБ / '+b.ms+' мс':'Rust недоступен · режим A'
 if(trial&&trial.mode==='B'&&!d)trial.failed=true
 if($('lab').hidden)return
 $('variant').options[1].disabled=!d
},250)
$('variant').options[1].disabled=true
function beginTrial(v){
 if($('lab').hidden)return
 finishTrial('повтор')
 const t=trial={v,mode:$('variant').value,time:performance.now(),disk:[],bytes:0,waiting:0,
  size:live.file.size,first:null,last:null,gap:0,dropped:v.getVideoPlaybackQuality().droppedVideoFrames,
  dirty:revision!==committed,failed:!freshSample(),abort:new AbortController()}
 $('variant').disabled=true
 $('measurement').textContent=t.mode+' · Измеряю первые 10 секунд…'
 const on=(name,cb)=>v.addEventListener(name,cb,{signal:t.abort.signal})
 on('waiting',()=>{if(t.first!==null){t.waiting++}})
 on('pause',()=>finishTrial(v.ended?'конец':'пауза'))
 on('error',()=>finishTrial('ошибка'))
 function frame(){
  if(trial!==t)return
  const now=performance.now()
  if(t.first===null)t.first=Math.round(now-t.time)
  if(t.last!==null){
   const gap=Math.round(now-t.last)
   t.gap=Math.max(t.gap,gap)

  }
  t.last=now
  v.requestVideoFrameCallback(frame)
 }
 v.requestVideoFrameCallback(frame)
 t.timer=setTimeout(()=>finishTrial('10 с'),10000)
}
function finishTrial(reason){
 const t=trial
 if(!t)return
 trial=null;clearTimeout(t.timer);t.abort.abort()
 const dropped=t.v.getVideoPlaybackQuality().droppedVideoFrames-t.dropped
 const peak=t.disk.length?Math.max(...t.disk):null
 const avg=t.disk.length?Math.round(t.disk.reduce((a,b)=>a+b)/t.disk.length):null
 const mode=t.mode==='B'&&t.failed?'B (сбой Rust)':t.mode
 logRows.push([mode,reason,Math.round(performance.now()-t.time),t.size,+t.dirty,t.bytes,t.first,t.gap,dropped,t.waiting,avg,peak,t.disk.length])
 $('measurement').textContent=mode+' · '+reason+' · Первый кадр '+(t.first??'—')+' мс · Макс. интервал '+t.gap+' мс · Потеряно '+dropped+' · Диск ср. '+(avg??'—')+'% / пик '+(peak??'—')+'%'
 $('variant').disabled=false
 $('csv').disabled=false
}
$('csv').onclick=()=>{
 const header='Режим;Итог;Длительность мс;Размер видео байт;Есть несохранённые изменения;Записано OPFS байт;Первый кадр мс;Макс интервал мс;Потеряно кадров;Ожидания;Диск среднее %;Диск пик %;Замеров диска'
 const a=el('a')
 a.href=URL.createObjectURL(new Blob(['\uFEFF'+header+'\r\n'+logRows.map(row=>row.join(';')).join('\r\n')],{type:'text/csv;charset=utf-8'}))
 a.download='КАДР-тест.csv';a.click();setTimeout(()=>URL.revokeObjectURL(a.href),30000)
}

const videoKeys=new WeakMap()
let directory,writing=false,revision=0,committed=0,saving,rotateOnSave=false,rotationPending=false
async function videoDirectory(){
 if(!directory)directory=await (await navigator.storage.getDirectory()).getDirectoryHandle('kadr-video',{create:true})
 return directory
}
async function localItem(item){
 const file=item.file
 if(!item.video||!file||file.size<8*1024*1024||!navigator.storage?.getDirectory)return item
 let key=videoKeys.get(file)
 if(!key){
  const dir=await videoDirectory()
  key=crypto.randomUUID()
  const handle=await dir.getFileHandle(key,{create:true}),writer=await handle.createWritable()
  try{
   for(let pos=0;pos<file.size;){
    await waitForPlayback()
    if(!items.includes(item)&&breakFile!==item){await writer.abort();await dir.removeEntry(key);return item}
    const len=Math.min(copyBudget().kib*1024,file.size-pos)
    await writer.write(await file.slice(pos,pos+len).arrayBuffer())
    pos+=len
    if(trial)trial.bytes+=len
    $('save').textContent='Копирование видео · '+Math.floor(100*pos/file.size)+'%'
    if(pos<file.size)await delay(copyBudget().ms)
   }
   await writer.close()
   videoKeys.set(file,key)
  }catch(e){await writer.abort().catch(()=>{});throw e}
 }
 return {...item,file:null,videoKey:key,videoSize:file.size,videoType:file.type}
}
async function restoreVideos(obj){
 for(const item of [...obj.items,obj.breakFile]){
  if(item?.video&&!item.file&&item.videoKey){
   const handle=await (await videoDirectory()).getFileHandle(item.videoKey)
   const source=await handle.getFile()
   if(source.size!==item.videoSize)throw Error('video')
   item.file=new File([source],item.name,{type:item.videoType})
   videoKeys.set(item.file,item.videoKey)
   delete item.videoKey;delete item.videoSize;delete item.videoType
  }
 }
}
async function cleanVideos(current,backup){
 if(!navigator.storage?.getDirectory)return
 const keep=new Set()
 for(const obj of [current,backup])if(obj)for(const item of [...obj.items,obj.breakFile])if(item?.videoKey)keep.add(item.videoKey)
 const dir=await videoDirectory()
 for await(const key of dir.keys())if(!ready&&/^[a-f0-9-]{36}$/.test(key)&&!keep.has(key)){await dir.removeEntry(key);await delay(freshSample()?.cleanup||300)}
}
function save(){
 if(!db||!ready)return
 revision++
 clearTimeout(saving);$('save').textContent='Сохранение…'
 saving=setTimeout(writeSnapshot,500)
}
async function writeSnapshot(){
 if(writing)return
 writing=true
 const rev=revision
 try{
  const local=[]
  for(const item of [...items])local.push(await localItem(item))
  const pauseItem=await localItem(breakFile)
  if(rev!==revision)return
 const tx=db.transaction('show','readwrite'), store=tx.objectStore('show')
 const snapshot={extras:projectExtras(),items:local,breakFile:pauseItem,teams,timerDuration,timerLayout,pads,queue,idx,repeat,savedAt:Date.now()}
 const rotate=rotateOnSave&&!rotationPending
 if(rotate){
  rotationPending=true
  const old=store.get(1)
  old.onsuccess=()=>{
   if(old.result)store.put(old.result,2)
   store.put(snapshot,1)
  }
 }else if(rotationPending){tx.abort();save();return}
 else store.put(snapshot,1)
 tx.oncomplete=()=>{
  committed=rev
  if(rotate){rotateOnSave=false;rotationPending=false}
  if(rev===revision)$('save').textContent='Сохранено на этом ПК'
 }
 tx.onabort=()=>{
  if(rotate)rotationPending=false
  $('save').textContent='Не сохранено. Проверьте место на диске.'
 }
 }catch{
  $('save').textContent='Не сохранено. Проверьте файл и место на диске.'
 }finally{
  writing=false
  if(revision!==rev){clearTimeout(saving);saving=setTimeout(writeSnapshot,350)}
 }
}
let music=new Audio();let queue=[],idx=0,repeat="off"
let manual=false,voice=false,stream,ctx,raf
function volume(){
 $('duck').classList.toggle('active',manual);$('duck').textContent=manual?'Вернуть звук':'Приглушить'
 $('db').textContent=$('gate').value+' дБ';$('pct').textContent=$('low').value+'%'
}
setInterval(()=>{if(ready)mixAudio()},30)
function restoreMusic(obj){
 queue=Array.isArray(obj?.queue)?obj.queue.filter(f=>f instanceof Blob):track?[track]:[]
 idx=Math.min(Math.max(0,obj?.idx|0),Math.max(0,queue.length-1))
 repeat=['off','one','all'].includes(obj?.repeat)?obj.repeat:'off'
 $('repeat').value=repeat;setTrack(idx,false)
}
function setTrack(n,play){
 stopTail()
 if(play&&track&&!music.paused&&audioPrefs.cross&&queue[n]!==track){
  tail=music;fadeStart=performance.now();fadeLength=audioPrefs.cross*1000
  music=new Audio();music.volume=0
  for(const name of ['onplay','onpause','onended','ontimeupdate','ondurationchange','onemptied']){music[name]=tail[name];tail[name]=null}
 }
 idx=n;track=queue[idx]
 music.pause()
 if(track){music.src=url(track);if(play)playMusic()}
 else{music.removeAttribute('src');music.load()}
 drawQueue()
}
function playMusic(){music.play().catch(e=>{if(e.name!=='AbortError')toast('Не удалось запустить трек')})}
function drawQueue(){
 $('song').textContent=track?(idx+1)+' / '+queue.length+' · '+track.name:'Очередь пуста'
 $('queue').replaceChildren()
 queue.forEach((f,i)=>{
  const row=el('div');row.className='row'
  function btn(label,fn,tip){const b=el('button');b.textContent=label;b.title=tip||label;b.onclick=fn;row.append(b);return b}
  const b=btn((i+1)+'　'+f.name,()=>{setTrack(i,true);save()});b.classList.toggle('blue',i===idx)
  btn('↑',()=>order(i,i-1),'Выше').disabled=i===0
  btn('↓',()=>order(i,i+1),'Ниже').disabled=i===queue.length-1
  btn('×',()=>{
   queue.splice(i,1)
   if(i===idx)setTrack(Math.max(0,Math.min(idx,queue.length-1)),false)
   else{if(i<idx)idx--;drawQueue()}
   save()
  },'Убрать из очереди')
  $('queue').append(row)
 });sync()
}
function order(i,j){
 if(!queue[j])return
 ;[queue[i],queue[j]]=[queue[j],queue[i]]
 if(idx===i)idx=j;else if(idx===j)idx=i
 drawQueue();save()
}
function jump(n){
 if(!queue.length)return
 setTrack((n+queue.length)%queue.length,true);save()
}
$('track').onclick=()=>pick('audio/*',true,files=>{
 const empty=!queue.length;queue.push(...files)
 if(empty)setTrack(0,false);else drawQueue();save()
})
$('repeat').onchange=e=>{repeat=e.target.value;save()}
actions.music=()=>{if(!track)return toast('Добавьте музыку в очередь');if(music.paused)playMusic();else music.pause()}
actions.mPrev=()=>jump(idx-1);actions.mNext=()=>jump(idx+1)
music.onplay=()=>{$('music').textContent='Ⅱ Пауза';sync()}
music.onpause=()=>{$('music').textContent='▶ Пуск';sync()}
music.onended=()=>{
 if(repeat==='one'){music.currentTime=0;playMusic()}
 else if(idx+1<queue.length||repeat==='all')jump(idx+1)
 else sync()
}

actions.duck=()=>{manual=!manual;volume();sync()}
function off(){cancelAnimationFrame(raf);stream?.getTracks().forEach(t=>t.stop());stream=null;ctx?.close();ctx=null;voice=false;$('level').value=-70;$('mic').textContent='Подключить аудиовход'}
async function connect(id){
 off()
 try{
 stream=await navigator.mediaDevices.getUserMedia({audio:{deviceId:id?{exact:id}:undefined,autoGainControl:false,noiseSuppression:false,echoCancellation:false}})
 const devices=await navigator.mediaDevices.enumerateDevices();$('devices').replaceChildren()
 for(const d of devices.filter(d=>d.kind==='audioinput'))$('devices').add(new Option(d.label,d.deviceId))
 $('devices').value=stream.getAudioTracks()[0].getSettings().deviceId
 stream.getAudioTracks()[0].onended=off
 ctx=new AudioContext();await ctx.resume()
 const analyser=ctx.createAnalyser();ctx.createMediaStreamSource(stream).connect(analyser)
 const buf=new Float32Array(analyser.fftSize);let until=0
 $('mic').textContent='Отключить аудиовход'
 function tick(){
 analyser.getFloatTimeDomainData(buf);const db=10*Math.log10(buf.reduce((v,n)=>v+n*n,0)/buf.length+1e-10)
 $('level').value=db;if(db>+$('gate').value)until=performance.now()+550;voice=performance.now()<until;raf=requestAnimationFrame(tick)
 }
 tick()
 }catch{off();toast('Проверьте доступ к микрофону и выбранный вход')}
}
$('devices').onchange=()=>connect($('devices').value)
$('mic').onclick=()=>stream?off():connect($('devices').value)
const playing=new Set(),keys='1234567890-='
function playPad(i){
 if(pads[i]){let a=new Audio(url(pads[i]));playing.add(a);a.onended=()=>playing.delete(a);a.play().catch(()=>{playing.delete(a);toast('Не удалось запустить звук')});return}
}
actions.stop=()=>{playing.forEach(a=>a.pause());playing.clear()}
function drawBindings(){
 const menu=$('binding'),index=Math.max(0,menu.selectedIndex)
 menu.replaceChildren()
 pads.forEach((f,i)=>menu.add(new Option('Alt + '+keys[i]+' · '+(f?.name||'Свободно'),i)))
 menu.selectedIndex=index
 menu.onchange()
}
$('binding').onchange=()=>{
 $('clearSound').disabled=$('trySound').disabled=!pads[+$('binding').value]
}
function bindSound(i,f){pads[i]=f;drawBindings();save();sync()}
$('assignSound').onclick=()=>{
 const index=+$('binding').value
 pick('audio/*',false,([file])=>bindSound(index,file))
}
$('clearSound').onclick=()=>bindSound(+$('binding').value,null)
$('trySound').onclick=()=>playPad(+$('binding').value)
pads.forEach((_,i)=>actions['pad'+i]=()=>playPad(i))
const sections={mix:'mixer',yaTab:'yaPanel',inputTab:'inputPanel'}
for(const key of Object.keys(sections))$(key).onclick=()=>{
 for(const [id,panel] of Object.entries(sections)){$(panel).hidden=id!==key;$(id).classList.toggle('blue',id===key)}
}
function progress(){
 const duration=Number.isFinite(music.duration)?music.duration:0
 $('seek').disabled=!duration
 $('seek').value=duration?music.currentTime/duration*1000:0
 $('songTime').textContent=timecode(music.currentTime)+' / '+timecode(duration)
}
music.ontimeupdate=music.ondurationchange=music.onemptied=progress
$('seek').oninput=e=>{if(Number.isFinite(music.duration))music.currentTime=music.duration*e.target.value/1000}
progress()
function toggleTest(){
 const panel=$('lab')
 panel.hidden=!panel.hidden
 if(panel.hidden){
  finishTrial('скрыто')
  $('variant').value='B'
 }else panel.scrollIntoView({block:'nearest'})
}
$('closeTest').onclick=toggleTest
document.onkeydown=e=>{
 if(ready&&!workspace.open&&!sourceDialog.open&&!$('modal').open&&e.ctrlKey&&e.shiftKey&&e.key==='F12'&&!e.repeat){
  e.preventDefault();toggleTest();return
 }
 if(workspace.open)return
 if(!popup.hidden||!ready||sourceDialog.open||$('modal').open||/INPUT|TEXTAREA|SELECT|BUTTON/.test(e.target.tagName)&&e.key==='Enter'||/INPUT|TEXTAREA|SELECT/.test(e.target.tagName)||e.repeat)return
 let i=keys.indexOf(e.key),cmd=e.altKey&&i>=0?'pad'+i:({ArrowLeft:'prev',ArrowRight:'next',Enter:'take'})[e.key]
 if(cmd){e.preventDefault();actions[cmd]()}
}
let yaState=null,mediaPending=false
function enableMedia(on){
 yaState=on?{keys:true,name:'Общие медиаклавиши Windows'}:null
 $('fallbackKeys').hidden=on
 $('yaOff').hidden=$('yaTransport').hidden=!on
 $('yaStatus').textContent=on?'Управление с компьютера и телефона включено':'Управление выключено'
 sync()
}
$('fallbackKeys').onclick=()=>{
 if(!window.kadr?.windowsMedia)return toast('Откройте Kadr.exe в Windows')
 if(confirm('Команды с ПК и подключённого телефона получит активный плеер Windows. Это может быть другое приложение. Включить медиаклавиши?'))enableMedia(true)
}
$('yaOff').onclick=()=>{
 enableMedia(false)
 window.kadr.windowsMedia('','close').catch(()=>{})
}
for(const [id,cmd] of [['yaPrev','prev'],['yaToggle','toggle'],['yaNext','next']]){
 actions[id]=async()=>{
  if(!yaState||mediaPending)return
  const active=yaState
  mediaPending=true
  try{
   const result=await window.kadr.windowsMedia('kadr-media-keys',cmd)
   if(active===yaState)$('yaStatus').textContent=result?.ok?'Команда передана Windows':'Не удалось передать команду. Проверьте плеер и доступность Windows PowerShell.'
  }catch{if(active===yaState)$('yaStatus').textContent='Ошибка управления плеером'}
  finally{mediaPending=false}
 }
}

for(const [id,fn] of Object.entries(actions))if($(id))$(id).onclick=()=>{fn();$(id).blur()}
let remote=false
async function post(path,data){const r=await fetch('/'+path,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(data)});if(!r.ok)throw Error();return r.json()}
function sync(){
 if(remote)post('state',{...phoneExtras(),catalogId,catalog,sel,activeGroup,direct,advance,board,ya:yaState,rev:frameRevision,tracks:queue.map(f=>f.name),idx,playing:!music.paused,video:videoInfo(),prepareSource:!!chosen()?.sourceCue&&(!cueReady(chosen())||!opened()),preVideo:!!chosen()?.video,screen:opened(),live:labelOf(current())||'Чёрный экран',pre:labelOf(chosen())||'—',pause:paused,duck:manual,pads:pads.map(f=>f?.name||null),roster,teams:teams.map((_,i)=>teamName(i)),points,timer:timerState()}).catch(()=>{})
}
const sse=new EventSource('/events');sse.onerror=()=>{remote=false;shareNotes=false;lastPhone=0;$('modal').close();toast('Связь с сервером потеряна. Переподключите телефон.')}
sse.onmessage=e=>{
 lastPhone=Date.now()
 if(phoneAction(e.data))return
 if(e.data==='take'&&chosen()?.sourceCue&&(!cueReady(chosen())||sourceDialog.open||!opened()))return sync()
 const layout=/^layout:(full|size|place):(\d{1,2})$/.exec(e.data)
 if(layout){changeLayout(layout[1],Number(layout[2]));return}
 const point=/^point:([a-f0-9-]{36}):(\d{1,2}):([+-])$/.exec(e.data)
 if(point){if(point[1]===roster)changePoint(+point[2],point[3]==='+'?1:-1);return}
 const duration=/^(duration|countdown):(\d{1,5})$/.exec(e.data)
 if(duration){if(setDuration(+duration[2])){save();if(duration[1]==='countdown')actions.timerStart();else sync()}return}
 const pick=/^pick:([a-f0-9-]{36}):(\d+)$/.exec(e.data)
 if(pick){
  if(pick[1]===catalogId)chooseAt(Number(pick[2]))
  else sync()
  return
 }
 const m=/^(cue|song|upSong|downSong)(\d+)$/.exec(e.data)
 if(m){
  const i=+m[2]
  if(m[1]==='cue')chooseAt(i)
  else if(queue[i]){if(m[1]==='song')jump(i);else order(i,i+(m[1]==='upSong'?-1:1))}
 }else actions[e.data]?.()
 sync()
}
setInterval(sync,1200)
function qr(){
 let address=$('addresses').value
 if(!address)return
 const q=qrcode(0,'M');q.addData(address);q.make();$('qr').innerHTML=q.createSvgTag(5,20);$('url').textContent=address
}
$('addresses').onchange=qr
$('phone').onclick=async()=>{
 if(!remote){
 const options=await post('enable',{on:true});if(!options.length)return toast('Не найден адрес Wi-Fi. Подключите компьютер к сети.')
 remote=true;$('addresses').replaceChildren();options.forEach(a=>$('addresses').add(new Option(a.split('#')[0],a)));qr();refreshFrames();sync()
 }
 $('modal').showModal()
}
$('close').onclick=()=>$('modal').close()
$('disconnect').onclick=async()=>{await post('enable',{on:false});remote=false;shareNotes=false;lastPhone=0;$('modal').close()}
function init(saved){
 restoreTools(saved)
 groupOld()
 list();poster();drawBindings();output();volume();ready=true

 restoreMusic(saved)

}
const startup=$('startup')
startup.oncancel=e=>e.preventDefault()
startup.showModal()
if(window.kadr){window.kadr.listen(updateDisplays);window.kadr.displays().then(updateDisplays)}
else $('display').hidden=true
async function begin(saved,rotate=false){
 if(ready)return
 if(saved){
  $('resume').disabled=$('backup').disabled=$('fresh').disabled=true
  try{await restoreVideos(saved)}catch{
   $('summary').textContent='Не удалось прочитать видео. Откройте резервную копию или новый проект.'
   $('backup').disabled=$('fresh').disabled=false
   return
  }
 }
 rotateOnSave=rotate
 if(saved){
  ;({items,breakFile,teams,track}=saved)
  Object.assign(pads,saved.pads)
 }else if(rotate)items=[]
 startup.close()
 $('resume').onclick=$('fresh').onclick=$('backup').onclick=null
 init(saved)
}
function startupError(){
 db=null;begin();toast('Не удалось прочитать проекты. Используйте «Сохранить в файл».')
}
const req=indexedDB.open('Kadr1',1)
req.onupgradeneeded=()=>req.result.createObjectStore('show')
req.onerror=startupError
req.onsuccess=()=>{
 db=req.result
 const store=db.transaction('show').objectStore('show')
 const read=store.get(1),backup=store.get(2)
 store.transaction.oncomplete=()=>{if(!ready)cleanVideos(read.result,backup.result).catch(()=>{})}
 read.onerror=startupError
 read.onsuccess=()=>{
  const saved=read.result
  if(!saved){begin();return}
  const when=saved.savedAt?new Date(saved.savedAt).toLocaleString('ru-RU',{dateStyle:'short',timeStyle:'short'})+' · ':''
  const total=new Set(saved.items.map((v,i)=>v.deck||i)).size
  $('summary').textContent=when+'В сценарии: '+total+' · Треков: '+(saved.queue?.length??(saved.track?1:0))
  $('resume').disabled=$('fresh').disabled=false
  $('resume').onclick=()=>begin(saved)
  $('fresh').onclick=()=>begin(null,true)
  $('resume').focus()
 }
 backup.onsuccess=()=>{
  if(!backup.result||ready)return
  $('backup').hidden=false
  $('backup').onclick=()=>{
   const other=db.transaction('show').objectStore('show').get(2)
   other.onsuccess=()=>{if(other.result)begin(other.result,true)}
   other.onerror=()=>$('summary').textContent='Не удалось прочитать резервную копию'
  }
 }
}

// Самодостаточный файл сценария. Медиаданные хранятся за заголовком без преобразования в текст.
$('export').onclick=()=>{
 const parts=[],index=[],seen=new Map()
 const header=JSON.stringify({extras:projectExtras(),items,breakFile,teams:teams.slice(0,2),extraTeams:teams.slice(2),timerDuration,timerLayout,pads,queue,idx,repeat},(k,v)=>{
  if(!(v instanceof Blob))return v
  if(seen.has(v))return {blob:seen.get(v)}
  const i=parts.push(v)-1;seen.set(v,i)
  index.push([v.size,v.type,v.name||'Слайд'])
  return {blob:i}
 })
 const json=new TextEncoder().encode(JSON.stringify({version:1,index,header}))
 const link=el('a')
 link.href=URL.createObjectURL(new Blob([new Uint32Array([json.length]),json,...parts]))
 link.download='Сценарий.kadr';link.click();setTimeout(()=>URL.revokeObjectURL(link.href),60000)
}
$('import').onclick=()=>pick('.kadr',false,async ([file])=>{
 try{
  const size=new DataView(await file.slice(0,4).arrayBuffer()).getUint32(0,true)
  if(size>32*1024*1024)throw Error()
  const data=JSON.parse(await file.slice(4,4+size).text())
  if(data.version!==1)throw Error()
  let offset=4+size
  const files=data.index.map(([length,type,name])=>{
   if(!Number.isSafeInteger(length)||length<0||typeof name!=='string')throw Error()
   const part=file.slice(offset,offset+length);offset+=length
   return new File([part],name,{type})
  })
  const obj=JSON.parse(data.header,(k,v)=>v&&typeof v==='object'&&Object.hasOwn(v,'blob')?files[v.blob]:v)
  if(Array.isArray(obj.teams)&&Array.isArray(obj.extraTeams))obj.teams=obj.teams.concat(obj.extraTeams)
  if(offset!==file.size||!Array.isArray(obj.items)||!obj.pads||obj.pads.length!==12||!Array.isArray(obj.teams)||obj.teams.length<2||obj.teams.length>12||!obj.teams.every(t=>typeof t==='string'&&t.length<=20)||!obj.breakFile)throw Error()
  if(![...obj.items,obj.breakFile].every(x=>x&&!Object.hasOwn(x,'videoKey')&&typeof x.name==='string'&&(!x.file||x.file instanceof Blob)))throw Error()
  if(obj.breakFile.sourceCue)throw Error()
  obj.items=obj.items.map(x=>x.sourceCue?{...cueItem(x.sourceCue.kind,x.sourceCue.value,x.name,x.notes),block:x.block,alias:x.alias}:x)
  if(!confirm('Заменить текущий сценарий? Показ в зале вернётся к заставке.'))return
  music.pause();stopTail();actions.stop();manual=false;volume();sel=0;live=start;board=paused=false
  ;({items,breakFile,teams,track}=obj);Object.assign(pads,obj.pads)
  restoreTools(obj);groupOld();restoreMusic(obj)

  list();poster();drawBindings();scoreUpdate();output(true);save()
 }catch{toast('Не удалось открыть файл сценария')}
})

const cache=new WeakMap(),thumbCache=new WeakMap()
async function postcard(item,full){
 const key=full||!item.video?cache:thumbCache
 if(cache.has(item))return cache.get(item)
 if(key.has(item))return key.get(item)
 const job=(async()=>{
  if(!item.file)return []
  const v=media(item,'postcard'),canvas=el('canvas'),ctx=canvas.getContext('2d')
  canvas.width=544;canvas.height=306
  function wait(event){return new Promise((ok,no)=>{
   const timer=setTimeout(()=>no(Error('timeout')),4000)
   v['on'+event]=()=>{clearTimeout(timer);ok()}
   v.onerror=()=>{clearTimeout(timer);no(Error('media'))}
  })}
  const result=[]
  try{
   if(item.video){if(v.readyState<1)await wait('loadedmetadata')}
   else await v.decode()
   const w=v.videoWidth||v.naturalWidth,h=v.videoHeight||v.naturalHeight
   const z=Math.min(544/w,306/h)
   for(const at of item.video?(full?[.09,.31,.54,.79]:[.09]):[0]){
    if(item.video){await waitForPlayback(true);const got=wait('seeked');v.currentTime=v.duration*at;await got}
    ctx.fillStyle='#08090c';ctx.fillRect(0,0,544,306)
    ctx.drawImage(v,(544-w*z)/2,(306-h*z)/2,w*z,h*z)
    result.push(canvas.toDataURL('image/jpeg',.72))
   }
  }catch{}finally{if(item.video){v.removeAttribute('src');v.load()}}
  return result
 })()
 key.set(item,job);return job
}
async function refreshFrames(){
 if(!remote||phoneRole==='helper')return
 const rev=++frameRevision,base=sel
 void sync()
 const rows=items.slice(sel,sel+6).map((v,n)=>({n:base+n,name:labelOf(v),sub:v.sub,video:v.video,dark:v.dark,art:!v.file,frames:[]}))
 for(let n=0;n<rows.length;n++){
  if(!remote||rev!==frameRevision)return
  if(items[base+n].video){
   await delay(n?200:450)
   await waitForPlayback(true)
   if(!remote||rev!==frameRevision)return
  }
  const frames=await postcard(items[base+n],n===0)
  if(!remote||rev!==frameRevision)return
  rows[n].frames=n?frames.slice(0,1):frames
  if(n===0||n===rows.length-1)await post('frames',{rev,rows}).catch(()=>{})
 }
 if(!rows.length)post('frames',{rev,rows}).catch(()=>{})
}


// Настройки показа. В файле нет разрешений, подключений или текущего состояния эфира.
const clamp=(v,min,max,fallback)=>Number.isFinite(v)?Math.max(min,Math.min(max,v)):fallback
let audioPrefs={},scoreStyle=[]
const endings=[['freeze','Последний кадр'],['pause','Заставка перерыва'],['black','Чёрный экран'],['slide','Следующий слайд'],['return','Предыдущий слайд'],['loop','Повторять']]
function clip(x){
 const c=x?.clip||{}
 return {from:clamp(c.from,0,864000,0),to:clamp(c.to,0,864000,0),gain:clamp(c.gain,0,100,100),mute:c.mute===true,end:endings.some(([id])=>id===c.end)?c.end:'freeze'}
}
function videoSettings(x){
 const c=clip(x)
 form('Видео · '+labelOf(x),[
  ['from','Начало, с',c.from,'number',0,864000],['to','Конец, с · 0 до конца',c.to,'number',0,864000],
  ['gain','Громкость, %',c.gain,'number',0,100],['mute','Без звука',c.mute,'checkbox'],['end','После ролика',c.end,endings]
 ],d=>{
  if(d.to&&d.to<=d.from)return 'Конец должен быть позже начала'
  const video=live===x?mainVideo:chosen()===x?$('pre').querySelector('video'):null
  if(video?.duration&&d.from>=video.duration)return 'Начало за пределами ролика'
  checkpoint();x.clip=d;save()
  if(x===live&&mainVideo){applyClip(mainVideo);if(mainVideo.currentTime<d.from)seekLive(d.from)}
 })
}
function applyClip(v){const c=clip(live);v.volume=c.gain/100;v.muted=c.mute}
function stopTime(v){
 const end=clip(live).to
 return Math.min(end||Infinity,v.duration||Infinity)
}
function seekLive(time){
 const v=mainVideo;if(!v||!Number.isFinite(time))return
 v.done=false;v.currentTime=Math.max(clip(live).from,Math.min(time,stopTime(v)-.05))
}
function restartLive(){
 if(!mainVideo)return
 seekLive(clip(live).from);startVideo(mainVideo)
}
function endClip(v){
 if(v!==mainVideo||v.done||v.error||v.seeking)return
 v.done=true;v.pause();run=false
 const c=clip(live)
 if(c.end==='loop'&&stopTime(v)>c.from+.05)return restartLive()
 if(c.end==='pause'){actions.pause();position=c.from;run=true;return}
 if(c.end==='black'){actions.hide();return}
 const index=items.indexOf(live)
 const next=c.end==='return'?previousStill:c.end==='slide'&&index>=0?items[index+1]:null
 if(isStatic(next)){
  live=next;board=paused=false;output(true);markPlayed(next)
  if(items.includes(next)){sel=items.indexOf(next);if(advance&&items[sel+1])sel++;showPre()}
 }else if(c.end==='slide'||c.end==='return')toast('Нет подходящего слайда. Оставлен последний кадр.')
 sync()
}
function setupClip(v){
 applyClip(v)
 v.currentTime=Math.max(position,clip(live).from)
 v.onloadedmetadata=()=>{
  if(v!==mainVideo)return
  if(clip(live).from>=v.duration){v.done=true;v.pause();run=false;toast('Проверьте начало фрагмента')}
 }
 v.onended=()=>endClip(v)
 v.ontimeupdate=()=>{if(v===mainVideo&&!v.paused&&v.currentTime>=stopTime(v))endClip(v)}
}
$('vSeek').oninput=e=>seekLive(+e.target.value)
$('vBack').onclick=()=>seekLive(mainVideo?.currentTime-10)
$('vForward').onclick=()=>seekLive(mainVideo?.currentTime+10)
$('vStart').onclick=restartLive
$('vEdit').onclick=()=>{if(mainVideo&&!locked)videoSettings(live)}
setInterval(()=>{
 const v=mainVideo
 $('transportVideo').hidden=!v
 if(!v)return
 const end=stopTime(v),at=v.currentTime,left=Math.ceil(end-at)
 $('vSeek').min=clip(live).from;$('vSeek').max=Number.isFinite(end)?end:at+1
 if(!$('vSeek').matches(':active'))$('vSeek').value=at
 $('vTime').textContent=timecode(at)+(Number.isFinite(end)?' · −'+timecode(Math.max(0,left)):'')
 $('vTime').classList.toggle('urgent',left<=10)
 if(!v.paused&&at>=end)endClip(v)
},100)
function audioSettings(){
 form('Музыка и видео',[
  ['video','Приглушать при видео со звуком',audioPrefs.video,'checkbox'],
  ['pad','Приглушать при своих звуках',audioPrefs.pad,'checkbox'],
  ['pause','Громкость на перерыве, %',audioPrefs.pause,'number',0,100],
  ['fade','Плавность приглушения, с',audioPrefs.fade,'number',0,5],
  ['cross','Переход между треками, с',audioPrefs.cross,'number',0,5]
 ],d=>{audioPrefs=d;save()})
}
let tail=null,fadeStart=0,fadeLength=0,levelMusic=.75
function stopTail(){if(tail){tail.pause();tail.removeAttribute('src');tail=null}}
function mixAudio(){
 const duck=manual||voice||(audioPrefs.video&&mainVideo&&!mainVideo.paused&&!mainVideo.muted&&mainVideo.volume>0&&mainVideo.audioTracks?.length!==0&&(mainVideo.webkitAudioDecodedByteCount!==0||mainVideo.currentTime<.3))||(audioPrefs.pad&&playing.size)
 const target=$('vol').value/100*(duck?$('low').value/100:1)*(paused?audioPrefs.pause/100:1)
 const step=audioPrefs.fade ? .03/audioPrefs.fade : 1
 levelMusic+=Math.max(-step,Math.min(step,target-levelMusic))
 const k=tail?Math.min(1,(performance.now()-fadeStart)/fadeLength):1
 music.volume=levelMusic*k
 if(tail){tail.volume=levelMusic*(1-k);if(k>=1||music.paused)stopTail()}
 if(audioPrefs.cross&&!music.paused&&!music.ended&&!tail&&music.duration>audioPrefs.cross*2&&music.duration-music.currentTime<=audioPrefs.cross&&repeat!=='one'&&(idx+1<queue.length||repeat==='all')&&queue.length>1)jump(idx+1)
}
function validMacro(x){return isStatic(x)&&x.macro?.enabled===true}
function macroPanel(x){
 const m=x.macro||{}
 form('Команда · '+labelOf(x),[
  ['enabled','Показывать кнопку команды',m.enabled??true,'checkbox'],
  ['name','Название',m.name||'Выполнить'],
  ['seconds','Таймер, с · 0 без изменений',m.seconds||0,'number',0,35999],
  ['duck','Фоновая музыка',m.duck||'keep',[['keep','Не менять'],['low','Приглушить'],['up','Вернуть громкость']]],
  ['reset','Обнулить текущий раунд',m.reset,'checkbox']
 ],d=>{
  if(!Number.isInteger(d.seconds)||!d.name)return 'Укажите имя и целые секунды'
  checkpoint();x.macro=d;list();save()
 })
}
function executeMacro(x){
 if(!validMacro(x)||!items.includes(x))return
 const m=x.macro
 if(m.reset===true&&points.some(Boolean)&&!confirm('Команда обнулит текущий счёт. Выполнить?'))return
 sel=items.indexOf(x);showPre();actions.take()
 if(m.reset===true)resetPoints()
 if(['low','up'].includes(m.duck)){manual=m.duck==='low';volume()}
 if(Number.isInteger(m.seconds)&&m.seconds>0&&m.seconds<=35999){actions.timerStop();setDuration(m.seconds);actions.timerStart()}
 sync()
}
$('execute').onclick=()=>executeMacro(chosen())
$('live').oncontextmenu=e=>{e.preventDefault();menu(e,[mainVideo&&!locked&&['Параметры видео',()=>videoSettings(live)],['Музыка и видео',audioSettings],['Проверить готовность',preflight]])}
$('pre').oncontextmenu=e=>{if(groups[activeGroup]){e.preventDefault();materialMenu(e,groups[activeGroup])}}
$('mixer').oncontextmenu=e=>{e.preventDefault();audioSettings()}

// Меню ведущего, тайминг и шаблоны
let actual=new Map(),notified=new Set(),showStarted=0,reminder='',reminderUntil=0,phoneRole='all'
const safeColor=c=>typeof c==='string'&&/^#[a-f0-9]{6}$/i.test(c)?c:'#648aff'
const safeText=(s,max=80)=>typeof s==='string'?s.slice(0,max):''
function projectExtras(){return {blocks,audioPrefs,scoreStyle,sortScore}}
function restoreExtras(data){
 blocks=[];shown.clear();folded.clear();undoStack=[];previousStill=null
 actual.clear();notified.clear();showStarted=0;reminder='';shareNotes=false
 $('findItem').hidden=true;$('findItem').value=''
 for(const b of Array.isArray(data?.blocks)?data.blocks:[]){
  if(!b||!safeText(b.name)||!safeText(b.id)||blocks.some(x=>x.id===b.id))continue
  blocks.push({id:b.id,name:safeText(b.name),color:safeColor(b.color),notice:clamp(b.notice,0,120,5),plan:/^([01]\d|2[0-3]):[0-5]\d$/.test(b.plan)?b.plan:''})
 }
 for(const x of items){
  if(!blockOf(x))x.block=''
  x.alias=safeText(x.alias)
  if(x.macro)x.macro={...x.macro,name:safeText(x.macro.name)}
 }
 const a=data?.audioPrefs
 audioPrefs={video:a?.video===true,pad:a?.pad===true,pause:clamp(a?.pause,0,100,100),fade:clamp(a?.fade,0,5,.35),cross:clamp(a?.cross,0,5,0)}
 scoreStyle=teams.map((_,i)=>{
  const t=data?.scoreStyle?.[i]
  return {color:safeColor(t?.color),logo:t?.logo instanceof Blob&&/^image\/(png|jpeg|webp)$/.test(t.logo.type)?t.logo:null}
 })
 sortScore=data?.sortScore===true;rounds=[];scoreHistory=[];roundName='Раунд 1';reveal=-1
}
function mainMenu(anchor){
 menu(anchor,[
  [locked?'Вернуться к подготовке':'Режим выступления',toggleLock],
  ['Проверить готовность',preflight],['Тайминг мероприятия',timingPanel],
  ['Табло и раунды',scorePanel],['Музыка и видео',audioSettings],
  ['Телефон и заметки',phonePanel],
  !locked&&['Шаблоны мероприятий',templates],
  !locked&&['Управление кэшем',cachePanel],
  ['Поиск по сценарию · Ctrl+F',searchItems]
 ])
}
$('tools').onclick=()=>mainMenu($('tools'))
$('tools').oncontextmenu=e=>{e.preventDefault();mainMenu(e)}
function toggleLock(){
 if($('add').disabled)return toast('Дождитесь окончания импорта')
 if(locked&&!confirm('Разрешить редактирование сценария?'))return
 locked=!locked;document.body.classList.toggle('perform',locked)
 $('tools').textContent=locked?'● Выступление':'Меню'
 $('notes').readOnly=locked
 $('instant').disabled=$('advance').disabled=locked
 for(const n of $('teams').querySelectorAll('input'))n.readOnly=locked
 for(const g of groups)g.button.draggable=!locked
 for(const b of $('list').querySelectorAll('.blockHead'))b.draggable=!locked&&!!b.dataset.block
 sync()
}
document.addEventListener('keydown',e=>{
 if(!ready||document.querySelector('dialog[open]'))return
 if(e.key==='Escape'){popup.hidden=true;return}
 if(e.key==='F8'){e.preventDefault();mainMenu($('tools'));return}
 if(e.ctrlKey&&e.code==='KeyF'){e.preventDefault();searchItems();return}
 if(e.ctrlKey&&e.code==='KeyZ'&&!e.target.closest('input,textarea,select')){e.preventDefault();undo()}
 if(!popup.hidden&&['Enter','ArrowLeft','ArrowRight'].includes(e.key))e.stopImmediatePropagation()
},true)
function templates(){
 panel('Шаблоны мероприятий')
 node('p','Добавьте в конец списка групп пустые блоки. Перетащите материалы на заголовки. Тайминг меняется правой кнопкой.')
 const presets=[['Свадьба','Встреча · Выход пары · Поздравления · Конкурсы · Торт · Финал'],['Корпоратив','Сбор гостей · Открытие · Награждение · Перерыв · Танцы'],['Юбилей','Встреча · История · Поздравления · Игры · Финал'],['Квиз','Правила · Раунд 1 · Раунд 2 · Перерыв · Финал · Результаты']]
 for(const [name,names] of presets){
  button(name,()=>{checkpoint();for(const title of names.split(' · '))blocks.push({id:id4(),name:title,color:['#6288f5','#26be9c','#efac51','#bb86fa'][blocks.length%4],plan:'',notice:5});arrange();workspace.close()})
  node('small',names)
 }
}
function beginBlock(b){
 const now=Date.now();if(!showStarted)showStarted=now
 actual.set(b.id,now);notified.add(b.id);toast('Начат блок «'+b.name+'»');sync()
}
const wall=t=>new Date(t).toLocaleTimeString('ru-RU',{hour:'2-digit',minute:'2-digit'})
function planned(b){
 if(!b.plan)return 0
 const d=new Date(showStarted||Date.now()),[h,m]=b.plan.split(':').map(Number)
 d.setHours(h,m,0,0)
 if(showStarted&&d.getTime()<showStarted-12*3600000)d.setDate(d.getDate()+1)
 return d.getTime()
}
function timingText(){
 const next=blocks.find(b=>b.plan&&!actual.has(b.id))
 const elapsed=showStarted?'Идём '+timecode((Date.now()-showStarted)/1000):''
 if(!next)return elapsed
 const diff=planned(next)-Date.now()
 return [elapsed,next.name+' · '+(diff>=0?'через ':'опоздание ')+timecode(Math.abs(diff)/1000)].filter(Boolean).join(' · ')
}
function timingPanel(){
 panel('Тайминг мероприятия')
 node('p',timingText()||'Укажите время в настройках группы.').id='runningTime'
 button(showStarted?'Сбросить тайминг':'Начать мероприятие',()=>{
  if(showStarted){if(!confirm('Сбросить фактическое время начала блоков?'))return;showStarted=0;actual.clear();notified.clear()}
  else showStarted=Date.now()
  timingPanel()
 })
 for(const b of blocks){
  const row=node('div');row.className='row'
  const t=actual.get(b.id),diff=Math.round((t-planned(b))/60000)
  node('span',b.name+' · '+(b.plan||'без плана')+(t?' → '+wall(t)+(b.plan?' ('+(diff>0?'+':'')+diff+' мин)':''):''),row)
  if(!t)button('Начать',()=>{beginBlock(b);timingPanel()},row)
  if(!locked)button('Изменить',()=>editBlock(b),row)
 }
 if(!locked)button('＋ Группа',()=>editBlock())
}
setInterval(()=>{
 if(!ready)return
 if(body.querySelector('#runningTime')&&workspace.open)body.querySelector('#runningTime').textContent=timingText()||'Нет запланированных блоков'
 if(!showStarted)return
 for(const b of blocks){
  const left=planned(b)-Date.now()
  if(b.plan&&!notified.has(b.id)&&left>=-1000&&left<=b.notice*60000){
   notified.add(b.id);reminder='Скоро · '+b.name+' · '+b.plan;reminderUntil=Date.now()+30000;toast(reminder);sync()
  }
 }
},1000)

// Проверка выполняется по одному файлу. Все операции ограничены по времени.
async function probe(x){
 if(!x.file)return ''
 const v=el(x.video?'video':x.file.type.startsWith('audio/')?'audio':'img')
 const image=v.tagName==='IMG'
 const started=performance.now()
 try{
  await new Promise((ok,no)=>{
   const timer=setTimeout(()=>no(Error()),8000)
   v[image?'onload':'onloadeddata']=()=>{clearTimeout(timer);ok()}
   v.onerror=()=>{clearTimeout(timer);no(Error())}
   v.muted=true;v.preload='auto';v.src=url(x.file)
  })
  if(x.video){
   if(v.duration<=clip(x).from)throw Error()
   return ' · '+v.videoWidth+'×'+v.videoHeight+' · '+(Number.isFinite(v.duration)?timecode(v.duration):'длительность неизвестна')+' · '+Math.round(performance.now()-started)+' мс'
  }
  return ''
 }finally{v.removeAttribute('src');if(!image)v.load()}
}
let checkId=0
function preflight(){
 panel('Готовность к показу')
 const id=++checkId
 const line=(ok,text)=>{const n=node('p',(ok?'✓  ':'⚠  ')+text);n.className=ok?'good':'warn';return n}
 line(opened(),opened()?'Экран открыт · '+win.innerWidth+'×'+win.innerHeight:'Экран зала закрыт')
 line(!$('display').disabled,$('display').disabled?'Один монитор · зал в окне':$('display').selectedOptions[0]?.textContent)
 line(!!freshSample(),freshSample()?'Rust подключён':'Rust недоступен')
 line(!writing&&revision===committed&&!!db,$('save').textContent||'Локальное сохранение')
 line(!!stream,stream?'Микрофон подключён':'Нет микрофона · необязательно')
 line(!!items.length,'Материалов · '+groups.length+'   Треков · '+queue.length)
 line(!remote||Date.now()-lastPhone<4500,phoneStatus())
 const bytes=[...new Set([...items,breakFile].filter(x=>x.video&&x.file&&!videoKeys.has(x.file)).map(x=>x.file))].reduce((n,f)=>n+f.size,0)
 const storage=line(true,'Проверка квоты…')
 const disk=line(true,'Проверка свободного места…')
 window.kadr?.storageSpace?.().then(n=>{
  disk.className=n!==null&&n>=bytes?'good':'warn'
  disk.textContent=n===null?'Свободное место неизвестно':(n>=bytes?'✓ ':'⚠ ')+'На диске профиля свободно '+mib(n)
 })
 navigator.storage.estimate().then(({quota,usage})=>{
  const free=quota-usage
  storage.textContent=(free>=bytes?'✓ ':'⚠ ')+'Доступная квота хранилища · '+mib(free)+'   Копирование · до '+mib(bytes)
 }).catch(()=>storage.textContent='Квота неизвестна')
 for(const x of items)if(x.sourceCue||needsSlides(x))line(cueReady(x),labelOf(x)+(needsSlides(x)?' · требуется обработка':cueReady(x)?' · готово':' · подготовьте на ПК'))
 const status=node('small','Для проверки файлов остановите видео. Закрытие окна отменит дальнейшие проверки.')
 const btn=button('Проверить медиа по очереди',async()=>{
  if(playbackActive())return status.textContent='Сначала остановите видео'
  btn.disabled=true
  const files=[...items,breakFile,...queue.map(file=>({file,name:file.name})),...pads.filter(Boolean).map(file=>({file,name:file.name}))].filter(x=>x.file&&!needsSlides(x))
  let failures=0,done=0
  for(const x of files){
   if(!workspace.open||!status.isConnected||id!==checkId||playbackActive())break
   status.textContent=(done+1)+' / '+files.length+' · '+labelOf(x)
   try{const desc=await probe(x);if(status.isConnected&&x.video)line(true,labelOf(x)+desc)}
   catch{failures++;if(status.isConnected)line(false,labelOf(x)+' · ошибка чтения или начала фрагмента')}
   done++;await delay(100)
  }
  status.textContent='Проверено '+done+' из '+files.length+' · ошибок '+failures;btn.disabled=false
 })
}
const mib=n=>(n/1048576).toFixed(1)+' МиБ'
async function cachePanel(){
 panel('Хранилище видео')
 const info=node('p','Проверка…')
 if(!db||writing||revision!==committed||playbackActive()){info.textContent='Остановите видео и дождитесь автосохранения.';return}
 const rev=revision
 try{
  const tx=db.transaction('show'),store=tx.objectStore('show'),requests=[store.get(1),store.get(2)]
  await new Promise((ok,no)=>{tx.oncomplete=ok;tx.onabort=no})
  const keep=new Set()
  for(const req of requests)if(req.result)for(const x of [...req.result.items,req.result.breakFile])if(x?.videoKey)keep.add(x.videoKey)
  for(const x of [...items,live,breakFile,...undoStack.flatMap(u=>u.props.map(p=>p[0]))])if(x?.file)keep.add(videoKeys.get(x.file))
  const dir=await videoDirectory(),unused=[]
  let total=0,spare=0
  for await(const [key,h] of dir.entries()){
   if(!/^[a-f0-9-]{36}$/.test(key)||h.kind!=='file')continue
   const size=(await h.getFile()).size;total+=size
   if(!keep.has(key)){unused.push(key);spare+=size}
  }
  if(!info.isConnected)return
  info.textContent='Всего '+mib(total)+' · можно освободить '+mib(spare)+'. Текущий проект, резервная копия и история отмены защищены.'
  if(unused.length)button('Очистить неиспользуемые видео',async e=>{
   if(!confirm('Удалить '+unused.length+' неиспользуемых копий из профиля?'))return
   e.target.disabled=true
   try{
    for(const key of unused){
     if(revision!==rev||writing||playbackActive()||!workspace.open||!info.isConnected){info.textContent='Очистка остановлена';return}
     const pace=freshSample()?.cleanup??300
     if(!pace){info.textContent='Дождитесь остановки воспроизведения';return}
     await dir.removeEntry(key);await delay(pace)
    }
    info.textContent='Освобождено '+mib(spare)
   }catch{info.textContent='Очистка прервана. Повторите проверку.'}
  })
 }catch{info.textContent='Хранилище недоступно'}
}


// Раунды существуют только в текущем сеансе. Выгрузка результатов отдельная.
let rounds=[],scoreHistory=[],roundName='Раунд 1',sortScore=false,reveal=-1
function recordScore(reason){
 scoreHistory.push({reason,values:points.slice(),names:teams.map((_,i)=>teamName(i)),roundName})
 if(scoreHistory.length>250)scoreHistory.shift()
}
function resetPoints(){recordScore('Обнуление');points.fill(0);reveal=-1;scoreUpdate()}
function undoPoint(){
 const prev=scoreHistory.at(-1)
 if(!prev||prev.roundName!==roundName||prev.values.length!==teams.length)return toast('Нет изменения для отмены')
 points=scoreHistory.pop().values;scoreUpdate()
}
function teamMenu(e,i){
 e.preventDefault()
 menu(e,[
  ...[1,5,10,-1].map(n=>[(n>0?'+':'')+n+' · '+teamName(i),()=>changePoint(i,n)]),
  ['Другие баллы',()=>form(teamName(i),[['value','Изменить на',1,'number',-99999,99999]],d=>{if(!Number.isInteger(d.value))return 'Введите целое число';changePoint(i,d.value)})],
  ['Отменить начисление',undoPoint],
  !locked&&['Цвет команды',()=>form(teamName(i),[['color','Цвет',scoreStyle[i].color,'color']],d=>{scoreStyle[i].color=d.color;scoreUpdate();save()})],
  !locked&&['Логотип',()=>pick('image/png,image/jpeg,image/webp',false,([file])=>{
   if(file.size>2*1024*1024||!/^image\/(png|jpeg|webp)$/.test(file.type))return toast('PNG, JPEG или WebP до 2 МиБ')
   scoreStyle[i].logo=file;save();scoreUpdate()
  })],
  !locked&&scoreStyle[i].logo&&['Снять логотип',()=>{scoreStyle[i].logo=null;save();scoreUpdate()}]
 ])
}
function scoreSnapshot(){return {roundName,values:points.slice(),names:teams.map((_,i)=>teamName(i))}}
function scorePanel(){
 panel('Табло · '+roundName)
 node('small','Правая кнопка на строке команды открывает баллы, логотип и цвет.')
 for(const [i,name] of teams.entries()){
  const row=node('div');row.className='row'
  node('span',teamName(i)+' · '+points[i],row)
  for(const n of [1,5,10])button('+'+n,()=>{changePoint(i,n);scorePanel()},row)
 }
 button('Отменить начисление',()=>{undoPoint();scorePanel()})
 button(sortScore?'Порядок сценария':'По убыванию очков',()=>{sortScore=!sortScore;scoreUpdate();save();scorePanel()})
 button('Новый раунд',()=>form('Завершить текущий раунд',[['name','Следующий раунд','Раунд '+(rounds.length+2)]],d=>{
  if(!d.name)return 'Укажите название'
  rounds.push(scoreSnapshot());roundName=d.name;points.fill(0);reveal=-1;scoreHistory=[];scoreUpdate()
 }))
 node('h3','Открытие результатов')
 node('small','Показывайте команды по одной, начиная с конца списка. Для одинаковых баллов сохраняется исходный порядок.')
 button('Скрыть все карточки',()=>{reveal=0;scoreUpdate();scorePanel()})
 if(reveal>=0){
  button('Открыть следующую · '+reveal+'/'+teams.length,()=>{reveal=Math.min(teams.length,reveal+1);scoreUpdate();scorePanel()})
  button('Показать все',()=>{reveal=-1;scoreUpdate();scorePanel()})
 }
 button('Выгрузить результаты',()=>{
  const a=el('a'),data=[...rounds,scoreSnapshot()].map(r=>r.roundName+'\n'+r.names.map((n,i)=>n+' — '+r.values[i]).join('\n')).join('\n\n')
  a.href=URL.createObjectURL(new Blob(['\uFEFF'+data],{type:'text/plain;charset=utf-8'}));a.download='КАДР-результаты.txt';a.click();setTimeout(()=>URL.revokeObjectURL(a.href),30000)
 })
 for(const r of rounds)node('p',r.roundName+' · '+r.names.map((n,i)=>n+' '+r.values[i]).join(' / '))
 node('h3','История · '+roundName)
 for(const h of scoreHistory.slice().reverse())node('small',h.reason+' · до изменения '+h.values.join(' / '))
}
$('scoreMore').onclick=scorePanel
$('teams').oncontextmenu=e=>{e.preventDefault();scorePanel()}
function phoneStatus(){return !remote?'Телефон · доступ выключен':Date.now()-lastPhone<4500?'Пульт на связи':'Нет свежих запросов телефона'}
function phonePanel(){
 form('Доступ с телефона',[
  ['notes','Передавать заметки ведущего',shareNotes,'checkbox'],
  ['role','Права всех телефонов',phoneRole,[['all','Полный пульт'],['helper','Помощник · только счёт и таймер']]]
 ],d=>{phoneRole=d.role;shareNotes=d.notes&&phoneRole==='all'&&remote;if(phoneRole==='helper')frameRevision++;else refreshFrames();sync()})
 node('p',phoneStatus()+'. Для заметок сначала подключите телефон по QR. Доступ даётся всем подключённым телефонам до отключения или смены проекта. Помощник не получает заметки.')
}
function phoneExtras(){
 const x=chosen(),role=phoneRole
 return {role,locked,canSeek:!!mainVideo,command:validMacro(x)?safeText(x.macro.name):'',played:groups.map(g=>items.slice(g.first,g.end).every(i=>shown.has(i))),note:shareNotes&&role==='all'?safeText(x?.notes,16000):'',liveNote:shareNotes&&role==='all'?safeText(live?.notes,16000):'',timing:timingText(),reminder:Date.now()<reminderUntil?reminder:''}
}
function phoneAction(cmd){
 if(cmd==='ping')return true
 if(phoneRole==='helper'&&!/^(point:|timer(Start|Stop|Pause)$|duration:|countdown:|layout:|score$)/.test(cmd))return true
 if(locked&&/^(upSong|downSong|direct|advance)/.test(cmd))return true
 if(cmd==='seekBack'||cmd==='seekForward'){seekLive(mainVideo?.currentTime+(cmd==='seekBack'?-10:10));return true}
 if(cmd.startsWith('macro:')){
  if(cmd==='macro:'+catalogId+':'+sel&&!workspace.open&&!sourceDialog.open)executeMacro(chosen())
  return true
 }
 return false
}
