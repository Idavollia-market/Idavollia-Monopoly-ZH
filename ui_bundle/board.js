/** 中国城市典藏版。地块和地契共用规则导出的只读目录。 */
'use strict'

const districtColors = ['#995337','#91d1ee','#d84391','#f98c17','#eb2032','#ffe61c','#1aa95a','#0974b9']
const special = {
  0:'start',2:'chest',4:'tax',5:'express',7:'pink',10:'bars',12:'power',15:'train',
  17:'chest',20:'park',22:'blue',25:'train',28:'water',30:'jail',33:'chest',
  35:'express',36:'orange',38:'gem'
}
function icon(type) {
  if (['pink','blue','orange'].includes(type)) return element('i','?','question '+type)
  const img=element('img')
  img.src='./assets/'+type+'.webp'
  img.alt=''
  return img
}
function siteImage(i) {
  return icon(special[i] || 'city-'+i)
}
function tile(i) {
  const {name,group,price}=spaces[i]
  const label=element('span',null,'tile '+(special[i] || 'street'))
  if (group!=null) {
    label.style.setProperty('--district',districtColors[group])
    if (name.length>5) label.classList.add('long-name')
    label.append(element('span',name.slice(0,2),'city'),element('b',name.slice(2)))
  } else {
    label.append(element('b',name))
  }
  if (price) label.append(element('span','¥'+price,'price'))
  label.append(siteImage(i))
  return label
}

// 产权、抵押与建筑分开标识。地契颜色始终对应地区，数字旗对应玩家。
function propertyFlag(row) {
  const [,owner,count,pledged]=row
  const flag=element('span',frame.players[owner].seat_no+(pledged?'抵':''),'ownership')
  flag.style.setProperty('--seat',colors[owner])
  flag.classList.toggle('pledged',pledged)
  if (count) {
    const buildings=element('span',null,'houses')
    buildings.append(icon(count<0?'hotel':'house'))
    if (count>1) buildings.append(element('b','×'+count))
    flag.append(buildings)
  }
  return flag
}

function detailRows(space) {
  if (!space.price) return [element('p',space.detail)]
  const lines=[]
  function add(name,value) {
    const line=element('div',null,'rate')
    line.append(element('span',name),element('b',typeof value==='number'?'¥ '+value:value))
    lines.push(line)
  }
  add('购价',space.price)
  add('抵押',space.mortgage)
  if (space.rents) {
    add('基础租金',space.rents[0])
    add('一至四房',space.rents.slice(1,5).join('/'))
    add('旅馆',space.rents[5])
    add('每级建造',space.building)
  } else if (space.rail) {
    space.rail.forEach((rent,i)=>add('持有 '+(i+1)+' 条铁路',rent))
  } else {
    lines.push(element('p',space.detail.split('。').at(-1)))
  }
  return lines
}

function renderInspector() {
  if (!frame) return
  const pub=frame.public_state
  const face=inspectEvent && pub.last_event_id
  const panel=$('inspection')
  const key=face?'event-'+face:'cell-'+selectedCell
  const changed=panel.dataset.key && panel.dataset.key!==key
  panel.dataset.key=key
  $('show-event').disabled=!pub.last_event_id
  $('show-space').setAttribute('aria-pressed',String(!face))
  $('show-event').setAttribute('aria-pressed',String(!!face))
  const space=spaces[selectedCell], row=ledger(selectedCell)
  propertyActions(face ? null : row)
  const street=!face && space.group!=null
  panel.classList.toggle('deed',street)
  panel.style.setProperty('--ribbon',street?districtColors[space.group]:face?'#a45a26':'#235752')
  if (face) {
    $('cell-title').textContent=face>=120?'机会':'公益金'
    $('art').replaceChildren(icon(face>=120?'luck':'fund'))
    $('description').textContent=pub.last_text
    $('holder').textContent=''
  } else {
    $('cell-title').textContent=space.name
    $('art').replaceChildren(siteImage(selectedCell))
    $('description').replaceChildren(...detailRows(space))
    const preview = deedPreview(frame.private_state, selectedCell)
    $('description').prepend(...preview.map(line => element('p',line)))
    $('holder').textContent=row?frame.players[row[1]].display_name+' · '+(row[3]?'已抵押':building(row[2])):space.price?'银行待售':''
  }
  if (changed && !reduceMotion()) panel.querySelector('.inspection-body').animate([
    {transform:'perspective(500px) rotateY(-18deg)',opacity:.45},
    {transform:'perspective(500px) rotateY(0)',opacity:1}
  ],{duration:250,easing:'ease-out'})
}
