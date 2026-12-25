/** 双边报价与还价。只在本地编辑，完整方案一次预填到宿主行动浮条。 */
'use strict'

const tradeDialog = $('trade')
let tradeScope, editor, savedQuote
const mySeat = () => frame.players.findIndex(p => p.actor_id === frame.viewer_id)
const seatName = i => frame.players[i].display_name
const inventory = i => frame.public_state.seats[i].tradable || []
const assetLabel = id => spaces[id]?.name ||
  frame.public_state.seats.flatMap(p => p.held_passes || []).find(c => c.face === id)?.name || String(id)
const listAssets = ids => ids.map(assetLabel).join('、')
const moneyText = n => '¥' + n.toLocaleString('zh-CN')
const sorted = ids => [...ids].sort((a,b) => a-b)
const sameAssets = (a,b) => sorted(a).join() === sorted(b).join()

function propertyActions(row) {
  const area = $('property-actions')
  area.replaceChildren()
  if (!row) return
  const [cell, owner] = row
  const mine = owner === mySeat()
  if (!readOnly && offer('trade') && inventory(owner).includes(cell)) {
    area.append(button(mine ? '出售给其他玩家' : '发起收购', () => openTrade({
      seat: mine ? undefined : owner, cell, cash: spaces[cell].price * (mine ? -1 : 1)
    })))
  }
  if (!mine) area.append(button('查看业主持有地产', () => {
    $('wallet-seat').value = frame.players[owner].actor_id
    renderWallet()
    openWallet()
  }))
}

function closeTrade() {
  if (tradeDialog.open) tradeDialog.close()
  $('table').inert = false
  editor = undefined
  for (const id of ['peer','columns','balance','note','summary','warning','actions']) {
    $('trade-'+id).replaceChildren()
  }
}

// 收到报价时始终将本席放在左边。全知复盘按原报价方向展示。
function originalTerms(deal) {
  const reverse = deal.to === mySeat()
  return {
    left: reverse ? deal.to : deal.from, seat: reverse ? deal.from : deal.to,
    give: [...(reverse ? deal.take : deal.give)], take: [...(reverse ? deal.give : deal.take)],
    cash: reverse ? -deal.cash : deal.cash
  }
}
function openTrade(tip) {
  if (!actionable() || !offer('trade')) return
  const peers = offer('trade').payload_schema.properties.seat.oneOf
  const mine = mySeat()
  const peer = peers.find(o => inventory(o.const).length) || peers[0]
  const quote = {left:mine, seat:tip?.seat ?? peer.const, give:[], take:[], cash:tip?.cash ?? 0}
  if (tip?.cell != null) quote[inventory(mine).includes(tip.cell) ? 'give' : 'take'].push(tip.cell)
  showTrade('trade', !tip && savedQuote?.type === 'trade' ? savedQuote : quote)
}
function viewQuote() {
  const deal = frame.private_state?.deal
  if (deal) showTrade('view', originalTerms(deal))
}
function showTrade(type, terms) {
  if (type !== 'view' && (!actionable() || !offer(type))) return
  scheduler.preempt()
  if ($('wallet').open) $('wallet').close()
  if (type !== 'view' && boardDraft.state?.action_type === type && boardDraft.state.payload) {
    boardDraft.cancel()
  }
  editor = {...terms, type, give:[...terms.give], take:[...terms.take]}
  // 跨域沙盒收到自动报价时没有用户手势，使用普通对话框并暂时停用棋盘。
  $('table').inert = true
  tradeDialog.setAttribute('open','')
  drawTrade()
  $('trade-body').scrollTop = 0
}
function syncTrade() {
  const deal = frame.private_state?.deal
  const key = JSON.stringify([frame.room_id,frame.viewer_id,frame.phase_seq,frame.phase,readOnly,deal])
  const changed = key !== tradeScope
  if (changed) {
    closeTrade()
    savedQuote = undefined
    tradeScope = key
  }
  const reply = !readOnly && !!offer('decline')
  $('show-deal').hidden = !deal
  $('show-deal').textContent = reply ? '查看并回应报价' : '查看交易明细'
  if (changed && deal && reply) viewQuote()
}
function tradeDraftChanged(state) {
  if (!editor) return
  if (state.ready && state.action_type && ['trade','counter','accept','decline'].includes(state.action_type)) {
    closeTrade()
    return
  }
  updateTrade()
  if ($('error').textContent) $('trade-warning').textContent = $('error').textContent
}
function stageQuote() {
  if (!editor || !actionable() || !offer(editor.type)) return
  const {type,seat,cash,give,take} = editor
  const data = {seat,cash}
  if (give.length) data.give = listAssets(give)
  if (take.length) data.take = listAssets(take)
  savedQuote = {...editor,give:[...give],take:[...take]}
  submit(type,data)
}

function drawTrade() {
  const {type,seat,left,give,take} = editor
  const deal = frame.private_state?.deal
  const editing = type !== 'view'
  const reply = !editing && !readOnly && !!offer('decline')
  $('trade-title').textContent = type === 'trade' ? '发起交易' : type === 'counter' ? '提出还价' :
    reply ? (deal.counters ? '收到还价' : '收到报价') : '交易明细'
  const peer = $('trade-peer')
  peer.replaceChildren()
  if (type === 'trade') {
    const select = element('select')
    select.setAttribute('aria-label','交易对象')
    for (const item of offer('trade').payload_schema.properties.seat.oneOf) {
      const option = element('option',frame.players[item.const].seat_no+' 号 · '+item.title)
      option.value = item.const
      select.append(option)
    }
    select.value = seat
    select.onchange = () => {
      // 更换对象时不沿用向前一个对手索取的资产和现金。
      editor.seat = Number(select.value)
      editor.take = []
      editor.cash = 0
      drawTrade()
    }
    peer.append(element('span','交易对象'),select)
  } else {
    peer.textContent = deal.remaining ? '剩余还价次数 '+deal.remaining : '已达还价上限'
  }
  $('trade-note').textContent = editing ? '点选地契或出狱卡，再点一次移除。在付款方填写现金，另一侧自动归零。' :
    seatName(deal.from)+' 向 '+seatName(deal.to)+' 提出交易，接受后立即交割。'
  $('trade-columns').replaceChildren(
    tradeColumn(left,give,0,editing), tradeColumn(seat,take,1,editing))
  const bar = $('trade-actions')
  bar.replaceChildren()
  if (editing) {
    bar.append(button(type === 'counter' ? '返回报价' : '取消', () => {
      savedQuote = undefined
      if (type === 'counter') viewQuote()
      else closeTrade()
    }),button('清空', () => {
      editor.give = []
      editor.take = []
      editor.cash = 0
      drawTrade()
    }))
    const send = button(type === 'counter' ? '提交还价' : '发送报价',stageQuote,'primary')
    send.id = 'trade-send'
    bar.append(send)
  } else if (reply) {
    for (const key of ['decline','counter','accept']) {
      const action = offer(key)
      if (!action) continue
      const btn = button(action.label, () => {
        if (key === 'counter') showTrade('counter',savedQuote?.type === 'counter' ? savedQuote : originalTerms(deal))
        else submit(key,{})
      },key === 'accept' ? 'primary' : '')
      btn.dataset.action = key
      bar.append(btn)
    }
  } else bar.append(button('关闭',closeTrade))
  updateTrade()
}

function tradeColumn(seat, selected, side, editing) {
  const column = element('section',null,'trade-column')
  const header = element('div',null,'trade-party')
  const player = frame.public_state.seats[seat]
  if (player.token != null) header.append(tokenImage(player.token))
  header.append(element('h3', (seat === mySeat() ? '我方' : seatName(seat))+'提供'))
  if (seat === mySeat() && frame.private_state.cash != null) {
    header.append(element('small','可用 '+moneyText(frame.private_state.cash)))
  }
  const cards = element('div',null,'trade-assets')
  const available = editing ? inventory(seat) : selected
  const remaining = [...selected]
  for (const id of available) {
    const card = editing ? button('', () => {
      const pressed = card.getAttribute('aria-pressed') === 'true'
      if (pressed) selected.splice(selected.indexOf(id),1)
      else selected.push(id)
      card.setAttribute('aria-pressed',String(!pressed))
      updateTrade()
    }) : element('div')
    card.className = 'trade-card'
    card.dataset.asset = id
    if (editing) {
      const index = remaining.indexOf(id)
      card.setAttribute('aria-pressed',String(index >= 0))
      if (index >= 0) remaining.splice(index,1)
    }
    const space = spaces[id]
    card.style.setProperty('--band',districtColors[space?.group] || (space ? '#386458' : '#b77e32'))
    const info = element('span')
    info.append(element('b',assetLabel(id)),element('small',space ?
      (ledger(id)?.[3] ? '已抵押 · ' : '原价 ')+moneyText(space.price) : '持有至使用'))
    card.append(space ? siteImage(id) : icon('bars'),info)
    cards.append(card)
  }
  if (!available.length) cards.append(element('p', editing ? '暂无可交易资产' : '未提供地契或出狱卡'))
  column.append(header,cards)
  const amount = Math.max(0,side ? -editor.cash : editor.cash)
  if (editing) column.append(cashControls(side,amount))
  else column.append(element('p',amount ? '支付现金 '+moneyText(amount) : '不支付现金','trade-payment'))
  return column
}

function cashControls(side,amount) {
  const wrap = element('div',null,'trade-money')
  const label = element('label',side ? '对方支付 ¥' : '我方支付 ¥')
  const input = element('input')
  input.type = 'number'
  input.min = 0
  input.step = 1
  input.inputMode = 'numeric'
  input.value = amount
  input.id = 'trade-cash-'+side
  input.onfocus = () => input.select()
  const set = value => {
    input.value = value
    input.dispatchEvent(new Event('input'))
  }
  input.oninput = () => {
    const other = $('trade-cash-'+(1-side))
    if (input.valueAsNumber !== 0 || input.validity.badInput) other.value = 0
    const values = [0,1].map(i => {
      const field = $('trade-cash-'+i)
      return field.validity.valid && field.value !== '' ? field.valueAsNumber : NaN
    })
    editor.cash = values[0]-values[1]
    updateTrade()
  }
  label.append(input)
  const steps = element('div',null,'trade-steps')
  for (const step of [-100,-50,-10,10,50,100]) {
    steps.append(button((step>0?'+':'')+step,()=>set(Math.max(0,(input.valueAsNumber||0)+step))))
  }
  const presets = element('div',null,'trade-presets')
  presets.append(element('span','按所购地契'))
  for (const percent of [100,120,150]) {
    const preset = button(percent === 100 ? '原价' : percent+'%',()=>{
      set(Math.round(totalPrice(side)*percent/100))
    })
    presets.append(preset)
  }
  wrap.append(label,steps,presets)
  return wrap
}
function totalPrice(side) {
  return (side ? editor.give : editor.take).reduce((sum,id)=>sum+(spaces[id]?.price || 0),0)
}

function updateTrade() {
  const {type,cash,give,take,left,seat} = editor
  const editing = type !== 'view'
  const own = left === mySeat()
  const wallet = frame.private_state?.cash
  const valid = Number.isSafeInteger(cash)
  const terms = (ids,n) => [listAssets(ids),n>0 ? moneyText(n) : ''].filter(Boolean).join(' + ') || '无'
  const balance = $('trade-balance')
  // 接手时逐张计息，每笔独立向上取整。立即赎回还要支付本金。
  const loans = take.filter(id=>ledger(id)?.[3]).map(id=>spaces[id].mortgage)
  const fee = loans.reduce((sum,n)=>sum+Math.ceil(n/10),0)
  const principal = loans.reduce((sum,n)=>sum+n,0)
  const net = -cash-fee
  const preview = own && valid && wallet != null
  balance.textContent = preview ? '预计余额 '+moneyText(wallet+net) : ''
  balance.classList.toggle('short',preview && wallet+net < 0)
  $('trade-summary').textContent = (own ? '你付出 ' : seatName(left)+' 付出 ')+terms(give,cash)+
    (own ? '，获得 ' : '，'+seatName(seat)+' 付出 ')+terms(take,-cash)
  if (preview) {
    const deeds = ids=>ids.filter(id=>spaces[id]?.price).length
    const change = deeds(take)-deeds(give)
    const signed = n=>n>0?'+'+n:String(n)
    $('trade-summary').textContent += ' ｜ 地契净增减 '+signed(change)+' 张，现金净变化 '+signed(net)+' 元'
    if (fee) $('trade-summary').textContent += '（保留抵押，含利息 '+moneyText(fee)+'）'
  }
  if (type === 'counter' && valid && frame.private_state?.deal) {
    const old = originalTerms(frame.private_state.deal)
    const diff = (a,b) => a.filter(id => !b.includes(id))
    const changes = []
    for (const [name,now,prev] of [['付出',give,old.give],['获得',take,old.take]]) {
      for (const [op,ids] of [['新增',diff(now,prev)],['移除',diff(prev,now)]])
        if (ids.length) changes.push(op+name+' '+listAssets(ids))
    }
    const delta = old.cash-cash
    if (delta) changes.push('我方现金净变化 '+(delta>0?'+':'−')+moneyText(Math.abs(delta)))
    $('trade-summary').textContent += ' ｜ 较原报价 · '+(changes.join('，') || '尚无改动')
  }
  let issue = ''
  const action = offer(type)
  if (editing) {
    const limits = action?.payload_schema.properties.cash
    if (!action) issue = '当前报价已失效'
    else if (!valid) issue = '请填写非负整数金额'
    else if (cash > limits.maximum) issue = '可用现金不足'
    else if (cash < limits.minimum) issue = '索取金额超出范围'
    else if (!give.length && !take.length) issue = '请至少选择一张地契或出狱卡'
    else if (type === 'counter') {
      const original = originalTerms(frame.private_state.deal)
      if (cash === original.cash && sameAssets(give,original.give) && sameAssets(take,original.take)) {
        issue = '请修改金额或资产后再还价'
      }
    }
    tradeDialog.querySelectorAll('.trade-presets').forEach((row,side)=>{
      for (const btn of row.querySelectorAll('button')) btn.disabled = !totalPrice(side)
    })
    $('trade-send').disabled = !!issue || !actionable()
  } else {
    if (offer('decline') && !offer('accept')) issue = offer('counter') ?
      '当前条件无法成交，请还价或拒绝' : '当前条件无法成交，请拒绝报价'
    for (const btn of $('trade-actions').querySelectorAll('[data-action]')) btn.disabled = !actionable()
  }
  const pledged = [...give,...take].some(id=>ledger(id)?.[3])
  const gift = own && give.length && !take.length && cash >= 0
  $('trade-warning').textContent = issue || [
    gift && '你将无偿给出资产，请核对对方支付的金额。',
    preview && fee ? '全部立即赎回另付本金 '+moneyText(principal)+'，预计余额 '+moneyText(wallet+net-principal)+'。' :
      pledged && '抵押地契由接手方逐张支付利息。',
    preview && wallet+net < 0 && '支付利息后现金不足，需筹款。'
  ].filter(Boolean).join(' ')
}

$('trade-close').onclick = closeTrade
$('show-deal').onclick = viewQuote
document.addEventListener('keydown',event=>{
  if (event.key === 'Escape' && tradeDialog.open) closeTrade()
})
