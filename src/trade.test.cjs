/** 用实际 WASM 投影与 Chromium 检查交易双栏、行动浮条交接、还价和视角隔离。 */
const {test} = require('node:test')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const path = require('node:path')
const {pathToFileURL} = require('node:url')
const root = process.env.ATP_ROOT || path.resolve(__dirname,'..')
const qa = path.resolve(__dirname,'../target/trade-qa')

function game() {
  let seed = 123n
  const wasm = new WebAssembly.Instance(new WebAssembly.Module(fs.readFileSync(path.join(root,'plugin.wasm'))), {
    atp:{host_log(){},host_rng_next_u64:()=>seed=BigInt.asUintN(64,seed*6364136223846793005n+1n)}
  }).exports
  function invoke(op,input) {
    const bytes = Buffer.from(JSON.stringify(input)), ptr = wasm.atp_alloc(bytes.length)
    new Uint8Array(wasm.memory.buffer,ptr,bytes.length).set(bytes)
    const out = wasm.atp_call(op,ptr,bytes.length), addr = Number(out>>32n), n = Number(out&0xffffffffn)
    const msg = JSON.parse(Buffer.from(wasm.memory.buffer,addr,n).toString())
    wasm.atp_free(ptr,bytes.length)
    wasm.atp_free(addr,n)
    assert.equal(msg.status,'ok',msg.message)
    return msg.value
  }
  const players = ['房主','AI 2','AI 3'].map((display_name,i)=>({
    id:'p'+i,display_name,seat_no:i+1,player_type:i?'ai':'local_human'
  }))
  let state = invoke(1,{room_id:'trade',config:{mode:0},players,rng_seed:1}).state
  let seq = 1
  state.data.turn = 0
  state.phase.active_speaker_id = 'p0'
  for (const cell of [1,5,18]) state.data.lots[cell].owner = 0
  for (const cell of [6,8,21,39]) state.data.lots[cell].owner = 1
  state.data.lots[21].mortgaged = true
  state.data.lots[3].owner = 2
  state.data.people[0].passes = [88,88]
  return {
    view(id=state.phase.active_speaker_id) {
      return {...invoke(2,{state,viewer:{viewer_id:id,access:'player'}}),phase_seq:seq}
    },
    apply(action) {
      state = invoke(4,{state,actor_id:state.phase.active_speaker_id,action}).state
      seq++
    }
  }
}
test('从地契发起交易，编辑不触发行动，双方还价后一次成交', async t=>{
  let chromium
  try { ({chromium}=require('playwright')) } catch (e) {
    if (e.code!=='MODULE_NOT_FOUND') throw e
    return t.skip('需安装 Playwright 和 Chromium')
  }
  const g = game()
  const browser = await chromium.launch({executablePath:process.env.CHROMIUM_PATH})
  t.after(()=>browser.close())
  const page = await browser.newPage({viewport:{width:1375,height:815},reducedMotion:'reduce'})
  const errors = []
  page.on('pageerror',e=>{errors.push(e.message);console.error(e)})
  page.setDefaultTimeout(4500)
  await page.goto(pathToFileURL(path.join(root,'ui_bundle/index.html')).href)
  await page.evaluate(()=>{
    window.calls=[]
    window.addEventListener('message',e=>{
      if (['action_update','action_confirm','action_begin'].includes(e.data.type)) calls.push(e.data)
    })
  })
  const send = data => page.evaluate(msg=>window.postMessage(msg,'*'),data)
  async function sync(view=g.view(),read_only=false) {
    await send({type:'view_sync',view,read_only})
    await page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))))
    assert.deepEqual(errors,[])
  }
  const click = s=>page.locator(s).click()
  const count = ()=>page.evaluate(()=>calls.length)
  const dialog=page.locator('#trade')
  const shot = async name=>{
    fs.mkdirSync(qa,{recursive:true})
    await page.mouse.move(0,0)
    await page.screenshot({path:path.join(qa,name+'.png')})
  }
  async function submit(s,type,expected) {
    const n=await count()
    await click(s)
    await page.waitForFunction(n=>calls.length>n,n)
    const msg=await page.evaluate(()=>calls.at(-1))
    assert.equal(msg.type,'action_update')
    assert.equal(msg.action_type,type)
    assert.deepEqual(msg.payload,expected)
    assert.equal(msg.expected_phase_seq,g.view().phase_seq)
    await send({type:'action_state',action_type:type,payload:msg.payload,expected_phase_seq:msg.expected_phase_seq,
      busy:false,ready:true,draft_id:msg.request_id})
    await dialog.waitFor({state:'hidden'})
    assert.equal(await count(),n+1)
    g.apply({action_type:type,payload:msg.payload})
    await sync()
  }
  await sync()
  await click('[data-action=trade]')
  await click('[data-asset="6"]')
  await page.selectOption('#trade-peer select','2')
  assert.equal(await page.locator('#trade-send').isDisabled(),true)
  await click('#trade-close')
  await click('[data-instance-id=cell-1]')
  await click('#property-actions button:first-child')
  assert.equal(await page.inputValue('#trade-cash-1'),'60')
  await page.selectOption('#trade-peer select','2')
  assert.match(await page.innerText('#trade-warning'),/无偿/)
  await click('#trade-close')
  await click('[data-instance-id=cell-6]')
  await click('#property-actions button:last-child')
  assert.equal(await page.inputValue('#wallet-seat'),'p1')
  assert.equal(await page.locator('#wallet-cash').isVisible(),false)
  await click('#close-wallet')
  await click('#property-actions button:first-child')
  assert.equal(await page.inputValue('#trade-cash-0'),'100')
  await click('.trade-column:first-child .trade-presets button:nth-of-type(2)')
  assert.equal(await page.inputValue('#trade-cash-0'),'120')
  await page.fill('#trade-cash-1','50')
  assert.equal(await page.inputValue('#trade-cash-0'),'0')
  for (const bad of ['-1','1501','2.5']) {
    await page.fill('#trade-cash-0',bad)
    assert.equal(await page.locator('#trade-send').isDisabled(),true)
  }
  await page.fill('#trade-cash-0','120')
  await click('[data-asset="21"]')
  assert.match(await page.innerText('#trade-summary'),/保留抵押，含利息 ¥11/)
  assert.match(await page.innerText('#trade-balance'),/1,369/)
  assert.match(await page.innerText('#trade-warning'),/立即赎回.*1,259/)
  await click('[data-asset="21"]')
  assert.match(await page.innerText('#trade-balance'),/1,380/)
  await shot('editor')
  await page.setViewportSize({width:390,height:730})
  await shot('mobile')
  assert.ok(await dialog.evaluate(d=>d.scrollWidth<=d.clientWidth))
  await page.setViewportSize({width:1375,height:815})
  assert.equal(await count(),0)
  await submit('#trade-send','trade',{seat:1,take:'成都锦里',cash:120})
  assert.ok(!g.view('p2').private_state.deal)
  await shot('reply')
  await click('[data-action=counter]')
  assert.equal(await page.inputValue('#trade-cash-1'),'120')
  assert.equal(await page.locator('#trade-send').isDisabled(),true)
  await page.fill('#trade-cash-1','180')
  await submit('#trade-send','counter',{seat:0,give:'成都锦里',cash:-180})
  await click('[data-action=counter]')
  await page.fill('#trade-cash-0','150')
  await submit('#trade-send','counter',{seat:1,take:'成都锦里',cash:150})
  await submit('[data-action=accept]','accept',{})
  assert.equal(g.view().private_state.cash,1350)
  assert.equal(g.view('p1').private_state.cash,1650)
  assert.ok(g.view().public_state.seats[0].tradable.includes(6))
  await click('[data-action=trade]')
  for (const card of await page.locator('[data-asset="88"]').all()) await card.click()
  await click('[data-asset="1"]')
  await click('[data-asset="8"]')
  await click('.trade-column:last-child .trade-steps button:last-child')
  await submit('#trade-send','trade',{seat:1,give:'公益金出狱卡（免费出狱）、公益金出狱卡（免费出狱）、大理古城',take:'成都春熙路',cash:-100})
  await submit('[data-action=decline]','decline',{})
  assert.equal(g.view().private_state.cash,1350)
  assert.equal(g.view().public_state.seats[0].tradable.filter(id=>id===88).length,2)
  await click('[data-action=trade]')
  await sync(g.view('p2'),true)
  assert.equal(await dialog.isVisible(),false)
  assert.equal(await page.locator('[data-action=trade]').count(),0)
  assert.deepEqual(errors,[])
})
