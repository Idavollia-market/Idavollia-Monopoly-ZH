/** 用 Playwright 的 Chromium 测试真实网格和动画，运行 node --test src/corners.test.cjs。 */
const {test} = require('node:test')
const assert = require('node:assert/strict')
const {pathToFileURL} = require('node:url')
const path = require('node:path')

test('转角相邻格互不重叠，逐格移动与多人停靠使用相同坐标', async t => {
  let playwright
  try { playwright = require('playwright') } catch (error) {
    if (error.code !== 'MODULE_NOT_FOUND') throw error
    return t.skip('需要本机安装 Playwright 和 Chromium')
  }
  const browser = await playwright.chromium.launch({executablePath:process.env.CHROMIUM_PATH})
  t.after(() => browser.close())
  const page = await browser.newPage({reducedMotion:'no-preference'})
  const errors = []
  page.on('pageerror', e => errors.push(e.message))
  await page.goto(pathToFileURL(path.join(__dirname,'../ui_bundle/index.html')).href)
  for (const width of [390,1135,1375,1920]) {
    await page.setViewportSize({width,height:815})
    await page.evaluate(async () => {
      const box = node => node.getBoundingClientRect()
      const inside = (a,b) => a.left>=b.left-.5 && a.right<=b.right+.5 &&
        a.top>=b.top-.5 && a.bottom<=b.bottom+.5
      const same = (a,b) => inside(a,b) && inside(b,a)
      const pawn = () => document.querySelector('[data-instance-id="pawn-p1"]')
      const cell = i => document.querySelector('[data-instance-id="cell-'+i+'"]')
      const anchor = i => ({kind:'instance',id:'cell-'+i})
      let seq=0
      async function show(positions,route) {
        const players=positions.map((_,i)=>({actor_id:'p'+(i+1),seat_no:i+1,display_name:'玩家'+i}))
        const view={room_id:'corners',viewer_id:'p1',players,allowed_actions:[],phase_seq:++seq,
          public_state:{turn:0,stock:[32,12],deck_counts:[68,46],dice:[5,2],
            seats:positions.map((pos,token)=>({pos,token}))}}
        const presentation=route && {batch_id:String(seq),mode:'queue',cues:[{
          kind:'move',subject:{id:'pawn-p1'},from:anchor(route[0]),
          via:route.slice(1,-1).map(anchor),to:anchor(route.at(-1))
        }]}
        await new Promise(resolve=>{
          function received(e) {
            if (e.data.type!=='view_sync') return
            window.removeEventListener('message',received)
            resolve()
          }
          window.addEventListener('message',received)
          window.postMessage({type:'view_sync',view,presentation,read_only:true},'*')
        })
      }
      for (const corner of [0,10,20,30]) {
        const before=(corner+39)%40, after=corner+1
        await show([before,corner,after])
        for (const i of [before,corner,after]) {
          const tile=cell(i)
          const piece=box(tile.querySelector('.piece'))
          if (!inside(piece,box(tile))) throw Error('棋子越界 '+i)
          for (const text of tile.querySelectorAll('.tile b,.price,.city')) {
            const r=box(text)
            if (r.right>piece.left+.5 && r.left<piece.right-.5 && r.top<piece.bottom-.5 && r.bottom>piece.top+.5)
              throw Error('遮挡文字 '+i)
          }
        }
        await show([before,before,after])
        const start=box(pawn())
        await show([after,before,after],[before,corner,after])
        const ghost=document.querySelector('.flyer')
        const animation=ghost.getAnimations()[0]
        animation.pause()
        animation.currentTime=0
        if (!same(box(ghost),start)) throw Error('起跳错位 '+before)
        animation.currentTime=animation.effect.getTiming().duration/2
        if (!inside(box(ghost),box(cell(corner)))) throw Error('转角错位 '+corner)
        animation.currentTime=animation.effect.getTiming().duration-.01
        const end=box(ghost)
        document.getElementById('skip').click()
        if (!same(end,box(pawn())) || document.querySelector('.transient,.travelling'))
          throw Error('同格落点错位或跳过后有残影 '+after)
      }
    })
  }
  assert.deepEqual(errors,[])
})
