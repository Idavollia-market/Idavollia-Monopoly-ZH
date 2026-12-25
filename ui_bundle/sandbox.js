/** 地产大亨面板通信与牌面绘制。每个 iframe 独立跟踪自己的投影、请求和尺寸。 */
'use strict'

const $ = id => document.getElementById(id)
const spaces = window.MonopolySpaces
let frame, readOnly = true, boardDraft

function element(tag, text, cls) {
  const e = document.createElement(tag)
  if (text != null) e.textContent = text
  if (cls) e.className = cls
  return e
}
function button(text, handler, cls) {
  const b = element('button', text, cls)
  b.type = 'button'
  b.addEventListener('click', handler)
  return b
}
function paintCard(art, atlas, slot) {
  const rows = atlas === 'event' ? 8 : 5
  art.style.aspectRatio = atlas === 'event' ? '278 / 164' : '320 / 400'
  art.style.backgroundImage = 'url("./assets/'+atlas+'-atlas.webp")'
  art.style.backgroundSize = '800% '+(rows*100)+'%'
  art.style.backgroundPosition = (slot%8/7*100)+'% '+(Math.floor(slot/8)/(rows-1)*100)+'%'
}

function offer(id) { return frame?.allowed_actions.find(a => a.action_type === id) }
function actionable() { return frame && !readOnly && !boardDraft.busy && frame.allowed_actions.length > 0 }

function isTradeReply(action) {
  return action.action_type === 'accept' || action.action_type === 'decline' || action.action_type === 'counter'
}

// 先注册监听再通知宿主就绪。重新挂载后的首帧从宿主恢复，不向同屏的其他面板借状态。
function connectPanel(panelId, onView, onActionState) {
  const root = document.querySelector('main')
  let lastHeight = 0
  let autoHeight = false
  boardDraft = window.connectDraft((state, message) => {
    $('error').textContent = message
    onActionState(state)
  })
  function resize() {
    if (!autoHeight) return
    const height = Math.ceil(root.getBoundingClientRect().height + document.body.getBoundingClientRect().top)
    if (Number.isFinite(height) && height > 0 && height !== lastHeight) {
      lastHeight = height
      parent.postMessage({type:'resize', height}, '*')
    }
  }
  new ResizeObserver(resize).observe(root)
  window.addEventListener('message', ({source, data}) => {
    if (source !== parent || !data) return
    if (data.type === 'layout_mode') {
      autoHeight = data.height === 'auto'
      document.documentElement?.classList?.toggle('layout-allocated', !autoHeight)
      if (autoHeight) {
        lastHeight = 0
        resize()
      }
      return
    }
    if (data.type === 'view_sync' && data.view) {
      const previous = frame
      const next = data.view
      const viewerChanged = !previous || next.room_id !== previous.room_id || next.viewer_id !== previous.viewer_id
      const phaseChanged = viewerChanged || next.phase_seq !== previous.phase_seq
      const nextReadOnly = data.read_only !== false
      const actionsChanged = phaseChanged || readOnly !== nextReadOnly ||
        JSON.stringify(next.allowed_actions) !== JSON.stringify(previous.allowed_actions)
      frame = next
      readOnly = nextReadOnly
      if (phaseChanged || readOnly) $('error').textContent = ''
      onView(data, {previous, viewerChanged, phaseChanged, actionsChanged})
      resize()
    }
  })
  parent.postMessage({type:'ready'}, '*')
  return (actionType, payload) => {
    if (!actionable() || !offer(actionType)) return
    boardDraft.update(actionType, { ...payload })
  }
}
