function choose(list,primaryId,pref){
 if(list.length<2)return null
 if(pref){
  const found=list.find(d=>d.id===pref.id&&(!pref.label||d.label===pref.label))
  if(found)return found
  const byName=list.filter(d=>pref.label&&d.label===pref.label)
  if(byName.length===1)return byName[0]
 }
 return list.find(d=>d.id!==primaryId)
}
function operatorDisplay(list,primaryId,out){
 return list.find(d=>d.id===primaryId&&d.id!==out?.id)||list.find(d=>d.id!==out?.id)
}
module.exports={choose,operatorDisplay}
