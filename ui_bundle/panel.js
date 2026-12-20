/**
 * 地产大亨沙盒棋盘。只使用宿主投影绘制棋子、产权和可用操作，卡面速查只供检视。
 * 读档、切换视角与动画跳过只刷新显示。所有草稿都绑定收到的阶段序号。
 */
'use strict'

const colors = ['#aa4439','#345f94','#2d7659','#8e6328','#76588c','#427b81','#9e566c','#58613c']
const cells = []
let selectedAction, payload = {}, selectedCell = 0, inspectEvent = false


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
function cellField() {
  return fields(offer(selectedAction)).find(([k]) => k === 'asset' || k === 'site')
}
// 仅滚动棋盘内部的横向区域，不移动宿主牌桌。
function revealCell(i) {
  const viewport=$('board').parentElement
  if (viewport.scrollWidth<=viewport.clientWidth) return
  const rect=cells[i].getBoundingClientRect(), area=viewport.getBoundingClientRect()
  if (rect.left<area.left || rect.right>area.right) {
    viewport.scrollLeft+=(rect.left+rect.right-area.left-area.right)/2
  }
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
  revealCell(i)
}
function createBoard() {
  for (let i = 0; i < spaces.length; i++) {
    const e = button('', () => inspectCell(i), 'space')
    e.dataset.instanceId = 'cell-' + i
    const side=Math.floor(i/10), k=i%10
    e.style.gridColumn=[11-k,1,1+k,11][side]
    e.style.gridRow=[11,11-k,1,1+k][side]
    e.classList.add(!k?'corner':side%2?'vertical':'horizontal')
    if (k===1 || k===9) e.classList.add('beside-corner')
    e.classList.add(['south','west','north','east'][side])
    e.append(tile(i))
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
    cell.replaceChildren(cell.firstElementChild)
    const row = ledger(i)
    const labels = [spaces[i].name]
    if (row) {
      const [,owner,n,mortgaged] = row, seat = frame.players[owner]
      labels.push(seat.display_name, mortgaged ? '已抵押' : building(n))
      cell.append(propertyFlag(row))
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
    const columns=Math.ceil(Math.sqrt(pieces.childElementCount)) || 1
    pieces.style.setProperty('--columns', columns)
    pieces.style.setProperty('--rows', Math.ceil(pieces.childElementCount / columns) || 1)
    cell.append(pieces)
    cell.title = labels.join(' · ');cell.setAttribute('aria-label',cell.title)
  })
  markCells()
}
function renderSeats() {
  const pub = frame.public_state
  const prev=$('seats').querySelector('.current')?.dataset.anchor
  const scroll=$('seats').scrollTop
  $('seats').replaceChildren()
  $('count').textContent=frame.players.length+' 人'
  frame.players.forEach((s,i) => {
    const p = pub.seats[i]
    const location = p.out ? '已破产' : p.jail != null ? '服刑' : spaces[p.pos].name
    const tag = button('', () => inspectCell(p.pos), 'seat')
    const person = element('span', s.display_name, 'seat-name')
    const deeds=pub.lots?.filter(l=>l[1]===i).length || 0
    const info = [location]
    if (deeds) info.push('地契 '+deeds+' 张')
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
  const current=$('seats').querySelector('.current')
  $('seats').scrollTop=scroll
  if (current && prev!==current.dataset.anchor) {
    const pane=$('seats').getBoundingClientRect(), item=current.getBoundingClientRect()
    if (item.top<pane.top || item.bottom>pane.bottom) {
      $('seats').scrollTop+=(item.top+item.bottom-pane.top-pane.bottom)/2
    }
    if (!reduceMotion()) current.animate([{filter:'brightness(1.4)'},{filter:'brightness(1)'}],{duration:300})
  }
}
const bankActions=new Set(['sell','sell_group','mortgage','redeem','desk','build'])
function renderActions() {
  const container=$('actions')
  container.replaceChildren()
  const available = frame.allowed_actions.filter(a => !isTradeReply(a))
  if (readOnly || !available.length) return
  const quick=element('div',null,'quick'), bank=element('details'), more=element('div',null,'more')
  bank.append(element('summary','银行业务'),more)
  for (const a of available) {
    if (a.action_type==='trade') {
      const start=button(a.label,()=>openTrade())
      start.dataset.action='trade'
      start.disabled=boardDraft.busy
      quick.append(start)
      const tip=frame.private_state?.suggestion
      if (tip) {
        const suggested=button('建议收购 · '+spaces[tip.cell].name+' ¥'+tip.cash,()=>openTrade(tip))
        suggested.disabled=boardDraft.busy
        quick.append(suggested)
      }
      continue
    }
    const hasFields=fields(a).length>0
    const b=button(a.label,()=>{
      if (!actionable()) return
      scheduler.preempt()
      if (hasFields) {choose(a);renderActions();markCells()}
      else submit(a.action_type,{})
    },a===available[0]?'primary':'')
    b.dataset.action=a.action_type
    b.disabled=boardDraft.busy
    if (a.action_type===selectedAction) b.setAttribute('aria-pressed','true')
    if (bankActions.has(a.action_type)) more.append(b)
    else if (!(hasFields && a.action_type===selectedAction)) quick.append(b)
  }
  if (quick.childElementCount) container.append(quick)
  if (more.childElementCount) {bank.open=bankActions.has(selectedAction);container.append(bank)}
  const current=offer(selectedAction), specs=fields(current)
  if (!current || !specs.length || current.action_type==='trade' || isTradeReply(current)) return
  const form=element('div',null,'fields')
  for (const [key,spec] of specs) {
    if (key==='token') {
      const grid=element('div',null,'token-grid')
      for (const o of spec.oneOf) {
        const b=button(o.title,()=>{payload[key]=o.const;renderActions()})
        b.disabled=boardDraft.busy;b.classList.toggle('on',payload[key]===o.const);b.prepend(tokenImage(o.const));grid.append(b)
      }
      form.append(grid);continue
    }
    const label=element('label',spec.title)
    const input=element(spec.oneOf?'select':'input')
    if (spec.oneOf) {
      for (const o of spec.oneOf) {const opt=element('option',o.title);opt.value=o.const;input.append(opt)}
    } else {input.type='number';input.step='1';input.min=spec.minimum;input.max=spec.maximum}
    input.value=payload[key];input.disabled=boardDraft.busy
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
  confirm.dataset.action=current.action_type
  confirm.disabled=boardDraft.busy;form.append(confirm);container.append(form)
}
const pips = [[], [5], [1,9], [1,5,9], [1,3,7,9], [1,3,5,7,9], [1,3,4,6,7,9]]
function renderDice(values) {
  const dice = $('dice')
  dice.replaceChildren()
  if (!values[0]) {dice.setAttribute('aria-label','尚未掷骰');return}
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
  $('round').textContent=(frame.phase==='setup'?'':pub.mode+' · ')+'第 '+frame.round_num+' 轮'
  $('prompt').textContent=pub.prompt;$('summary').textContent=pub.summary
  renderDice(pub.dice)
  renderSupply(pub)
  $('route').hidden = !(pub.route?.length > 1)
  $('route').textContent = (pub.route || []).map(i => spaces[i].name).join(' → ')
  drawBoard();renderSeats();renderInspector()
  if (actionsChanged) renderActions()
}

$('show-space').onclick=()=>{inspectEvent=false;renderInspector();markCells()}
$('show-event').onclick=()=>{inspectEvent=true;renderInspector();markCells()}
$('skip').onclick=()=>scheduler.skip()
$('zoom').onclick=()=>{
  scheduler.preempt()
  const zoomed=$('table').classList.toggle('zoomed')
  $('zoom').setAttribute('aria-pressed',String(zoomed))
  $('zoom').querySelector('span').textContent=zoomed?'还原棋盘':'放大棋盘'
  revealCell(selectedCell)
}
createBoard()
const submit = connectPanel('board', (message, {previous, viewerChanged, phaseChanged, actionsChanged}) => {
  const seeking=readOnly && previous && frame.phase_seq!==previous.phase_seq+1
  const presentation = viewerChanged || seeking ? null : message.presentation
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
  const firstMove = presentation?.cues?.find(c => c.kind === 'move')
  const previousPawn = firstMove && findPawn(firstMove)
  const start = previousPawn && previousPawn.closest('.space').dataset.instanceId === firstMove.from.id
    ? pawnBox(previousPawn) : null
  render(actionsChanged)
  if (phaseChanged) revealCell(selectedCell)
  syncWallet(viewerChanged)
  const playbackSpeed = Number.isFinite(message.speed) && message.speed > 0 ? message.speed : 1
  scheduler.setSpeed(playbackSpeed)
  if (firstMove) track = ghostAt(firstMove,start)
  if (!scheduler.schedule(presentation)) cleanMotion()
}, state => {
  const action = offer(state.action_type)
  if (action && !isTradeReply(action) && action.action_type!=='trade' && state.payload && fields(action).length) {
    choose(action)
    Object.assign(payload, state.payload)
  }
  renderActions()
  markCells()
  tradeDraftChanged(state)
})
