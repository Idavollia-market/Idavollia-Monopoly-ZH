/**
 * 地产大亨沙盒棋盘。只使用宿主投影绘制棋子、产权和可用操作，卡面速查只供检视。
 * 读档、切换视角与动画跳过只刷新显示。所有提交都绑定收到的阶段序号。
 */
'use strict'

const colors = ['#aa4439','#345f94','#2d7659','#8e6328','#76588c','#427b81','#9e566c','#58613c']
const cells = []
let selectedAction, payload = {}, selectedCell = 0, inspectEvent = false
let track, playbackSpeed = 1

function tokenImage(n, label) {
  const img = element('img')
  img.src = './assets/pawn-' + n + '.webp'
  img.alt = label || ''
  return img
}
function fields(action) { return Object.entries(action?.payload_schema?.properties || {}) }
function choose(action) {
  selectedAction = action?.action_type
  payload = {}
  for (const [key, spec] of fields(action)) {
    const preferred = key === 'mode' ? spec.oneOf?.find(o => o.const === 0) : undefined
    payload[key] = preferred?.const ?? spec.oneOf?.[0]?.const ?? spec.examples?.[0] ?? spec.minimum
  }
}
// 保留原图角格与中间格的宽度比例，所有屏幕上的落点共享同一组元素。
function place(i) {
  const corner = 0.1315, step = (1 - 2 * corner) / 9, side = Math.floor(i / 10), k = i % 10
  let x = k ? 1 - corner - k * step : 1 - corner, y = 1 - corner
  let w = k ? step : corner, h = corner
  // 从右下起点向左，经过左下监狱、左上停车场，再到右上的前往监狱。
  for (let j = 0; j < side; j++) [x, y, w, h] = [1 - y - h, x, h, w]
  return [x, y, w, h]
}
function cellField() {
  return fields(offer(selectedAction)).find(([k]) => k === 'asset' || k === 'site')
}
function inspectCell(i) {
  scheduler.preempt()
  selectedCell = i
  inspectEvent = false
  const field = cellField()
  if (actionable() && field?.[1].oneOf?.some(o => o.const === i)) {
    payload[field[0]] = i
    renderActions()
  }
  markCells()
  renderInspector()
}
function createBoard() {
  for (let i = 0; i < spaces.length; i++) {
    const e = button('', () => inspectCell(i), 'space')
    e.dataset.instanceId = 'cell-' + i
    const [x,y,w,h] = place(i)
    Object.assign(e.style, {left:x*100+'%',top:y*100+'%',width:w*100+'%',height:h*100+'%'})
    $('board').append(e)
    cells.push(e)
  }
}
function markCells() {
  const field = cellField()
  cells.forEach((e, i) => {
    const pick = actionable() && field?.[1].oneOf?.some(o => o.const === i)
    e.classList.toggle('selected', i === selectedCell && !inspectEvent)
    e.classList.toggle('pickable', !!pick)
    e.classList.toggle('picked', !!pick && payload[field[0]] === i)
  })
}
function ledger(i) { return frame.public_state.lots?.find(row => row[0] === i) }
function building(n) { return n < 0 ? '旅馆' : n > 0 ? n+' 房' : '空地' }
function drawBoard() {
  const pub = frame.public_state
  cells.forEach((cell,i) => {
    cell.replaceChildren()
    const row = ledger(i)
    const labels = [spaces[i].name]
    if (row) {
      const [,owner,n,mortgaged] = row, seat = frame.players[owner]
      labels.push(seat.display_name, mortgaged ? '已抵押' : building(n))
      const flag = element('span', seat.seat_no + (mortgaged ? '抵' : n < 0 ? '旅' : n > 0 ? '·'+n : ''), 'ownership')
      flag.style.setProperty('--seat',colors[owner])
      flag.classList.toggle('pledged',mortgaged)
      cell.append(flag)
    }
    const pieces = element('span',null,'pieces')
    pub.seats.forEach((p,n) => {
      if (p.pos !== i || p.out || p.token == null) return
      const player = frame.players[n]
      labels.push(player.display_name)
      const img = tokenImage(p.token,player.display_name)
      img.className = 'piece'; img.dataset.instanceId = 'pawn-' + player.actor_id
      img.style.setProperty('--seat',colors[n]);pieces.append(img)
    })
    pieces.classList.toggle('crowded',pieces.childElementCount > 2)
    cell.append(pieces); cell.title = labels.join(' · ');cell.setAttribute('aria-label',cell.title)
  })
  markCells()
}
function renderSeats() {
  const pub = frame.public_state
  $('seats').replaceChildren()
  frame.players.forEach((s,i) => {
    const p = pub.seats[i]
    const location = p.out ? '已破产' : p.jail != null ? '服刑' : spaces[p.pos].name
    const tag = button('', () => inspectCell(p.pos), 'seat')
    const person = element('span', s.display_name, 'seat-name')
    const info = [location]
    if (p.skip_salary) info.push('停薪一次')
    if (p.passes) info.push('出狱卡 × ' + p.passes)
    if (pub.standings) info.push(pub.standings[i] + ' 分')
    tag.append(person, element('span',info.join(' · '),'seat-status'))
    tag.dataset.anchor = 'seat:' + s.actor_id
    tag.style.setProperty('--seat',colors[i]);tag.classList.toggle('current',s.actor_id===frame.active_speaker_id)
    tag.classList.toggle('out',Boolean(p.out))
    const icon = p.token != null ? tokenImage(p.token) : element('span',s.seat_no,'seat-no')
    tag.prepend(icon)
    $('seats').append(tag)
  })
}
function renderInspector() {
  if (!frame) return
  const pub=frame.public_state, art=$('art')
  $('show-event').disabled=!pub.last_event_id
  $('show-space').setAttribute('aria-pressed',String(!inspectEvent))
  $('show-event').setAttribute('aria-pressed',String(inspectEvent))
  let slot,atlas
  if (inspectEvent && pub.last_event_id) {
    const face=pub.last_event_id
    slot=({97:96,134:133,139:138}[face] ?? face)-86;atlas='event'
    $('cell-title').textContent=face>=120?'机会':'公益金'
    $('description').textContent=pub.last_text;$('holder').textContent=''
  } else {
    slot=selectedCell;atlas='space'
    const space=spaces[slot], row=ledger(slot)
    $('cell-title').textContent=space.name;$('description').textContent=space.detail
    $('holder').textContent=row?frame.players[row[1]].display_name+' · '+(row[3]?'已抵押':building(row[2])):space.asset.startsWith('deed_')?'银行待售':''
  }
  paintCard(art,atlas,slot)
}
const bankActions=new Set(['sell','sell_group','mortgage','redeem','desk','trade','build'])
function renderActions() {
  const container=$('actions')
  container.replaceChildren()
  const available = frame.allowed_actions.filter(a => !isTradeReply(a))
  if (readOnly || !available.length) return
  const quick=element('div',null,'quick'), bank=element('details'), more=element('div',null,'more')
  bank.append(element('summary','银行与交易'),more)
  for (const a of available) {
    const hasFields=fields(a).length>0
    const b=button(a.label,()=>{
      if (!actionable()) return
      scheduler.preempt()
      if (hasFields) {choose(a);renderActions();markCells()}
      else submit(a.action_type,{})
    },a===available[0]?'primary':'')
    b.disabled=!!pending
    if (a.action_type===selectedAction) b.setAttribute('aria-pressed','true')
    if (bankActions.has(a.action_type)) more.append(b)
    else if (!(hasFields && a.action_type===selectedAction)) quick.append(b)
  }
  if (quick.childElementCount) container.append(quick)
  if (more.childElementCount) {bank.open=bankActions.has(selectedAction);container.append(bank)}
  const current=offer(selectedAction), specs=fields(current)
  if (!current || !specs.length) return
  const form=element('div',null,'fields')
  for (const [key,spec] of specs) {
    if (key==='token') {
      const grid=element('div',null,'token-grid')
      for (const o of spec.oneOf) {
        const b=button(o.title,()=>{payload[key]=o.const;renderActions()})
        b.disabled=!!pending;b.classList.toggle('on',payload[key]===o.const);b.prepend(tokenImage(o.const));grid.append(b)
      }
      form.append(grid);continue
    }
    const label=element('label',spec.title)
    const input=element(spec.oneOf?'select':'input')
    if (spec.oneOf) {
      for (const o of spec.oneOf) {const opt=element('option',o.title);opt.value=o.const;input.append(opt)}
    } else {input.type='number';input.step='1';input.min=spec.minimum;input.max=spec.maximum}
    input.value=payload[key];input.disabled=!!pending
    input.addEventListener('input',()=>{
      payload[key]=input.value===''?null:Number(input.value)
      if ((key==='asset'||key==='site') && spaces[payload[key]]) {selectedCell=payload[key];inspectEvent=false;renderInspector()}
      markCells()
    })
    label.append(input);form.append(label)
  }
  const confirm=button(current.label,()=>{
    if (!actionable()) return
    for (const [key,spec] of specs) {
      const n=payload[key]
      if (!Number.isSafeInteger(n)||(spec.oneOf?!spec.oneOf.some(o=>o.const===n):n<spec.minimum||n>spec.maximum)) {
        $('error').textContent='请填写有效的'+spec.title;return
      }
    }
    scheduler.preempt()
    submit(current.action_type,payload)
  },'primary')
  confirm.disabled=!!pending;form.append(confirm);container.append(form)
}
const pips = [[], [5], [1,9], [1,5,9], [1,3,7,9], [1,3,5,7,9], [1,3,4,6,7,9]]
function renderDice(values) {
  const dice = $('dice')
  dice.replaceChildren()
  if (!values[0]) return
  dice.setAttribute('aria-label', '骰子 '+values.join(' 加 ')+'，共 '+(values[0]+values[1])+' 点')
  for (const n of values) {
    const face = element('i', null, 'die')
    face.setAttribute('aria-hidden', 'true')
    for (const k of pips[n]) {
      const dot = element('i', null, 'pip')
      dot.style.gridArea = (1 + Math.floor((k-1)/3))+' / '+(1 + (k-1)%3)
      face.append(dot)
    }
    dice.append(face)
  }
  dice.append(element('b', (values[0]+values[1])+' 点'))
}
function render(actionsChanged) {
  const pub=frame.public_state
  $('round').textContent=(frame.phase==='setup'?'地产大亨':pub.mode)+' · 第 '+frame.round_num+' 轮'
  $('prompt').textContent=pub.prompt;$('summary').textContent=pub.summary
  renderDice(pub.dice)
  $('stock').textContent='银行余 '+pub.stock[0]+' 房 · '+pub.stock[1]+' 旅馆'
  $('decks').textContent = '公益金 ' + pub.deck_counts[0] + ' 张　·　机会 ' + pub.deck_counts[1] + ' 张'
  $('route').hidden = !(pub.route?.length > 1)
  $('route').textContent = (pub.route || []).map(i => spaces[i].name).join(' → ')
  drawBoard();renderSeats();renderInspector()
  if (actionsChanged) renderActions()
}

function cleanMotion() {
  if (track?.ghost) track.ghost.remove()
  $('dice').getAnimations({subtree:true}).forEach(a=>a.cancel())
  document.querySelectorAll('.travelling').forEach(e=>e.classList.remove('travelling'))
  track=null;$('playback').hidden=true
}
function ghostAt(move) {
  const real=[...$('board').querySelectorAll('.piece')].find(e=>e.dataset.instanceId===move.subject.id)
  if (!real) return null
  real.classList.add('travelling')
  const ghost=real.cloneNode();ghost.className='flyer';delete ghost.dataset.instanceId
  $('board').append(ghost)
  const at=id=>{const rect=cells[Number(id.slice(5))]?.getBoundingClientRect(), board=$('board').getBoundingClientRect()
    return rect ? {left:(rect.left+rect.width/2-board.left)+'px',top:(rect.top+rect.height/2-board.top)+'px'} : null}
  const first=at(move.from.id)
  Object.assign(ghost.style,first)
  return {ghost,at}
}
const scheduler=window.AtpSandboxMotion.createSandboxMotionScheduler({
  root:$('table'),
  onGroup({mode,cues}) {
    if (cues.some(c=>c.kind==='roll')) {
      $('dice').querySelectorAll('.die').forEach((face,i)=>face.animate([
        {transform:'translateY(-3px) rotate('+(i ? 55 : -65)+'deg)'},
        {transform:'translateY(0) rotate(0deg)'},
      ], {duration:320/playbackSpeed, easing:'ease-out'}))
    }
    const move=cues.find(c=>c.kind==='move')
    if (!track && move) track=ghostAt(move)
    if (move && track?.ghost) {
      const points=[move.from,...(move.via||[]),move.to].map(p=>track.at(p.id)).filter(Boolean)
      if (points.length>1) {
        Object.assign(track.ghost.style,points[points.length-1])
        track.ghost.animate(points,{duration:Math.min(310,mode==='queue'?310:225)/playbackSpeed,easing:'ease-in-out'})
      }
    }
    $('playback').hidden=mode!=='queue';$('cue').textContent=cues.find(c=>c.title)?.title||''
  },
  onComplete:cleanMotion,
})
$('show-space').onclick=()=>{inspectEvent=false;renderInspector();markCells()}
$('show-event').onclick=()=>{inspectEvent=true;renderInspector();markCells()}
$('skip').onclick=()=>scheduler.skip()
createBoard()
const submit = connectPanel('board', (message, {previous, viewerChanged, phaseChanged, actionsChanged}) => {
  const presentation = message.presentation
  // 回放跳转时直接铺出目标局面；再次正向经过该步才重新播放。
  if (viewerChanged || (readOnly && (!presentation || frame.phase_seq < previous.phase_seq))) {
    scheduler.resetHistory()
  }
  if (phaseChanged || (selectedAction && !offer(selectedAction))) {
    const first = frame.allowed_actions.find(a => !isTradeReply(a))
    choose(fields(first).length ? first : null)
    selectedCell = frame.public_state.seats[frame.public_state.turn].pos
    inspectEvent = Boolean(presentation?.cues?.some(c => c.kind === 'draw'))
  }
  scheduler.preempt()
  render(actionsChanged)
  syncWallet(viewerChanged)
  playbackSpeed = Number.isFinite(message.speed) && message.speed > 0 ? message.speed : 1
  scheduler.setSpeed(playbackSpeed)
  const firstMove = presentation?.cues?.find(c => c.kind === 'move')
  if (firstMove) track = ghostAt(firstMove)
  if (!scheduler.schedule(presentation)) cleanMotion()
}, () => { renderActions(); markCells(); renderDeal() })
