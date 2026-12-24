/** 沙盒动作回归测试。验证改选、取消、忙碌和过期回执。 */
const assert = require('node:assert/strict')
const { readFileSync } = require('node:fs')
const path = require('node:path')
const { test } = require('node:test')
const { runInNewContext } = require('node:vm')

const script = ['actions.js', 'draft.js', 'sandbox.js']
  .map(name => readFileSync(path.join(__dirname, '../ui_bundle', name), 'utf8')).join('\n;\n')

function openPanel() {
  const actions = []
  const resizes = []
  const classes = new Set()
  const error = { textContent: '' }
  let height = 100
  const parent = {
    postMessage(message) {
      if (message.type === 'action_update') actions.push(message)
      if (message.type === 'resize') resizes.push(message.height)
    },
  }
  const listeners = []
  const submit = runInNewContext(script + "\nconnectPanel('board', () => {}, () => {})", {
    parent,
    window: { addEventListener(_type, listener) { listeners.push(listener) } },
    document: {
      body: { getBoundingClientRect: () => ({ top: 64 }) },
      documentElement: { classList: { toggle(name, force) { force ? classes.add(name) : classes.delete(name) } } },
      querySelector: () => ({ getBoundingClientRect: () => ({ height }) }),
      getElementById: () => error,
    },
    ResizeObserver: class { observe() {} },
  })
  function send(data) { listeners.forEach(receive => receive({ source: parent, data })) }
  function sync(phaseSeq, readOnly = false) {
    send({ type: 'view_sync', read_only: readOnly, view: {
      room_id: 'room', viewer_id: 'player', phase_seq: phaseSeq, allowed_actions: [{ action_type: 'roll' }],
    } })
  }
  function result(action, ok) {
    send({ type: 'action_result', request_id: action.request_id, ok, error: '请重试' })
  }
  return { actions, resizes, classes, setHeight(h) { height = h }, error, sync, result, send, click: () => submit('roll', {}) }
}

test('layout_mode 在 auto 与 allocated 间切换时正确上报和暂停 resize', () => {
  const p = openPanel()
  p.sync(1)
  assert.deepEqual(p.resizes, [])
  p.send({ type: 'layout_mode', height: 'auto' })
  assert.deepEqual(p.resizes, [164])
  assert.equal(p.classes.has('layout-allocated'), false)
  p.send({ type: 'layout_mode', height: 'allocated' })
  assert.equal(p.classes.has('layout-allocated'), true)
  p.setHeight(240)
  p.sync(2)
  assert.deepEqual(p.resizes, [164])
  p.send({ type: 'layout_mode', height: 'auto' })
  assert.equal(p.classes.has('layout-allocated'), false)
  assert.deepEqual(p.resizes, [164, 304])
})

test('改选无需等待回执，忙时、只读时和过期的请求不能影响行动', () => {
  const p = openPanel()
  p.sync(1)
  p.click()
  const state = {type:'action_state', expected_phase_seq:1, action_type:'roll', payload:{}, ready:true}
  p.send({...state, busy:false})
  p.click()
  assert.equal(p.actions.length, 2)
  assert.notEqual(p.actions[0].request_id, p.actions[1].request_id)
  p.result(p.actions[0], false)
  assert.match(p.error.textContent, /行动浮条/)
  p.send({...state, busy:true})
  p.click()
  assert.equal(p.actions.length, 2)
  p.sync(2)
  p.send({...state, busy:true})
  p.result(p.actions[1], false)
  assert.equal(p.error.textContent, '')
  p.click()
  assert.deepEqual(p.actions.map(a => a.expected_phase_seq), [1, 1, 2])
  p.sync(2, true)
  p.click()
  assert.equal(p.actions.length, 3)
})

test('取消草稿后可以立即重新选择', () => {
  const p = openPanel()
  p.sync(1)
  p.click()
  p.send({type:'action_state', expected_phase_seq:1, busy:false, action_type:null, ready:false})
  p.click()
  assert.equal(p.actions.length, 2)
})

test('同阶段失败允许重试，过期的失败回执不在新阶段显示', () => {
  const panel = openPanel()
  panel.sync(1)
  panel.click()
  panel.result(panel.actions[0], false)
  assert.equal(panel.error.textContent, '请重试')
  panel.click()
  panel.sync(2)
  panel.result(panel.actions[1], false)
  assert.equal(panel.error.textContent, '')
  panel.click()
  assert.deepEqual(panel.actions.map(a => a.expected_phase_seq), [1, 1, 2])
})
