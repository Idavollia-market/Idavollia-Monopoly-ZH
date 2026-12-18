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
function ghostAt(move) {
  const board=$('board')
  const real=[...board.querySelectorAll('.piece')].find(el=>el.dataset.instanceId===move.subject.id)
  if (!real) return null
  real.classList.add('travelling')
  const ghost=real.cloneNode()
  ghost.className='flyer transient'
  ghost.alt=''
  delete ghost.dataset.instanceId
  board.append(ghost)
  const at=anchor=>{
    const slot=cells[Number(anchor.id.slice(5))].querySelector('.pieces')
    const r=slot.getBoundingClientRect(),origin=board.getBoundingClientRect()
    return {left:r.left+r.width/2-origin.left-board.clientLeft,top:r.top+r.height/2-origin.top-board.clientTop}
  }
  const start=at(move.from)
  ghost.style.left=start.left+'px'
  ghost.style.top=start.top+'px'
  return {ghost,at}
}
function hop(move,duration) {
  if (!track) return
  const {ghost,at}=track
  const points=[move.from,...(move.via||[]),move.to].map(at)
  const frames=[]
  // 每个途经格都是一次落地，跨越起点、倒退和入狱路径均来自引擎。
  for (const [j,p] of points.entries()) {
    if (j>0) {
      const prev=points[j-1]
      frames.push({left:(prev.left+p.left)/2+'px',top:(prev.top+p.top)/2-13+'px',scale:1.07,easing:'ease-in'})
    }
    frames.push({left:p.left+'px',top:p.top+'px',scale:1,easing:'ease-out'})
  }
  const end=frames.at(-1)
  ghost.style.left=end.left
  ghost.style.top=end.top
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
