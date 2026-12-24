/** 侧栏只读取公开的产权、库存、牌堆和竞拍信息。 */
'use strict'
const book = document.getElementById('book')
const title = id => window.MonopolySpaces[id].name
function add(parent, tag, text) {
  const node = document.createElement(tag)
  node.textContent = text
  parent.append(node)
  return node
}
function show(view) {
  book.replaceChildren()
  if (book.dataset.section === 'auction') return auction(view)
  document.documentElement.classList.toggle('secondary', Boolean(view.public_state.auction))
  ownership(view)
}
function auction(view) {
  const pub = view.public_state
  if (pub.auction) {
    const {leader, price, remaining} = pub.auction
    add(book,'h2','竞拍进度')
    add(book,'p',pub.prompt)
    add(book,'strong',leader == null ? '等待首个报价' : view.players[leader].display_name+' · ¥'+price)
    add(book,'small','仍在竞拍 '+remaining+' 席')
  }
}
function ownership(view) {
  const pub = view.public_state
  add(book,'h2','全桌产权')
  const [houses, hotels] = pub.stock
  const [chest, chance] = pub.deck_counts
  const supply = add(book,'div','')
  supply.className = 'supply'
  for (const value of [
    '银行剩余', '房屋 '+houses+' 栋', '旅馆 '+hotels+' 间',
    '牌堆现有', '公益金 '+chest+' 张', '机会 '+chance+' 张'
  ]) add(supply,'span',value)
  add(book,'small','出狱卡用后归还，其他牌抽后放回牌底。')
  for (const [i,seat] of view.players.entries()) {
    const lots = (pub.lots || []).filter(row => row[1] === i)
    const row = add(book,'section',seat.display_name+' · '+(lots.length ? '地契 '+lots.length+' 张' : '暂无地契'))
    if (!lots.length) continue
    const deeds = lots.map(([id,,count,pledged]) => {
      const status = pledged ? '已抵押' : count < 0 ? '旅馆' : count > 0 ? count+' 栋房屋' : ''
      return title(id)+(status ? '（'+status+'）' : '')
    })
    add(row,'small',deeds.join('、'))
  }
}
window.addEventListener('message', e => {
  if (e.source===parent && e.data?.type==='view_sync') show(e.data.view)
})
new ResizeObserver(() => parent.postMessage({type:'resize', height:Math.ceil(book.getBoundingClientRect().height + document.body.getBoundingClientRect().top)},'*')).observe(book)
parent.postMessage({type:'ready'},'*')
