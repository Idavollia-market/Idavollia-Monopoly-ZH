/** 演出仅操作投影的副本。跳过、切换视角和新投影均清理现场，结算不依赖动画。 */
'use strict'

const reduceMotion=()=>window.matchMedia('(prefers-reduced-motion: reduce)').matches
let track
const effects=new Set()
function playEffect(node,frames,duration,easing='linear') {
  const animation=node.animate(frames,{duration,easing})
  effects.add(animation)
  animation.onfinish=()=>effects.delete(animation)
}
function cleanMotion() {
  for (const animation of effects) animation.cancel()
  effects.clear()
  document.querySelectorAll('.transient').forEach(el=>el.remove())
  document.querySelectorAll('.travelling').forEach(el=>el.classList.remove('travelling'))
  track=null
  $('playback').hidden=true
}
function findPawn(move) {
  return [...$('board').querySelectorAll('.piece')].find(el=>el.dataset.instanceId===move.subject.id)
}
// 记录相对于棋盘内框的百分比，缩放或滚动后仍与格子对齐。
function pawnBox(node) {
  const board=$('board')
  const r=node.getBoundingClientRect(),origin=board.getBoundingClientRect()
  const x=100/(origin.width-2*board.clientLeft),y=100/(origin.height-2*board.clientTop)
  return {
    left:(r.left+r.width/2-origin.left-board.clientLeft)*x,
    top:(r.top+r.height/2-origin.top-board.clientTop)*y,
    width:r.width*x,height:r.height*y
  }
}
function pawnStyle(box) {
  return {left:box.left+'%',top:box.top+'%',width:box.width+'%',height:box.height+'%'}
}
function ghostAt(move,start) {
  const board=$('board')
  const real=findPawn(move)
  if (!real) return null
  real.classList.add('travelling')
  const ghost=real.cloneNode()
  ghost.className='flyer transient'
  ghost.alt=''
  delete ghost.dataset.instanceId
  board.append(ghost)
  const at=anchor=>pawnBox(cells[Number(anchor.id.slice(5))].querySelector('.pieces'))
  const current=start || at(move.from)
  Object.assign(ghost.style,pawnStyle(current))
  return {ghost,at,current,real}
}
function hop(move,duration) {
  if (!track) return
  const {ghost,at,current,real}=track
  // 多人同格时落到自己的格内位置。抽牌等连续移动从上一步落点继续。
  const end=real.closest('.space').dataset.instanceId===move.to.id ? pawnBox(real) : at(move.to)
  const points=[current,...(move.via||[]).map(at),end]
  const frames=[]
  // 每个途经格都是一次落地，跨越起点、倒退和入狱路径均来自引擎。
  for (const [j,p] of points.entries()) {
    if (j>0) {
      const prev=points[j-1]
      frames.push({left:(prev.left+p.left)/2+'%',top:(prev.top+p.top)/2-1.8+'%',scale:1.07,easing:'ease-in'})
    }
    frames.push({...pawnStyle(p),scale:1,easing:'ease-out'})
  }
  track.current=end
  Object.assign(ghost.style,pawnStyle(end))
  playEffect(ghost,frames,duration)
}
function flyBetween(node,from,to,duration,flip) {
  if (!from || !to) return
  node.classList.add('transient','delivery')
  node.setAttribute('aria-hidden','true')
  $('table').append(node)
  const dx=to.cx-from.cx,dy=to.cy-from.cy
  node.style.left=from.cx+'px'
  node.style.top=from.cy+'px'
  const translate=(x,y)=>'translate(-50%,-50%) translate('+x+'px,'+y+'px)'
  playEffect(node,[
    {transform:translate(0,0)+' scale(.72)',opacity:1},
    {transform:translate(dx*.5,dy*.5-40)+(flip?' rotateY(180deg)':' rotate(-30deg)')+' scale(1.15)',opacity:1},
    {transform:translate(dx,dy)+(flip?' rotateY(360deg)':' rotate(0deg)')+' scale(.65)',opacity:0}
  ],duration,'ease-in-out')
}
const scheduler=window.AtpSandboxMotion.createSandboxMotionScheduler({
  root:$('table'),maxBatchMs:3300,
  onGroup({mode,cues,anchors,durationMs}) {
    $('table').querySelectorAll('.delivery').forEach(el=>el.remove())
    for (const cue of cues) {
      const anchor=a=>anchors.get(window.AtpSandboxMotion.anchorKey(a))
      if (cue.kind==='roll') {
        $('dice').querySelectorAll('.die').forEach((face,i)=>playEffect(face,[
          {transform:'translate(-36px,-6px) rotate(-360deg)'},
          {transform:'translate(-20px,4px) rotate(-170deg)',offset:.45},
          {transform:'translate(-9px,-9px) rotate(-60deg)',offset:.68},
          {transform:'translate(0,0) rotate('+(i?10:-10)+'deg)'}
        ],durationMs,'ease-out'))
      } else if (cue.kind==='move') {
        hop(cue,durationMs)
      } else if (cue.kind==='draw') {
        const card=element('div',null,'drawn')
        card.append(icon(cue.from.id==='chance'?'luck':'fund'))
        const face=element('span')
        paintCard(face,'event',Number(cue.card_asset.split('_')[1])-86)
        card.append(face)
        flyBetween(card,anchor(cue.from),anchor(cue.to),durationMs,true)
      } else if (cue.kind==='float') {
        flyBetween(icon('coins'),anchor(cue.from),anchor(cue.to),durationMs,false)
      } else if (cue.kind==='spawn') {
        const cell=cells[Number(cue.to.id.slice(5))]
        const item=cell.querySelector('.houses') || cell.querySelector('.ownership')
        if (item) playEffect(item,[{transform:'translateY(-36px) scale(1.4)'},{transform:'translateY(1px)'},{transform:'none'}],durationMs,'ease-out')
        playEffect(cell,[{boxShadow:'inset 0 0 0 5px #ffc040'},{boxShadow:'none'}],durationMs)
      }
    }
    $('playback').hidden=mode!=='queue' && !track
    $('cue').textContent=cues.find(c=>c.title)?.title||''
  },
  onComplete:cleanMotion
})
