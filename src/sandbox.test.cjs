/** 沙盒动作回归测试。验证宿主回执与同一席位的下一阶段以不同顺序到达时的提交行为。 */
const assert = require('node:assert/strict')
const { readFileSync } = require('node:fs')
const path = require('node:path')
const { test } = require('node:test')
const { runInNewContext } = require('node:vm')

const script = readFileSync(path.join(__dirname, '../ui_bundle/sandbox.js'), 'utf8')

function openPanel() {
  const actions = []
  const error = { textContent: '' }
  const parent = {
    postMessage(message) {
      if (message.type === 'action_submit') actions.push(message)
    },
  }
  let receive
  const submit = runInNewContext(script + "\nconnectPanel('board', () => {}, () => {})", {
    parent,
    window: { addEventListener(_type, listener) { receive = listener } },
    document: {
      querySelector: () => ({ getBoundingClientRect: () => ({ height: 100 }) }),
      getElementById: () => error,
    },
    ResizeObserver: class { observe() {} },
  })
  function send(data) { receive({ source: parent, data }) }
  function sync(phaseSeq) {
    send({ type: 'view_sync', read_only: false, view: {
      room_id: 'room', viewer_id: 'player', phase_seq: phaseSeq, allowed_actions: [{ action_type: 'roll' }],
    } })
  }
  function result(action, ok) {
    send({ type: 'action_result', request_id: action.request_id, ok, error: '请重试' })
  }
  return { actions, error, sync, result, click: () => submit('roll', {}) }
}

for (const order of ['投影先到', '回执先到']) {
  test(order + '时，待成功回执和新投影到齐才开放下一步', () => {
    const panel = openPanel()
    panel.sync(1)
    panel.click()
    const first = panel.actions[0]
    const next = () => panel.sync(2)
    const ack = () => panel.result(first, true)
    const [before, after] = order === '投影先到' ? [next, ack] : [ack, next]
    before()
    panel.click()
    assert.equal(panel.actions.length, 1)
    after()
    panel.click()
    assert.deepEqual(panel.actions.map(a => a.expected_phase_seq), [1, 2])
    assert.notEqual(panel.actions[1].request_id, first.request_id)
  })
}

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
