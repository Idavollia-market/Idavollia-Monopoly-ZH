/** 地产大亨个人物资面板。按选定席位显示公开持牌，现金与交易只取当前查看者的裁剪投影。 */
'use strict'

let handSignature

// 只在入房或实际查看者改变时选择本人。普通回合、拍卖和交易响应共用同一个选择器。
function resetWallet(view) {
  const picker = $('wallet-seat')
  picker.replaceChildren()
  for (const player of view.players) {
    const own = player.actor_id === view.viewer_id
    const opt = element('option', player.seat_no+' 号 · '+player.display_name+(own?'（自己）':''))
    opt.value = player.actor_id
    picker.append(opt)
  }
  if (view.players.some(p=>p.actor_id===view.viewer_id)) picker.value = view.viewer_id
  handSignature = undefined
  $('hand').replaceChildren()
  $('wallet').close()
  $('open-wallet').disabled = !view.players.length
}
function renderHand(actor, cards) {
  const hand = $('hand')
  const signature = JSON.stringify([actor,cards])
  if (signature === handSignature) return
  handSignature = signature
  const expanded = new Set(hand.dataset.actor === actor
    ? Array.from(hand.querySelectorAll('details[open]'), d=>d.dataset.art) : [])
  hand.dataset.actor = actor
  hand.replaceChildren()
  if (!cards.length) hand.append(element('p','暂无地契或出狱卡'))
  for (const card of cards) {
    const row = element('details')
    row.dataset.art = card.asset_id
    row.open = expanded.has(card.asset_id)
    const summary = element('summary',card.caption || card.alt)
    const face = element('div',null,'hand-face')
    const event = card.asset_id.startsWith('event_')
    const slot = Number(card.asset_id.split('_')[1]) - (event ? 86 : 0)
    paintCard(face,event?'event':'space',slot)
    row.append(summary,face)
    if (card.detail) row.append(element('p',card.detail))
    hand.append(row)
  }
}
// 只读取公开的产权和持牌，与私密余额分开渲染。
function holdingCards(pub, index) {
  const cards = []
  for (const [cell, owner, count, pledged] of pub.lots || []) {
    if (owner !== index) continue
    const space = spaces[cell]
    cards.push({asset_id: space.asset, caption: space.name + ' · ' + (pledged ? '已抵押' : building(count)), detail: space.detail})
  }
  for (const pass of pub.seats[index].held_passes || []) {
    cards.push({asset_id: 'event_' + pass.face, caption: pass.label, detail: pass.detail})
  }
  return cards
}
function renderWallet() {
  const actor = $('wallet-seat').value
  const index = frame.players.findIndex(p => p.actor_id === actor)
  if (index < 0) return
  const priv = frame.private_state || {}
  const cash = priv.balances?.[index] ?? (actor === frame.viewer_id ? priv.cash : undefined)
  $('wallet-cash').hidden = cash == null
  $('wallet-cash').textContent = cash == null ? '' : '手中现金 · ' + cash
  const cards = holdingCards(frame.public_state, index)
  const passes = frame.public_state.seats[index].passes || 0
  const deeds = cards.filter(card => card.asset_id.startsWith('deed_')).length
  $('wallet-counts').textContent = '地契 ' + deeds + ' 张 · 出狱卡 ' + passes + ' 张'
  renderHand(actor, cards)
}

function openWallet() {
  if (!$('wallet').open) $('wallet').showModal()
  $('wallet').scrollTop = 0
}
function syncWallet(viewerChanged) {
  if (viewerChanged) resetWallet(frame)
  renderWallet()
  syncTrade()
}

$('open-wallet').addEventListener('click', () => openWallet())
$('close-wallet').addEventListener('click', () => $('wallet').close())
document.addEventListener('click', event => {
  const dialog = $('wallet')
  if (!dialog.open || (event.target !== dialog && event.target !== document.body && event.target !== document.documentElement)) return
  const r = dialog.getBoundingClientRect()
  if (event.clientX < r.left || event.clientX > r.right || event.clientY < r.top || event.clientY > r.bottom) dialog.close()
})
$('wallet-seat').addEventListener('change', renderWallet)
