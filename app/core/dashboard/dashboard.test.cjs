const assert = require('node:assert/strict')
const { readFileSync } = require('node:fs')
const { test } = require('node:test')
const vm = require('node:vm')

const html = readFileSync(`${__dirname}/dashboard.html`, 'utf8')
const scripts = [...html.matchAll(/<script(?:\s[^>]*)?>([\s\S]*?)<\/script>/g)]
  .map((match) => match[1])
  .filter((script) => script.trim() !== '')
assert.equal(scripts.length, 1, 'expected one inline dashboard script')

// Keep the real initialization and handlers, omitting only the version load, the network poll and its timer.
const polling = '\nloadVersion()\npoll()\nsetInterval(poll, POLL_MS)\n'
assert.ok(scripts[0].endsWith(polling), 'dashboard polling startup changed')
const source = scripts[0].slice(0, -polling.length)

class Target {
  listeners = new Map()

  addEventListener(type, listener, options = {}) {
    const entries = this.listeners.get(type) ?? []
    entries.push({ listener, once: options.once })
    this.listeners.set(type, entries)
  }

  removeEventListener(type, listener) {
    this.listeners.set(type, (this.listeners.get(type) ?? []).filter((entry) => entry.listener !== listener))
  }

  dispatch(type, properties = {}) {
    for (const { listener, once } of [...(this.listeners.get(type) ?? [])]) {
      listener({ currentTarget: this, ...properties })
      if (once) this.removeEventListener(type, listener)
    }
  }
}

function dashboard({ script = source, pageWidth = 1200, pageLeft = 0, pageTop = 0, pageHeight = 800, splitterWidth = 6, fetcher, storage = new Map(), search = '', hash = '', tauri } = {}) {
  const elements = new Map()
  const calls = []
  const geometry = { pageWidth, pageLeft, pageTop, pageHeight, splitterWidth }

  // Moves each of `nodes` from its parent to the end of the children of `parent`.
  const appendTo = (parent, nodes) => {
    for (const node of nodes) {
      node.remove?.()
      node.parentElement = parent
      parent.children = [...parent.children, node]
    }
  }

  const element = (id) => {
    const properties = new Map()
    const classes = new Set()
    let html = ''
    const el = Object.assign(new Target(), {
      id,
      style: {
        setProperty: (name, value) => properties.set(name, value),
        getPropertyValue: (name) => properties.get(name) ?? '',
      },
      classList: {
        add: (name) => classes.add(name),
        remove: (name) => classes.delete(name),
        toggle: (name, force = !classes.has(name)) => {
          if (force) classes.add(name)
          else classes.delete(name)
          return force
        },
        contains: (name) => classes.has(name),
      },
      setPointerCapture: () => {},
      value: '',
      selected: false,
      focused: false,
      focus: () => { el.focused = true },
      blur: () => { el.focused = false },
      select: () => { el.selected = true },
      querySelector: () => null,
      querySelectorAll: () => [],
      closest: (selector) => (selector.split(',').some((part) => part.trim() === `#${id}`) ? el : el.parentElement?.closest(selector) ?? null),
      replaceChildren: (...nodes) => {
        html = ''
        el.children = nodes
        for (const node of nodes) node.parentElement = el
      },
      append: (...nodes) => appendTo(el, nodes),
      children: [],
      scrollTop: 0,
      firstElementChild: null,
      getBoundingClientRect: () => ({
        width: id === 'splitter' ? geometry.splitterWidth : geometry.pageWidth,
        height: geometry.pageHeight,
        left: geometry.pageLeft,
        top: geometry.pageTop,
      }),
    })
    Object.defineProperty(el, 'innerHTML', {
      configurable: true,
      get: () => html,
      set: (value) => {
        html = value
        el.children = []
        if (id === 'term-tabs') {
          elements.delete('term-rename')
          const rename = value.match(/ id="term-rename" value="([^"]*)"/)
          if (rename !== null) {
            const input = element('term-rename')
            input.parentElement = el
            input.value = rename[1].replace(/&#(\d+);/g, (_, code) => String.fromCharCode(code))
          }
        }
      },
    })
    elements.set(id, el)
    return el
  }

  // Returns a detached element of `tag` that takes the focus, holds children, and matches `tag` and the ids of its parents. A textarea turns CRLF and CR in its value into LF.
  const createElement = (tag) => {
    let value = ''
    const el = {
      tagName: tag.toUpperCase(),
      get value() { return value },
      set value(text) { value = tag === 'textarea' ? text.replace(/\r\n?/g, '\n') : text },
      focused: false,
      parentElement: null,
      children: [],
      focus: () => { el.focused = true },
      blur: () => { el.focused = false },
      replaceChildren: (...nodes) => {
        el.children = []
        appendTo(el, nodes)
      },
      append: (...nodes) => appendTo(el, nodes),
      remove: () => {
        if (el.parentElement) el.parentElement.children = el.parentElement.children.filter((child) => child !== el)
        el.parentElement = null
      },
      closest: (selector) => (selector.split(',').some((part) => part.trim() === tag) ? el : el.parentElement?.closest(selector) ?? null),
    }
    return el
  }

  for (const id of ['board-header', 'alert', 'page', 'board-footer', 'version', 'term-store', 'status', 'problems', 'font-down', 'font-up', 'font-value', 'modal', 'modal-text', 'modal-input', 'modal-cancel', 'modal-commit', 'modal-ok', 'shortcuts', 'shortcuts-list', 'jump', 'jump-tabs', 'jump-input', 'jump-list', 'github-popup', 'github-popup-input', 'github-popup-list']) element(id)
  for (const dialog of [elements.get('modal'), elements.get('shortcuts'), elements.get('jump'), elements.get('github-popup')]) {
    dialog.showModal = () => { dialog.open = true }
    dialog.close = (value = '') => {
      dialog.returnValue = value
      dialog.open = false
      dialog.dispatch('close')
    }
  }
  elements.get('modal-commit').hidden = true
  elements.get('modal-ok').textContent = 'OK'

  let pageHtml = ''
  Object.defineProperty(elements.get('page'), 'innerHTML', {
    get: () => pageHtml,
    set(value) {
      pageHtml = value
      this.firstElementChild = element(/class="session-page[ "]/.test(value) ? 'session-page' : 'list')
      for (const [, id] of value.matchAll(/ id="([^"]+)"/g)) {
        element(id).parentElement = this.firstElementChild
      }
    },
  })

  const document = Object.assign(new Target(), {
    getElementById: (id) => elements.get(id) ?? null,
    createElement,
    documentElement: { style: { setProperty(name, value) { this[name] = value } } },
    visibilityState: 'visible',
    focused: true,
    hasFocus() { return this.focused },
  })
  const window = new Target()
  Object.defineProperty(window, 'innerHeight', { get: () => geometry.pageTop + geometry.pageHeight })
  if (tauri !== undefined) window.__TAURI__ = tauri
  const context = vm.createContext({
    document,
    window,
    location: { hash, search, assigned: [], get href() { return `http://127.0.0.1:8731/dashboard.html${this.search}${this.hash}` }, replace(url) { this.hash = url }, assign(url) { this.assigned.push(url) } },
    URL,
    URLSearchParams,
    localStorage: {
      getItem: (key) => storage.get(key) ?? null,
      setItem: (key, value) => storage.set(key, String(value)),
    },
    fetch: async (url, options) => {
      calls.push(url)
      if (!fetcher) throw new Error(`unexpected fetch: ${url}`)
      return fetcher(url, options)
    },
  })
  const run = (code) => vm.runInContext(code, context, { filename: 'dashboard.html' })
  run(script)
  return { run, context, elements, window, calls, geometry }
}

const session = { org: 'org', repo: 'repo', branch: 'main', id: 'session', dir: 'api/file/org/repo/main/session/', flow: 'build', stage: 'implement', round: 0 }
const filesUrl = 'api/files/org/repo/main/session'
const response = (text, ok = true, { status = ok ? 200 : 500, headers = {} } = {}) => ({
  ok,
  status,
  headers: new Headers(headers),
  text: async () => text,
})
const filesReply = (files) => response(JSON.stringify({ files }))
const sessionsReply = (sessions) => response(JSON.stringify({ sessions }))
const plain = (value) => JSON.parse(JSON.stringify(value))

function modelGate(app) {
  const failures = Array.from(app.run('timelineSelfCheck()'))
  assert.equal(failures.length, 0, `timeline self-check failed: ${failures.join(', ')}`)
}

test('the actual dashboard model passes every self-check', () => {
  const app = dashboard()
  modelGate(app)
  assert.equal(app.calls.length, 0)
})

test('the model gate rejects integerOrNull returning zero', () => {
  const original = 'function integerOrNull(value) {\n  return Number.isInteger(value) ? value : null\n}'
  assert.ok(source.includes(original), 'integerOrNull mutation target changed')
  const script = source.replace(original, 'function integerOrNull(value) {\n  return 0\n}')
  assert.throws(() => modelGate(dashboard({ script })), /timeline self-check failed:.*bad-types/)
})

test('rendering an old session lists files and never fetches an absent run log', async () => {
  const app = dashboard({ fetcher: () => filesReply(['session.json']) })
  app.context.session = session
  await app.run('renderWorktreePage("", session, null)')
  assert.deepEqual(app.calls, [filesUrl])
})

test('a listed run log is parsed after listing and tolerates a truncated line', async () => {
  const app = dashboard({
    fetcher: (url) => url.endsWith('runs.jsonl')
      ? response('{"stop":"spec","round":0,"agent":"writer","tokens":5}\n{"stop":"pl')
      : filesReply(['runs.jsonl']),
  })
  app.context.session = session
  await app.run('renderWorktreePage("", session, null)')
  assert.deepEqual(app.calls, [filesUrl, `${session.dir}runs.jsonl`])
  assert.match(app.elements.get('session-card').innerHTML, /5 agent tokens/)
  const runs = await app.run('loadRuns("a space/", ["runs.jsonl"])')
  assert.equal(runs.length, 1)
  assert.equal(runs[0].tokens, 5)
  assert.equal(app.calls.at(-1), 'a%20space/runs.jsonl')
})

test('run logs remain optional when fetching fails', async () => {
  for (const fetcher of [() => response('', false), () => { throw new Error('disconnected') }]) {
    const app = dashboard({ fetcher })
    assert.deepEqual(plain(await app.run('loadRuns("session/", ["runs.jsonl"])')), [])
    assert.deepEqual(app.calls, ['session/runs.jsonl'])
    assert.deepEqual(plain(await app.run('loadRuns("session/", [])')), [])
    assert.equal(app.calls.length, 1)
  }
})

test('splitter clamps dragging, resizing and reopening to the actual page and splitter widths', async () => {
  const app = dashboard({ pageWidth: 1200, pageLeft: 100, splitterWidth: 10, fetcher: () => response('') })
  app.context.session = session
  await app.run('renderWorktreePage("", session, null)')
  const splitter = app.elements.get('splitter')
  const left = () => Number.parseInt(app.elements.get('session-page').style.getPropertyValue('--left'))
  let prevented = false
  splitter.dispatch('pointerdown', { pointerId: 1, preventDefault: () => { prevented = true } })
  splitter.dispatch('pointermove', { clientX: 2000 })
  assert.ok(prevented)
  assert.equal(left(), 890)
  splitter.dispatch('pointermove', { clientX: 600 })
  assert.equal(left(), 500, 'drag accounts for the page offset')
  splitter.dispatch('pointermove', { clientX: 0 })
  assert.equal(left(), 320)
  splitter.dispatch('pointermove', { clientX: 2000 })
  splitter.dispatch('lostpointercapture')
  splitter.dispatch('pointermove', { clientX: 0 })
  assert.equal(left(), 890, 'drag stops when pointer capture is lost')

  app.geometry.pageWidth = 900
  app.window.dispatch('resize')
  assert.equal(left(), 590)
  app.geometry.pageWidth = 600
  app.window.dispatch('resize')
  assert.equal(left(), 290, 'viewer reservation wins when both column minima cannot fit')

  app.geometry.splitterWidth = 0
  app.geometry.pageWidth = 400
  app.window.dispatch('resize')
  assert.equal(left(), 290, 'mobile layout keeps the saved desktop width')
  assert.match(html, /@media \(max-width: 800px\)\s*\{\s*\.session-page \{ grid-template-columns: minmax\(0, 1fr\); grid-template-rows: auto auto auto minmax\(0, 55fr\) minmax\(0, 45fr\); \}/)

  app.elements.get('page').innerHTML = '<div>list</div>'
  app.geometry.pageWidth = 850
  app.geometry.splitterWidth = 10
  app.window.dispatch('resize')
  app.run('leftWidth = 1200')
  await app.run('renderWorktreePage("", session, null)')
  assert.equal(left(), 540)
  assert.ok(app.geometry.pageWidth - left() - app.geometry.splitterWidth >= 300)
})

test('window resizing before opening a session is safe', () => {
  dashboard().window.dispatch('resize')
})

test('revealing a node scrolls its card into view without a header offset', async () => {
  const app = dashboard({ fetcher: () => filesReply(['session.json']) })
  app.context.session = session
  await app.run('renderWorktreePage("", session, null)')

  const card = { style: {}, scrolled: null, scrollIntoView(options) { this.scrolled = options } }
  app.elements.get('timeline').querySelector = () => card
  app.run('revealNode(0)')

  assert.equal(card.style.scrollMarginTop, undefined)
  assert.deepEqual(plain(card.scrolled), { block: 'nearest' })
})

test('Request timing is hidden in every flow, including legacy zero and derived durations', () => {
  const app = dashboard()
  for (const flow of ['build', 'review', 'vibe']) {
    for (const durationMs of [0, 5000, null]) {
      app.context.session = { ...session, flow }
      app.context.entry = { stop: 'request', round: 0, durationMs, started: '2026-10-22T10:00:00Z', ended: '2026-10-22T10:01:00Z' }
      const card = app.run('nodeCardHtml(buildNodes(session, ["request.md"], parseRuns(JSON.stringify(entry)))[0], null, false)')
      assert.doesNotMatch(card, /class="when"/)
    }
  }
  const card = app.run('nodeCardHtml(withRuns(newNode("implement", 1, null, []), parseRuns(\'{"stop":"implement","round":1,"durationMs":5000}\')), null, false)')
  assert.match(card, /class="when">5s/)
})

test('session facts include stage, last round, deferred gaps and only recorded agent tokens', () => {
  const app = dashboard()
  app.context.session = { ...session, stage: 'done', round: 2, lastRound: true, counts: { deferred: 5, issued: 2 } }
  app.context.entries = [
    { stop: 'report', round: 1, agent: 'main', tokens: 9000 },
    { stop: 'implement', round: 1, agent: 'worker', tokens: 10 },
    { stop: 'review', round: 1, agent: 'reviewer', tokens: 5 },
    { stop: 'review', round: 1, agent: null, tokens: 1000 },
    { stop: 'triage', round: 1, agent: 'triager', tokens: null },
  ]
  const card = app.run('sessionStripHtml(session, parseRuns(entries.map(JSON.stringify).join("\\n")))')
  for (const fact of ['done', 'round 2', 'last round', '3 deferred without issue', '15 agent tokens']) {
    assert.ok(card.includes(`>${fact}</span>`), `missing session fact: ${fact}`)
  }
  app.context.session = { ...session, stage: 'blocked', blocked: { stage: 'implement' } }
  assert.match(app.run('sessionStripHtml(session, [])'), />blocked at implement<\/span>/)
  assert.doesNotMatch(app.run('sessionStripHtml(session, parseRuns(JSON.stringify(entries[0])))'), /agent tokens/)
  assert.doesNotMatch(app.run('sessionStripHtml(session, parseRuns(JSON.stringify(entries[4])))'), /agent tokens/)
  assert.match(app.run('sessionStripHtml(session, parseRuns(\'{"stop":"spec","round":0,"agent":"worker","tokens":0}\'))'), /0 agent tokens/)
})

test('blocked Implement keeps existing tasks as a link and session.json as its main file', () => {
  const app = dashboard()
  for (const flow of ['build', 'vibe']) {
    app.context.session = { ...session, flow, stage: 'blocked', blocked: { stage: 'implement', reason: 'needs input' } }
    const node = app.run('buildNodes(session, ["tasks.md"], []).find((node) => node.state === "blocked")')
    assert.equal(node.file, 'session.json')
    assert.equal(node.note, 'needs input')
    assert.deepEqual(plain(node.links), [{ label: 'tasks', path: 'tasks.md' }])
    assert.deepEqual(plain(app.run('buildNodes(session, [], []).find((node) => node.state === "blocked").links')), [])
  }
})

test('review rounds close on successful comments without submit.md and retain submit.md compatibility', () => {
  const app = dashboard()
  app.context.session = { flow: 'review', stage: 'verify', round: 1 }
  assert.equal(app.run('openRound(session, [], parseRuns(\'{"stop":"comment","round":1,"outcome":"done"}\'))'), 2)
  assert.equal(app.run('openRound(session, [], parseRuns(\'{"stop":"comment","round":1,"outcome":"failed"}\'))'), 1)
  assert.equal(app.run('openRound(session, ["round-1/submit.md"], [])'), 2)
})

// Returns each node of `expression` as `{kind}{round}:{state}`, space separated.
function nodeLine(app, expression) {
  return plain(app.run(expression)).map((node) => `${node.kind}${node.round}:${node.state}`).join(' ')
}

test('a vibe session without rounds keeps its short line', () => {
  const app = dashboard()
  app.context.session = { flow: 'vibe', stage: 'done', round: 0 }
  assert.equal(nodeLine(app, 'buildNodes(session, ["tasks.md"], [])'), 'request0:done implement0:done done0:done')
})

test('a vibe session with a review round shows the round and its fixes', () => {
  const app = dashboard()
  app.context.session = { flow: 'vibe', stage: 'triage', round: 1 }
  assert.equal(
    nodeLine(app, 'buildNodes(session, ["tasks.md", "round-1/report.md"], [])'),
    'request0:done implement1:done review1:done triage1:current done0:pending',
  )

  app.context.session = { flow: 'vibe', stage: 'implement', round: 1, lastRound: true }
  assert.equal(
    nodeLine(app, 'buildNodes(session, ["tasks.md", "round-1/report.md", "round-1/triage.md"], [], { 1: "last round" })'),
    'request0:done implement1:done review1:done triage1:done implement0:current done0:pending',
  )
  assert.equal(app.run('defaultFile(session, ["tasks.md"], 1)'), 'tasks.md')
  assert.equal(app.run('sessionProblem(session)'), null)
})

test('a vibe session started from the branch starts its first round at Review', () => {
  const app = dashboard()
  app.context.session = { flow: 'vibe', origin: 'branch', stage: 'verify', round: 1 }
  assert.equal(nodeLine(app, 'buildNodes(session, ["tasks.md"], [])'), 'request0:done review1:current triage1:pending done0:pending')
  assert.equal(app.run('sessionProblem(session)'), null)

  app.context.session = { flow: 'vibe', origin: 'branch', stage: 'triage', round: 1 }
  assert.equal(app.run('sessionProblem(session)'), null)

  app.context.session = { flow: 'vibe', origin: 'branch', stage: 'implement', round: 1 }
  assert.equal(
    nodeLine(app, 'buildNodes(session, ["tasks.md", "round-1/report.md", "round-1/triage.md"], [], { 1: "next round" })'),
    'request0:done review1:done triage1:done implement2:current review2:pending triage2:pending done0:pending',
  )

  app.context.session = { flow: 'vibe', origin: 'branch', stage: 'verify', round: 2 }
  assert.equal(
    nodeLine(app, 'buildNodes(session, ["tasks.md", "round-1/report.md", "round-1/triage.md"], [], { 1: "next round" })'),
    'request0:done review1:done triage1:done implement2:done review2:current triage2:pending done0:pending',
  )
})

test('a vibe session started from the branch keeps no Implement 1 when blocked or on its last round', () => {
  const app = dashboard()
  app.context.session = { flow: 'vibe', origin: 'branch', stage: 'blocked', round: 1, blocked: { stage: 'verify', reason: 'no report' } }
  assert.equal(nodeLine(app, 'buildNodes(session, ["tasks.md"], [])'), 'request0:done review1:blocked triage1:pending done0:pending')

  app.context.session = { flow: 'vibe', origin: 'branch', stage: 'implement', round: 1, lastRound: true }
  assert.equal(
    nodeLine(app, 'buildNodes(session, ["tasks.md", "round-1/report.md", "round-1/triage.md"], [], { 1: "last round" })'),
    'request0:done review1:done triage1:done implement0:current done0:pending',
  )
})

test('a vibe session started from the branch shows its request before its first round', () => {
  const app = dashboard()
  app.context.session = { flow: 'vibe', origin: 'branch', stage: 'done', round: 0 }
  assert.equal(nodeLine(app, 'buildNodes(session, ["tasks.md"], [])'), 'request0:done done0:done')
  assert.equal(app.run('defaultFile(session, ["request.md", "tasks.md"], 0)'), 'request.md')
})

test('origin changes only a vibe session', () => {
  const app = dashboard()
  app.context.session = { flow: 'build', origin: 'branch', stage: 'verify', round: 1 }
  const build = nodeLine(app, 'buildNodes(session, ["tasks.md"], [])')
  app.context.session = { flow: 'build', stage: 'verify', round: 1 }
  assert.equal(build, nodeLine(app, 'buildNodes(session, ["tasks.md"], [])'))

  app.context.session = { flow: 'vibe', origin: 'other', stage: 'verify', round: 1 }
  assert.equal(nodeLine(app, 'buildNodes(session, ["tasks.md"], [])'), 'request0:done implement1:done review1:current triage1:pending done0:pending')
})

test('a review session that fixes a round shows Triage and Implement instead of Comment', () => {
  const app = dashboard()
  app.context.session = { flow: 'review', stage: 'triage', round: 1 }
  assert.equal(
    nodeLine(app, 'buildNodes(session, ["round-1/report.md"], [])'),
    'request0:done review1:done report1:done triage1:current implement1:pending done0:pending',
  )
  assert.equal(app.run('defaultFile(session, ["round-1/report.md"], 1)'), 'round-1/report.md')

  app.context.session = { flow: 'review', stage: 'implement', round: 1 }
  assert.equal(
    nodeLine(app, 'buildNodes(session, ["round-1/report.md", "round-1/triage.md", "tasks.md"], [])'),
    'request0:done review1:done report1:done triage1:done implement1:current done0:pending',
  )
  assert.equal(app.run('sessionProblem(session)'), null)

  app.context.session = { flow: 'review', stage: 'verify', round: 1 }
  assert.equal(
    nodeLine(app, 'buildNodes(session, ["round-1/report.md", "round-1/triage.md"], [])'),
    'request0:done review1:done report1:done triage1:done implement1:done review2:current report2:pending comment2:pending done0:pending',
  )
})

test('finalize skips the following Implement while the next-round outcome retains it', () => {
  const app = dashboard()
  app.context.session = { ...session, stage: 'verify', round: 1 }
  assert.equal(app.run('buildNodes(session, ["round-1/triage.md"], [], { 1: "finalize" }).some((node) => node.kind === "implement" && node.round === 2)'), false)
  assert.equal(app.run('buildNodes(session, ["round-1/triage.md"], [], { 1: "next round" }).some((node) => node.kind === "implement" && node.round === 2)'), true)
})

test('rendering a session reads each round triage outcome and skips Implement after finalize', async () => {
  const pages = {
    [filesUrl]: JSON.stringify({ files: ['round-1/triage.md'] }),
    [`${session.dir}round-1/triage.md`]: '# Triage: round 1\n\n- F1: dismiss → D1\n\noutcome: finalize\n',
  }
  const app = dashboard({ fetcher: (url) => response(pages[url] ?? '', Object.hasOwn(pages, url)) })
  app.context.session = { ...session, stage: 'verify', round: 1 }
  await app.run('renderWorktreePage("", session, null)')

  const nodes = app.run('sessionView.nodes')
  assert.equal(nodes.some((node) => node.kind === 'implement' && node.round === 2), false, 'Implement shown after finalize')
  assert.equal(nodes.find((node) => node.kind === 'review' && node.round === 2)?.state, 'current')
  assert.ok(app.calls.includes(`${session.dir}round-1/triage.md`), 'triage outcome was not fetched')
})

test('parallel Review time spans all runs and falls back to durations when any timestamp is missing or invalid', () => {
  const app = dashboard()
  app.context.entries = [
    { stop: 'review', round: 1, started: '2026-10-22T10:00:00Z', ended: '2026-10-22T10:05:00Z', durationMs: null },
    { stop: 'review', round: 1, started: '2026-10-22T10:01:00Z', ended: '2026-10-22T10:09:00Z', durationMs: 480000 },
    { stop: 'report', round: 1, started: '2026-10-22T10:09:00Z', ended: '2026-10-22T10:09:45Z', durationMs: 45000 },
  ]
  const review = () => app.run('reviewNode(1, [], parseRuns(entries.map(JSON.stringify).join("\\n")), ["review", "report"])')
  assert.equal(review().durationMs, 585000)
  assert.match(app.run('nodeCardHtml(reviewNode(1, [], parseRuns(entries.map(JSON.stringify).join("\\n")), ["review", "report"]), null, false)'), /9m 45s/)
  for (const started of [null, 'invalid']) {
    app.context.entries[1].started = started
    assert.equal(review().durationMs, 825000)
  }
})

test('loads sessions from the api in one call', async () => {
  const entries = [
    { org: 'a', repo: 'a b%c', branch: 'fix', session: 's1', category: 'walk', data: { repo: 'other', id: 'other', stage: 'implement' } },
    { org: 'b', repo: 'repo', branch: 'main', session: 's2', category: 'session', data: { stage: 'spec' } },
  ]
  const app = dashboard({ fetcher: (url) => (url === 'api/sessions' ? sessionsReply(entries) : filesReply([])) })
  const { sessions, problems } = plain(await app.run('loadSessions()'))

  assert.deepEqual(app.calls, ['api/sessions'])
  assert.deepEqual(problems, [])
  assert.deepEqual(
    sessions.map(({ org, repo, branch, id, category, dir, stage }) => ({ org, repo, branch, id, category, dir, stage })),
    [
      { org: 'a', repo: 'a b%c', branch: 'fix', id: 's1', category: 'walk', dir: 'api/file/a/a b%c/fix/s1/', stage: 'implement' },
      { org: 'b', repo: 'repo', branch: 'main', id: 's2', category: 'session', dir: 'api/file/b/repo/main/s2/', stage: 'spec' },
    ],
  )

  app.context.loaded = sessions
  await app.run('loadRuns(loaded[0].dir, ["runs.jsonl"])')
  await app.run('listFiles(loaded[0])')
  assert.deepEqual(app.calls.slice(1), ['api/file/a/a%20b%25c/fix/s1/runs.jsonl', 'api/files/a/a%20b%25c/fix/s1'])
})

test('loads the committable flag of each session', async () => {
  const entries = [
    { org: 'a', repo: 'repo', branch: 'main', session: 's1', category: 'session', data: { stage: 'spec' }, committable: true },
    { org: 'a', repo: 'repo', branch: 'main', session: 's2', category: 'session', data: { stage: 'spec', committable: true }, committable: false },
    { org: 'a', repo: 'repo', branch: 'main', session: 's3', category: 'session', data: { stage: 'spec' } },
  ]
  const app = dashboard({ fetcher: () => sessionsReply(entries) })
  const { sessions } = plain(await app.run('loadSessions()'))

  assert.deepEqual(sessions.map((s) => s.committable), [true, false, false])
})

test('lists a broken session as a problem', async () => {
  const entries = [
    { org: 'a', repo: 'repo', branch: 'main', session: 'broken', category: 'session', error: 'expected value at line 1 column 1' },
    { org: 'a', repo: 'repo', branch: 'main', session: 'fine', category: 'session', data: { flow: 'build', stage: 'spec' } },
    { org: 'b', repo: 'repo', branch: 'main', session: 'odd', category: 'session', data: { flow: 'build', stage: 'nope' } },
  ]
  const app = dashboard({ fetcher: () => sessionsReply(entries) })
  const { sessions, problems } = plain(await app.run('loadSessions()'))

  assert.deepEqual(sessions.map((s) => s.id), ['fine', 'odd'])
  assert.deepEqual(problems, ['a/repo/main/broken: expected value at line 1 column 1'])

  await app.run('poll()')
  const shown = app.elements.get('problems').innerHTML
  assert.ok(shown.includes('<div>a/repo/main/broken: expected value at line 1 column 1</div>'), shown)
  assert.ok(shown.includes('<div>b/repo/main/odd: unknown stage &#34;nope&#34;</div>'), shown)
  assert.equal(app.elements.get('status').textContent, '2 sessions')
})

test('missing xterm files are listed as problems', () => {
  const missing = Array.from(dashboard().run('missingScripts()'))
  assert.ok(missing.includes('xterm.js not loaded'), missing.join(', '))
  assert.ok(missing.includes('addon-fit.js not loaded'), missing.join(', '))
})

test('missing highlight files are listed as problems', () => {
  const missing = Array.from(dashboard().run('missingScripts()'))
  assert.ok(missing.includes('highlight.min.js not loaded'), missing.join(', '))
  assert.ok(missing.includes('diff2html-ui-base.min.js not loaded'), missing.join(', '))
})

test('parses fence info strings', () => {
  const app = dashboard()
  assert.deepEqual(plain(app.run("parseInfo('rust path=a/b.rs lines=2-9')")), { lang: 'rust', path: 'a/b.rs', lines: '2-9' })
  assert.deepEqual(plain(app.run("parseInfo('diff')")), { lang: 'diff', path: null, lines: null })
  assert.deepEqual(plain(app.run("parseInfo('')")), { lang: '', path: null, lines: null })
})

const markedScript = readFileSync(`${__dirname}/marked.min.js`, 'utf8')
const highlightScript = readFileSync(`${__dirname}/highlight.min.js`, 'utf8')
const highlightScalaScript = readFileSync(`${__dirname}/highlight-scala.min.js`, 'utf8')

// Returns a dashboard with the real marked and highlight.js, a DOMPurify stub that returns its input, and empty stubs for the other page scripts.
function markdownDashboard(options) {
  const app = dashboard(options)
  app.run(markedScript)
  app.run(highlightScript)
  app.run(highlightScalaScript)
  Object.assign(app.context, {
    DOMPurify: { sanitize: (html) => html },
    Diff2HtmlUI: class {},
    Terminal: class {},
    FitAddon: {},
  })
  return app
}

// Returns the `file-ref` link around `text` that opens `file` at `line`.
function fileRef(file, line, text) {
  const lineAttr = line === undefined ? '' : ` data-line="${line}"`
  return `<a class="file-ref" href="#" data-file="${file}"${lineAttr} title="Open in Zed (⌘-click: IntelliJ)">${text}</a>`
}

function citations(app, text) {
  app.context.text = text
  return app.run('citationHtml(text)')
}

function reportHtml(app, text) {
  app.context.text = text
  return app.run("fileHtml('report.md', text)")
}

const diffText = [
  'diff --git a/f.txt b/f.txt',
  'index 1111111..2222222 100644',
  '--- a/f.txt',
  '+++ b/f.txt',
  '@@ -1 +1 @@',
  '-old',
  '+new',
].join('\n')
const diffFence = `## Step 1\n\n\`\`\`diff\n${diffText}\n\`\`\`\n`

test('a diff fence becomes a diff block with a toggle', () => {
  const app = markdownDashboard()
  app.context.text = diffFence
  const html = app.run("fileHtml('steps/01.md', text)")

  assert.ok(html.includes('<div class="diff" data-diff="0"><div class="diff-bar">'), html)
  assert.ok(html.includes('<button type="button" data-layout="line-by-line" aria-pressed="true">Unified</button>'), html)
  assert.ok(html.includes('<button type="button" data-layout="side-by-side" aria-pressed="false">Split</button>'), html)
  assert.ok(html.includes('</div><div class="diff-body"></div></div>'), html)
  assert.deepEqual(Array.from(app.run('pendingDiffs')), [diffText])
})

test('a tagged code fence shows its path and lines', () => {
  const app = markdownDashboard()
  app.context.text = '```rust path=a/b.rs lines=2-9\nfn main() {}\n```\n'
  const html = app.run("fileHtml('steps/01.md', text)")

  const head = `<div class="code-path">${fileRef('a/b.rs', 2, 'a/b.rs:2-9')}</div>`
  assert.ok(html.includes(`<div class="code">${head}<pre><code class="hljs"><span class="hljs-keyword">fn</span>`), html)
})

test('a code fence in a known language shows highlight.js colours', () => {
  const app = markdownDashboard()
  app.context.text = "```javascript\nconst a = '<b>'\n```\n"
  const html = app.run("fileHtml('steps/01.md', text)")

  const code = '<span class="hljs-keyword">const</span> a = <span class="hljs-string">&#x27;&lt;b&gt;&#x27;</span>'
  assert.ok(html.includes(`<div class="code"><pre><code class="hljs">${code}</code></pre></div>`), html)
})

test('a code fence in an unknown language shows its text escaped', () => {
  const app = markdownDashboard()
  app.context.text = '```nope\n<b>\n```\n'
  const html = app.run("fileHtml('steps/01.md', text)")

  assert.ok(html.includes('<div class="code"><pre><code class="hljs">&#60;b&#62;'), html)
})

test('citations with a folder link with any extension', () => {
  const app = markdownDashboard()
  const path = 'app/core/src/server/open.rs'

  assert.equal(citations(app, `see ${path}:30 here`), `see ${fileRef(path, 30, `${path}:30`)} here`)
  assert.equal(citations(app, 'a/foo.unknownext'), fileRef('a/foo.unknownext', undefined, 'a/foo.unknownext'))
  assert.equal(citations(app, '/abs/a.rs'), fileRef('/abs/a.rs', undefined, '/abs/a.rs'))

  const html = reportHtml(app, `see ${path}:30 &amp; more\n`)
  assert.ok(html.includes(`<p>see ${fileRef(path, 30, `${path}:30`)} &amp; more</p>`), html)

  const list = reportHtml(app, `- see ${path}:30\n`)
  assert.ok(list.includes(`<li>see ${fileRef(path, 30, `${path}:30`)}</li>`), list)
})

test('loose list items link each citation once', () => {
  const app = markdownDashboard()
  const html = reportHtml(app, '- see a/b.rs:3\n\n- see c/d.rs\n')

  assert.equal(html.split('class="file-ref"').length - 1, 2, html)
  assert.ok(html.includes(`<p>see ${fileRef('a/b.rs', 3, 'a/b.rs:3')}</p>`), html)
  assert.ok(html.includes(`<p>see ${fileRef('c/d.rs', undefined, 'c/d.rs')}</p>`), html)
})

test('bare names link only with a known extension', () => {
  const app = dashboard()

  assert.equal(citations(app, 'FooBarController.scala'), fileRef('FooBarController.scala', undefined, 'FooBarController.scala'))
  assert.equal(citations(app, 'dashboard.html:5624'), fileRef('dashboard.html', 5624, 'dashboard.html:5624'))

  for (const text of ['github.com', 'e.g.', 'v0.1.3', '1.5', 'foo.unknownext', 'git@github.com:o/r', 'see github.com, e.g. v0.1.3 or 1.5']) {
    assert.equal(citations(app, text), text)
  }
})

test('line suffixes keep the first line', () => {
  const app = dashboard()

  assert.equal(citations(app, 'a/b.rs:120:5'), fileRef('a/b.rs', 120, 'a/b.rs:120:5'))
  assert.equal(citations(app, 'a/b.rs:120-140'), fileRef('a/b.rs', 120, 'a/b.rs:120-140'))
  assert.equal(citations(app, 'a/b.rs:120 (120-140) next'), `${fileRef('a/b.rs', 120, 'a/b.rs:120 (120-140)')} next`)
  assert.equal(citations(app, 'a/b.rs: next'), `${fileRef('a/b.rs', undefined, 'a/b.rs')}: next`)
})

test('surrounding punctuation stays outside the link', () => {
  const app = dashboard()

  assert.equal(citations(app, '(app/x.rs:3),'), `(${fileRef('app/x.rs', 3, 'app/x.rs:3')}),`)
  assert.equal(citations(app, '`a/b.rs:3`.'), `\`${fileRef('a/b.rs', 3, 'a/b.rs:3')}\`.`)
  assert.equal(citations(app, 'see a/b.rs.'), `see ${fileRef('a/b.rs', undefined, 'a/b.rs')}.`)
  assert.equal(citations(app, '"<a/b.rs>"'), `&#34;&#60;${fileRef('a/b.rs', undefined, 'a/b.rs')}&#62;&#34;`)
})

test('home paths do not link', () => {
  const app = dashboard()

  for (const text of ['~/.claude/CLAUDE.md', 'see ~/a/b.rs:3 here', '~/notes.md']) {
    assert.equal(citations(app, text), text)
  }
})

test('variable paths do not link', () => {
  const app = dashboard()

  for (const text of ['$TMPDIR/out.txt', 'see $HOME/a/b.rs:3 here', '$FILE.md']) {
    assert.equal(citations(app, text), text)
  }
})

test('method calls do not link', () => {
  const app = markdownDashboard()

  for (const text of ['res.json()', 'self.state.lock()', 'see res.json() here']) {
    assert.equal(citations(app, text), text)
  }

  const html = reportHtml(app, 'Call `res.json()` and `self.state.lock()` now.\n')
  assert.ok(!html.includes('file-ref'), html)
  assert.ok(html.includes('<code>res.json()</code>'), html)
  assert.ok(html.includes('<code>self.state.lock()</code>'), html)
})

test('inline code citations link', () => {
  const app = markdownDashboard()
  const html = reportHtml(app, 'Open `FooBar.java:12` now.\n')

  assert.ok(html.includes(`<p>Open <code>${fileRef('FooBar.java', 12, 'FooBar.java:12')}</code> now.</p>`), html)
})

test('urls and link text do not link', () => {
  const app = markdownDashboard()
  const url = 'https://github.com/o/r/blob/main/a/b.rs'

  assert.equal(citations(app, url), url)

  const html = reportHtml(app, `See ${url}, [a/b.rs](https://x), [\`c/d.rs\`](https://y) and \`${url}\`.\n`)
  assert.ok(!html.includes('file-ref'), html)
  assert.ok(html.includes(`<a href="${url}">${url}</a>`), html)
  assert.ok(html.includes('<a href="https://x">a/b.rs</a>'), html)
  assert.ok(html.includes('<a href="https://y"><code>c/d.rs</code></a>'), html)
})

test('fenced code bodies do not link', () => {
  const app = markdownDashboard()
  const html = reportHtml(app, '```rust\n// a/b.rs:3\nfn main() {}\n```\n')

  assert.ok(!html.includes('file-ref'), html)
  assert.ok(html.includes('a/b.rs:3'), html)
})

test('code block path header links its first line', () => {
  const app = markdownDashboard()
  const html = reportHtml(app, '```rust path=app/x.rs lines=10-20\nfn main() {}\n```\n')

  assert.ok(html.includes(`<div class="code-path">${fileRef('app/x.rs', 10, 'app/x.rs:10-20')}</div>`), html)
})

const excerptSource = readFileSync(`${__dirname}/../../mcp/src/excerpt.rs`, 'utf8')

// Returns the language names that `language` in `app/mcp/src/excerpt.rs` returns.
function excerptLanguages() {
  const start = excerptSource.indexOf('pub fn language(')
  const end = excerptSource.indexOf('\n}\n', start)
  return [...excerptSource.slice(start, end).matchAll(/=> "([^"]+)"/g)].map((match) => match[1])
}

test('every language an excerpt names resolves in highlight.js', () => {
  const app = markdownDashboard()
  const languages = excerptLanguages()

  assert.ok(languages.includes('scala'), languages.join(', '))
  assert.deepEqual(languages.filter((language) => !app.context.hljs.getLanguage(language)), [])
})

const diff2htmlScript = readFileSync(`${__dirname}/diff2html-ui-base.min.js`, 'utf8')

// Returns the HTML that `drawDiff` draws for `text` through the vendored diff2html.
function diff2htmlHtml(app, text) {
  const body = { innerHTML: '', querySelector: () => null, querySelectorAll: () => [] }
  app.context.block = { diffText: text, querySelector: () => body }
  app.run("drawDiff(block, 'line-by-line')")
  return body.innerHTML
}

test('a diff fence without file headers shows as diff code', () => {
  const app = markdownDashboard()
  app.run(diff2htmlScript)
  const languages = []
  app.context.hljs.highlight = (text, { language }) => {
    languages.push(language)
    return { value: text }
  }
  const hunk = '@@ -1 +1 @@\n-old\n+new'
  assert.ok(!diff2htmlHtml(app, hunk).includes('d2h-file-wrapper'))

  app.context.text = `\`\`\`diff\n${hunk}\n\`\`\`\n`
  const html = app.run("fileHtml('steps/01.md', text)")

  assert.ok(html.includes(`<div class="code"><pre><code class="hljs">${hunk}`), html)
  assert.ok(!html.includes('class="diff"'), html)
  assert.deepEqual(Array.from(app.run('pendingDiffs')), [])
  assert.deepEqual(languages, ['diff'])
})

test('a diff fence with file headers draws a file through diff2html', () => {
  const app = markdownDashboard()
  app.run(diff2htmlScript)
  const unified = ['--- a/f.txt', '+++ b/f.txt', '@@ -1 +1 @@', '-old', '+new'].join('\n')

  for (const text of [diffText, unified]) {
    app.context.text = `\`\`\`diff\n${text}\n\`\`\`\n`
    const html = app.run("fileHtml('steps/01.md', text)")

    assert.ok(html.includes('<div class="diff" data-diff="0">'), html)
    assert.deepEqual(Array.from(app.run('pendingDiffs')), [text])
    assert.ok(diff2htmlHtml(app, text).includes('d2h-file-wrapper'), text)
  }
})

test('parses routes with the org', () => {
  const app = dashboard()
  assert.deepEqual(
    plain(app.run('parseRoute("#/org/a%20b%25c/fix/s1")')),
    { kind: 'session', org: 'org', repo: 'a b%c', branch: 'fix', id: 's1', path: null },
  )
  assert.deepEqual(
    plain(app.run('parseRoute("#/org/repo/main/s1/round-1/report.md")')),
    { kind: 'session', org: 'org', repo: 'repo', branch: 'main', id: 's1', path: 'round-1/report.md' },
  )

  app.context.session = { org: 'org', repo: 'a b%c', branch: 'fix', id: 's1' }
  assert.equal(app.run('sessionHref(session)'), '#/org/a%20b%25c/fix/s1')
  assert.equal(app.run('fileHref(session, "round-1/report.md")'), '#/org/a%20b%25c/fix/s1/round-1/report.md')
  assert.equal(app.run('sessionHref(parseRoute(sessionHref(session)))'), '#/org/a%20b%25c/fix/s1')
})

test('parses the new routes', () => {
  const app = dashboard()
  const route = (hash) => plain(app.run(`parseRoute(${JSON.stringify(hash)})`))

  assert.deepEqual(route(''), { kind: 'dashboard' })
  assert.deepEqual(route('#/'), { kind: 'dashboard' })
  assert.deepEqual(route('#/worktree/%2Fa%2Fb%20c'), { kind: 'worktree', path: '/a/b c' })
  assert.deepEqual(route("#/prs/%2Fs%2Fo%2Fr%2Fwork%20tree's"), { kind: 'prs', path: "/s/o/r/work tree's" })
  assert.deepEqual(route('#/o/r/b/id/spec.md'), { kind: 'session', org: 'o', repo: 'r', branch: 'b', id: 'id', path: 'spec.md' })

  assert.equal(app.run(`prsHash(${JSON.stringify("/s/o/r/work tree's")})`), "#/prs/%2Fs%2Fo%2Fr%2Fwork%20tree's")

  const inApp = dashboard({ tauri: { core: { invoke: async () => {} } } })
  for (const hash of ['', '#/']) assert.deepEqual(plain(inApp.run(`parseRoute(${JSON.stringify(hash)})`)), { kind: 'dashboard' }, hash)
})

test('a worktree route keeps a path with a space and a quote', () => {
  const app = dashboard()
  app.context.path = "/s/o/r/work tree's"

  assert.equal(app.run('worktreeHash(path)'), "#/worktree/%2Fs%2Fo%2Fr%2Fwork%20tree's")
  assert.deepEqual(plain(app.run('parseRoute(worktreeHash(path))')), { kind: 'worktree', path: "/s/o/r/work tree's" })
})

// Returns `html` with its `&#N;` entities decoded.
const unescapeHtml = (html) => html.replace(/&#(\d+);/g, (_, code) => String.fromCharCode(code))

// Returns the text of `html`, without its tags, with its entities decoded and its spaces collapsed.
const textOf = (html) => unescapeHtml(html.replace(/<[^>]*>/g, ' ')).replace(/\s+/g, ' ').trim()

const pageText = (app) => textOf(app.elements.get('page').innerHTML)

// Returns the entry of `session` in the `api/sessions` reply.
const sessionEntry = ({ org, repo, branch, id, dir, ...data }) => ({ org, repo, branch, session: id, category: 'session', data })

// Returns a dashboard on `hash` after one poll of an api that lists `sessions` and answers `api/repos` with `repos`.
async function reposApp(repos, sessions = [], hash = '#/') {
  const app = dashboard({
    fetcher: (url) => {
      if (url === 'api/repos') return response(JSON.stringify(repos))
      if (url === 'api/sessions') return sessionsReply(sessions.map(sessionEntry))
      return response('', false, { status: 404 })
    },
  })
  app.context.location.hash = hash
  await app.run('poll()')
  return app
}

// Returns the text of each line of the problems strip, without the lines of missing page scripts.
function problemLines(app) {
  const missing = Array.from(app.run('missingScripts()'))
  return [...app.elements.get('problems').innerHTML.matchAll(/<div>([\s\S]*?)<\/div>/g)]
    .map((match) => textOf(match[1]))
    .filter((line) => !missing.includes(line))
}

test('the problems strip shows the repos config error', async () => {
  const app = await reposApp({ error: 'bad <b>', repos: [] })

  assert.deepEqual(problemLines(app), ['bad <b>'])
  assert.doesNotMatch(app.elements.get('problems').innerHTML, /<b>/)
})

test('the problems strip explains an empty repos list', async () => {
  const app = await reposApp({ error: null, repos: [] })

  assert.deepEqual(problemLines(app), ['Add repos, an object keyed by org/repo, to ~/.jam-factory/config.json'])
})

test('the problems strip lists each checkout that fails to load', async () => {
  const broken = { org: 'o', repo: 'r', path: '/s/o/r/main', branch: null, error: 'not a git repository', worktrees: [] }
  const fine = { org: 'acme', repo: 'foo', path: '/s/acme/foo/main', branch: 'main', error: null, worktrees: [] }
  const app = await reposApp({ error: null, repos: [broken, fine] })

  assert.deepEqual(problemLines(app), ['o/r (o/r/main): not a git repository'])
})

test('the problems strip shows a failed repos fetch and the sessions stay', async () => {
  const app = dashboard({
    fetcher: (url) => (url === 'api/sessions' ? sessionsReply([sessionEntry(session)]) : response('', false, { status: 500 })),
  })
  app.context.location.hash = '#/'
  await app.run('poll()')

  assert.deepEqual(problemLines(app), ['500 api/repos'])
  assert.equal(app.elements.get('status').textContent, '1 sessions')
})

test('the problems strip shows no repos line for a loaded list', async () => {
  const app = await reposApp(selectRepos)

  assert.deepEqual(problemLines(app), [])
})

test('the problems strip lists the repos lines after the session lines', async () => {
  const entries = [{ org: 'a', repo: 'repo', branch: 'main', session: 'broken', category: 'session', error: 'bad json' }]
  const app = dashboard({
    fetcher: (url) => (url === 'api/sessions' ? sessionsReply(entries) : response(JSON.stringify({ error: 'bad', repos: [] }))),
  })
  app.context.location.hash = '#/'
  await app.run('poll()')

  assert.deepEqual(problemLines(app), ['a/repo/main/broken: bad json', 'bad'])
})

test('sessions match a worktree with or without a trailing slash', () => {
  const app = dashboard()
  const at = (id, worktree) => ({ ...session, id, dir: `api/file/org/repo/main/${id}/`, worktree })
  app.context.sessions = [at('a', '/w/main'), at('b', '/w/main/'), at('c', '/w/main2'), at('d', undefined), at('e', '/w')]
  app.run('state.sessions = sessions')
  const ids = (path) => Array.from(app.run(`sessionsOf(${JSON.stringify(path)})`), (s) => s.id)

  assert.deepEqual(ids('/w/main'), ['a', 'b'])
  assert.deepEqual(ids('/w/main/'), ['a', 'b'])
  assert.deepEqual(ids('/w'), ['e'])
  assert.equal(app.run('sameWorktree("/a//", "/a")'), false)
})

test('the header has no tabs and the title links to the dashboard', () => {
  const header = html.slice(html.indexOf('<header id="board-header">'), html.indexOf('</header>'))

  assert.match(header, /<h1><a href="#\/">Jam Board<\/a><\/h1>\s*<span id="alert"><\/span>/)
  assert.doesNotMatch(header, /class="tabs?"|#\/sessions|#\/terminals/)
})

test('archive and open post to the api routes with the org', async () => {
  const posts = []
  const app = dashboard({
    hash: prsHashOf(fooMain),
    fetcher: (url, options) => {
      if (options?.method === 'POST') posts.push(url)
      return url === 'api/sessions' ? sessionsReply([]) : response('')
    },
  })
  app.context.messages = []
  app.context.session = { ...session, org: 'my org', repo: 'a b%c', id: 's1' }
  app.run('ask = async (message) => { messages.push(message); return true }')

  await app.run('archiveSession(session)')
  await app.run('openTool(session, "zed")')
  await new Promise(setImmediate)
  assert.deepEqual(posts, ['api/archive/my%20org/a%20b%25c/main/s1', 'api/open/zed/my%20org/a%20b%25c/main/s1'])
  assert.match(app.context.messages[0], /^Archive my org\/a b%c\/main\/s1\?/)
  assert.equal(app.context.location.hash, '#/')

  const failing = dashboard({ fetcher: () => response('zed is missing', false) })
  failing.context.messages = []
  failing.context.session = app.context.session
  failing.run('tell = async (message) => { messages.push(message) }')
  await failing.run('openTool(session, "zed")')
  assert.deepEqual(failing.context.messages, ['Could not open my org/a b%c/main/s1 in Zed: zed is missing'])
})

// Returns a dashboard on a PRs page that holds `session` with the `committable` flag and answers each POST with `reply`, and the POST URLs.
function archiveApp(committable, reply = () => response('', true, { status: 204 })) {
  const posts = []
  const app = dashboard({
    hash: prsHashOf(fooMain),
    fetcher: (url, options) => {
      if (options?.method !== 'POST') return url === 'api/sessions' ? sessionsReply([]) : response('')

      posts.push(url)
      return reply(url)
    },
  })
  app.context.messages = []
  app.context.session = { ...session, id: 's1', committable }
  app.run('tell = async (message) => { messages.push(message) }')
  return { app, posts }
}

test('archive of a committable session offers three choices', async () => {
  const { app, posts } = archiveApp(true)
  const element = (id) => app.elements.get(id)

  const archived = app.run('archiveSession(session)')
  assert.equal(element('modal').open, true)
  assert.match(element('modal-text').textContent, /^Archive org\/repo\/main\/s1\?/)
  assert.match(html, /<button value="commit" id="modal-commit" hidden>Commit and archive<\/button>/)
  assert.equal(element('modal-commit').hidden, false)
  assert.equal(element('modal-ok').textContent, 'Archive only')
  assert.equal(element('modal-cancel').hidden, false)

  closeModal(app, 'cancel')
  await archived
  assert.equal(element('modal-commit').hidden, true)
  assert.equal(element('modal-ok').textContent, 'OK')
  assert.deepEqual(posts, [])
  assert.equal(app.context.location.hash, prsHashOf(fooMain))
})

test('Commit and archive posts to the commit route', async () => {
  const { app, posts } = archiveApp(true)

  const archived = app.run('archiveSession(session)')
  closeModal(app, 'commit')
  await archived
  assert.deepEqual(posts, ['api/archive/org/repo/main/s1/commit'])
  assert.deepEqual(app.context.messages, [])
  assert.equal(app.context.location.hash, '#/')
})

test('Archive only posts to the archive route', async () => {
  const { app, posts } = archiveApp(true)

  const archived = app.run('archiveSession(session)')
  closeModal(app, 'ok')
  await archived
  assert.deepEqual(posts, ['api/archive/org/repo/main/s1'])
  assert.deepEqual(app.context.messages, [])
  assert.equal(app.context.location.hash, '#/')
})

test('a failed commit shows the server reason', async () => {
  const { app, posts } = archiveApp(true, () => response('boom', false, { status: 500 }))

  const archived = app.run('archiveSession(session)')
  closeModal(app, 'commit')
  await archived
  assert.deepEqual(posts, ['api/archive/org/repo/main/s1/commit'])
  assert.deepEqual(app.context.messages, ['Could not commit and archive org/repo/main/s1: boom'])
  assert.equal(app.context.location.hash, prsHashOf(fooMain))
})

test('archive of any other session keeps the confirm dialog', async () => {
  const { app, posts } = archiveApp(false)
  const element = (id) => app.elements.get(id)

  const archived = app.run('archiveSession(session)')
  assert.equal(element('modal').open, true)
  assert.equal(element('modal-text').textContent, 'Archive org/repo/main/s1? The dashboard will no longer list it.')
  assert.equal(element('modal-commit').hidden, true)
  assert.equal(element('modal-ok').textContent, 'OK')
  assert.equal(element('modal-cancel').hidden, false)

  closeModal(app, 'ok')
  await archived
  assert.deepEqual(posts, ['api/archive/org/repo/main/s1'])
})

test('the archive action draws an archive box', () => {
  const app = dashboard()
  const icon = app.run("STRIP_ACTIONS.find((entry) => entry.action === 'archive').icon")
  assert.equal(icon, '<rect x="2" y="2.5" width="12" height="3" rx=".5"/><path d="M3 5.5v8h10v-8M6.5 8h3"/>')
})

// Dispatches a keydown for `key` with `modifiers` on `target` and returns true when the page took it.
function press(app, key, modifiers = {}, target = { closest: () => null }) {
  let prevented = false
  app.context.document.dispatch('keydown', {
    key,
    metaKey: false,
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    ...modifiers,
    target,
    preventDefault: () => { prevented = true },
  })
  return prevented
}

// Runs the Go menu item `id` of the app, with `url` as the URL of the shown GitHub view, and returns the answer of the page.
function menu(app, id, url = null) {
  return app.run(`onMenuShortcut(${JSON.stringify(id)}, ${JSON.stringify(url)})`)
}

test('l, Escape and Cmd+[ return from a worktree page to the home page', () => {
  for (const [key, modifiers] of [['l'], ['Escape'], ['[', { metaKey: true }]]) {
    const app = dashboard()
    app.context.location.hash = '#/worktree/%2Fa'

    assert.ok(press(app, key, modifiers), `${key} is taken`)
    assert.equal(app.context.location.hash, '#/')
  }
})

test('other modified keys, an open dialog and the home page ignore the back keys', () => {
  const app = dashboard()
  app.context.session = session
  app.run('state.sessions = [session]')
  const href = app.run('sessionHref(session)')
  app.context.location.hash = href

  for (const modifiers of [{ ctrlKey: true }, { metaKey: true, altKey: true }, { metaKey: true, shiftKey: true }]) {
    assert.equal(press(app, '[', modifiers), false)
  }
  assert.equal(press(app, 'l', { metaKey: true }), false)
  assert.equal(app.context.location.hash, href)

  app.elements.get('modal').open = true
  assert.equal(press(app, 'Escape'), false)
  assert.equal(app.context.location.hash, href)

  app.elements.get('modal').open = false
  app.context.location.hash = '#/'
  assert.equal(press(app, 'Escape'), false)
  assert.equal(press(app, '[', { metaKey: true }), false)

  const inApp = dashboard({ tauri: { core: { invoke: async () => {} } } })
  inApp.context.location.hash = '#/'
  assert.equal(press(inApp, 'Escape'), false)
  assert.equal(press(inApp, 'l'), false)
  assert.equal(inApp.context.location.hash, '#/')
})

const shortcutsDialog = (app) => app.elements.get('shortcuts')
const shortcutsText = (app) => textOf(app.elements.get('shortcuts-list').innerHTML)

test('? opens the shortcuts dialog on every page, and ? closes it', () => {
  for (const hash of ['#/', '#/worktree/%2Fa', prsHashOf(fooMain)]) {
    const app = dashboard()
    app.context.location.hash = hash

    assert.ok(press(app, '?', { shiftKey: true }), `? is taken on ${hash}`)
    assert.equal(shortcutsDialog(app).open, true)
    assert.match(shortcutsText(app), /^Everywhere \? Show or hide the shortcuts/)
    assert.match(shortcutsText(app), /PRs page l Esc ⌘\[ Go back ↑ ↓ Move the selection/)

    assert.ok(press(app, '?', { shiftKey: true }))
    assert.equal(shortcutsDialog(app).open, false)
    assert.equal(app.context.location.hash, hash)
  }
})

test('the open shortcuts dialog keeps the page keys from the page', () => {
  const app = dashboard()
  app.context.location.hash = '#/worktree/%2Fa'
  press(app, '?', { shiftKey: true })

  assert.equal(press(app, 'l'), false)
  assert.equal(press(app, '[', { metaKey: true }), false)
  assert.equal(app.context.location.hash, '#/worktree/%2Fa')
  assert.equal(shortcutsDialog(app).open, true)
})

test('? in a text field, a terminal or an open dialog opens no shortcuts', () => {
  const app = dashboard()
  app.context.location.hash = '#/'
  const field = { closest: (selector) => (selector.includes('input') ? {} : null) }
  const terminal = { closest: (selector) => (selector === '#term-view' ? {} : null) }

  assert.equal(press(app, '?', { shiftKey: true }, field), false)
  assert.equal(press(app, '?', { shiftKey: true }, terminal), false)

  app.elements.get('modal').open = true
  assert.equal(press(app, '?', { shiftKey: true }), false)
  assert.notEqual(shortcutsDialog(app).open, true)
})

test('the shortcuts dialog lists every key of the key tables', () => {
  const app = dashboard()
  const sections = plain(app.run('SHORTCUTS'))
  const keysOf = (title) => sections.find((section) => section.title === title).rows.flatMap((row) => row.keys)
  const tables = plain(app.run('({ WORKTREE_KEYS, PR_KEYS, PR_PAGE_KEYS, keys: [NEW_WORKTREE_KEY, REMOVE_WORKTREE_KEY, REVIEW_KEY, REFRESH_BRANCH_KEY] })'))

  const expected = [
    ['Worktree page', [...Object.keys(tables.WORKTREE_KEYS), tables.keys[1], tables.keys[2], tables.keys[3]]],
    ['Session item', [...Object.keys(tables.WORKTREE_KEYS), tables.keys[1], tables.keys[2], tables.keys[3]]],
    ['PRs page', [...Object.keys(tables.PR_KEYS), tables.keys[0]]],
    ['PR page', Object.keys(tables.PR_PAGE_KEYS)],
  ]
  for (const [title, keys] of expected) {
    for (const key of keys) assert.ok(keysOf(title).includes(key), `${title} lists ${key}`)
  }
})

const [pathA, pathB, pathC] = ['/s/acme/foo/alpha', '/s/acme/foo/beta', '/s/o/r/gamma']
const [fooMain, orMain] = ['/s/acme/foo/main', '/s/o/r/main']
const selectRepos = {
  error: null,
  repos: [
    {
      org: 'acme',
      repo: 'foo',
      path: fooMain,
      branch: 'main',
      error: null,
      worktrees: [
        { path: pathA, branch: 'alpha', head: null },
        { path: pathB, branch: 'beta', head: null },
      ],
    },
    { org: 'o', repo: 'r', path: orMain, branch: 'main', error: null, worktrees: [{ path: pathC, branch: 'gamma', head: null }] },
  ],
}

// Returns the hash of the PRs page of `path`.
const prsHashOf = (path) => `#/prs/${encodeURIComponent(path)}`

// Returns the hash of the PR page of PR `number` of the main checkout at `path`.
const prHash = (path, number) => `#/pr/${encodeURIComponent(path)}/${number}`

// Gives `app` a fake app API and returns the arguments of each `open_window` call.
function appOpener(app) {
  const opened = []
  app.window.__TAURI__ = {
    core: {
      invoke: async (command, args) => {
        assert.equal(command, 'open_window')
        opened.push(args.hash)
      },
    },
  }
  return opened
}

const editSession = { ...session, org: 'o', repo: 'r', id: 's', dir: 'api/file/o/r/main/s/' }

// Waits until the pending fetches and renders are done.
const settle = () => new Promise(setImmediate)

// Returns a fake board API over the files of `editSession`. GET answers a file with its version as `ETag`. PUT checks `If-Match` and records the call.
function fileApi(files) {
  const versions = new Map(Object.keys(files).map((path) => [path, 1]))
  const puts = []
  const etag = (path) => `"v${versions.get(path)}"`

  // Changes `path` on disk to `text`.
  const touch = (path, text) => {
    files[path] = text
    versions.set(path, versions.get(path) + 1)
  }

  const fetcher = (url, options = {}) => {
    if (url === 'api/files/o/r/main/s') return filesReply(Object.keys(files))

    const path = url.slice(editSession.dir.length)
    if (!Object.hasOwn(files, path)) return response('', false, { status: 404 })
    if (options.method !== 'PUT') return response(files[path], true, { headers: { ETag: etag(path) } })

    const ifMatch = options.headers['If-Match']
    puts.push({ url, ifMatch, body: options.body })
    if (ifMatch !== etag(path)) return response('', false, { status: 409, headers: { ETag: etag(path) } })

    touch(path, options.body)
    return response('', true, { headers: { ETag: etag(path) } })
  }
  return { fetcher, files, puts, touch }
}

// Returns a dashboard that shows `path` of `editSession` from `api`.
async function openFile(api, path) {
  const app = dashboard({ fetcher: api.fetcher })
  app.context.session = editSession
  app.run('state.sessions = [session]')
  app.context.location.hash = app.run(`fileHref(session, ${JSON.stringify(path)})`)
  app.run('render()')
  await settle()
  return app
}

// Returns the editor field in the pane, or undefined when the pane holds none.
const editor = (app) => app.elements.get('view').children[0]

// Closes the open modal with the button of `value`.
function closeModal(app, value) {
  const modal = app.elements.get('modal')
  modal.returnValue = value
  modal.open = false
  modal.dispatch('close')
}

test('w opens the editor on markdown', async () => {
  const app = await openFile(fileApi({ 'spec.md': '# Spec\n' }), 'spec.md')

  assert.ok(press(app, 'w'))
  assert.equal(app.run('editing.path'), 'spec.md')
  assert.equal(app.run('editing.editor.value()'), '# Spec\n')
  assert.equal(editor(app).tagName, 'TEXTAREA')
  assert.equal(editor(app).focused, true)
})

test('w ignores files that are not markdown', async () => {
  for (const path of ['runs.jsonl', 'session.json']) {
    const app = await openFile(fileApi({ [path]: '{}\n' }), path)
    assert.match(app.elements.get('view').innerHTML, /\{\}/)

    press(app, 'w')
    assert.equal(app.run('editing'), null)
    assert.equal(editor(app), undefined)
  }
})

test('w while a new file loads leaves the editor closed', async () => {
  const api = fileApi({ 'spec.md': '# Spec\n', 'plan.md': '# Plan\n' })
  let release = null
  const held = new Promise((resolve) => { release = resolve })
  const fetcher = (url, options) => (url.endsWith('/plan.md') ? held.then(() => api.fetcher(url, options)) : api.fetcher(url, options))
  const app = await openFile({ fetcher }, 'spec.md')

  app.context.location.hash = app.run('fileHref(session, "plan.md")')
  app.window.dispatch('hashchange')
  await settle()
  assert.match(app.elements.get('viewer-head').innerHTML, /plan\.md/)

  press(app, 'w')
  assert.equal(app.run('editing'), null)
  assert.equal(editor(app), undefined)

  release()
  await settle()
  assert.match(app.elements.get('view').innerHTML, /# Plan/)

  press(app, 'w')
  assert.equal(app.run('editing.path'), 'plan.md')
  assert.equal(app.run('editing.editor.value()'), '# Plan\n')
})

test('Escape in the editor without changes returns to the view without a PUT', async () => {
  const api = fileApi({ 'spec.md': '# Spec\n' })
  const app = await openFile(api, 'spec.md')
  const href = app.context.location.hash

  press(app, 'w')
  assert.ok(press(app, 'Escape', {}, editor(app)))
  await settle()

  assert.deepEqual(api.puts, [])
  assert.equal(app.run('editing'), null)
  assert.equal(editor(app), undefined)
  assert.match(app.elements.get('view').innerHTML, /# Spec/)
  assert.equal(app.context.location.hash, href)
})

test('a CRLF file without typing leaves the editor without a PUT or a discard prompt', async () => {
  const api = fileApi({ 'spec.md': '# Spec\r\nBody\r\n' })
  const app = await openFile(api, 'spec.md')

  press(app, 'w')
  assert.equal(app.run('hasUnsavedChanges()'), false)
  press(app, 'Escape', {}, editor(app))
  await settle()

  assert.deepEqual(api.puts, [])
  assert.equal(app.run('editing'), null)

  press(app, 'w')
  assert.equal(app.run('editing.path'), 'spec.md')
  assert.ok(press(app, 'l'))
  await settle()

  assert.equal(app.elements.get('modal').open, undefined)
  assert.equal(app.run('editing'), null)
  assert.equal(app.context.location.hash, '#/')
  assert.deepEqual(api.puts, [])
})

test('Escape in the editor with changes puts them with If-Match, then shows the new text', async () => {
  const api = fileApi({ 'spec.md': '# Spec\n' })
  const app = await openFile(api, 'spec.md')

  press(app, 'w')
  editor(app).value = '# Edited\n'
  press(app, 'Escape', {}, editor(app))
  await settle()

  assert.deepEqual(api.puts, [{ url: 'api/file/o/r/main/s/spec.md', ifMatch: '"v1"', body: '# Edited\n' }])
  assert.equal(api.files['spec.md'], '# Edited\n')
  assert.equal(app.run('editing'), null)
  assert.match(app.elements.get('view').innerHTML, /# Edited/)
})

test('Cmd+S in the editor saves and stays in edit mode', async () => {
  const api = fileApi({ 'spec.md': '# Spec\n' })
  const app = await openFile(api, 'spec.md')

  press(app, 'w')
  editor(app).value = '# Edited\n'
  assert.ok(press(app, 's', { metaKey: true }, editor(app)))
  await settle()

  assert.equal(api.puts.length, 1)
  assert.equal(api.files['spec.md'], '# Edited\n')
  assert.equal(app.run('editing.version'), 'v2')
  assert.equal(app.run('editing.original'), '# Edited\n')
  assert.equal(editor(app).value, '# Edited\n')
})

test('v outside the editor does not leave edit mode', async () => {
  const api = fileApi({ 'spec.md': '# Spec\n' })
  const app = await openFile(api, 'spec.md')

  press(app, 'w')
  const field = editor(app)
  field.value = '# Edited\n'
  assert.equal(press(app, 'v'), false)
  await settle()

  assert.deepEqual(api.puts, [])
  assert.equal(app.run('editing.path'), 'spec.md')
  assert.equal(editor(app), field)
  assert.equal(app.run('editing.editor.value()'), '# Edited\n')
})

test('Escape outside the editor leaves the page', async () => {
  const app = await openFile(fileApi({ 'spec.md': '# Spec\n' }), 'spec.md')

  press(app, 'w')
  assert.ok(press(app, 'Escape'))

  assert.equal(app.run('editing'), null)
  assert.equal(app.context.location.hash, '#/')
})

test('a conflict keeps edit mode and the text, and shows a message in the viewer head', async () => {
  const api = fileApi({ 'spec.md': '# Spec\n' })
  const app = await openFile(api, 'spec.md')

  press(app, 'w')
  editor(app).value = '# Edited\n'
  api.touch('spec.md', '# Changed on disk\n')
  press(app, 'Escape', {}, editor(app))
  await settle()

  assert.equal(api.puts.length, 1)
  assert.equal(api.files['spec.md'], '# Changed on disk\n')
  assert.equal(app.run('editing.path'), 'spec.md')
  assert.equal(app.run('editing.editor.value()'), '# Edited\n')
  assert.equal(editor(app).value, '# Edited\n')
  assert.match(
    app.elements.get('viewer-head').innerHTML,
    /File changed on disk\. Copy your text, click outside the editor, leave the file and discard, then reopen it and press w\./,
  )
})

test('a poll while editing does not replace the editor', async () => {
  const api = fileApi({ 'spec.md': '# Spec\n' })
  const app = await openFile(api, 'spec.md')

  press(app, 'w')
  const field = editor(app)
  field.value = '# Typed\n'
  api.touch('spec.md', '# Changed on disk\n')
  app.run('render()')
  await settle()

  assert.equal(editor(app), field)
  assert.equal(app.run('editing.editor.value()'), '# Typed\n')
  assert.doesNotMatch(app.elements.get('view').innerHTML, /Changed on disk/)
})

test('leaving with changes asks to discard them', async () => {
  const api = fileApi({ 'spec.md': '# Spec\n' })
  const app = await openFile(api, 'spec.md')
  const href = app.context.location.hash

  press(app, 'w')
  editor(app).value = '# Typed\n'
  assert.ok(press(app, 'l'))
  assert.equal(app.elements.get('modal').open, true)
  assert.equal(app.elements.get('modal-text').textContent, 'Discard your changes?')

  closeModal(app, 'cancel')
  await settle()
  assert.equal(app.run('editing.editor.value()'), '# Typed\n')
  assert.equal(app.context.location.hash, href)

  press(app, 'l')
  closeModal(app, 'ok')
  await settle()
  assert.equal(app.run('editing'), null)
  assert.equal(app.context.location.hash, '#/')
  assert.deepEqual(api.puts, [])
})

test('a route change with changes asks to discard them and restores the route on cancel', async () => {
  const app = await openFile(fileApi({ 'spec.md': '# Spec\n' }), 'spec.md')
  const href = app.context.location.hash

  press(app, 'w')
  const field = editor(app)
  field.value = '# Typed\n'
  app.context.location.hash = '#/'
  app.window.dispatch('hashchange')
  assert.equal(app.elements.get('modal').open, true)

  app.run('render()')
  await settle()
  assert.match(app.elements.get('page').innerHTML, /class="session-page"/, 'a poll keeps the session page while the modal is open')
  assert.equal(editor(app), field)

  closeModal(app, 'cancel')
  await settle()
  assert.equal(app.context.location.hash, href)
  assert.equal(app.run('editing.editor.value()'), '# Typed\n')
})

test('a stage change while editing the default file keeps the edited file in the pane', async () => {
  const app = dashboard({ fetcher: fileApi({ 'spec.md': '# Spec\n', 'plan.md': '# Plan\n' }).fetcher })
  app.context.session = { ...editSession, stage: 'spec' }
  app.run('state.sessions = [session]')
  app.context.location.hash = app.run('sessionHref(session)')
  app.run('render()')
  await settle()

  press(app, 'w')
  const field = editor(app)
  app.run('state.sessions = [{ ...session, stage: "plan" }]')
  app.run('render()')
  await settle()

  assert.equal(editor(app), field)
  assert.equal(app.run('editing.path'), 'spec.md')
  assert.match(app.elements.get('viewer-head').innerHTML, /spec\.md/)
  assert.doesNotMatch(app.elements.get('viewer-head').innerHTML, /plan\.md/)
})

// Gives `app` a fake app window API and returns the count of its close calls.
function appWindow(app) {
  const closes = { count: 0 }
  app.window.__TAURI__ = { window: { getCurrentWindow: () => ({ close: async () => { closes.count += 1 } }) } }
  return closes
}

test('closing the app window without changes closes it at once', async () => {
  const app = await openFile(fileApi({ 'spec.md': '# Spec\n' }), 'spec.md')
  const closes = appWindow(app)

  assert.equal(app.run('onCloseRequested()'), true)

  press(app, 'w')
  assert.equal(app.run('onCloseRequested()'), true)
  assert.equal(app.elements.get('modal').open, undefined)
  assert.equal(closes.count, 0)
})

test('closing the app window with changes asks to discard them, and closes it on discard', async () => {
  const api = fileApi({ 'spec.md': '# Spec\n' })
  const app = await openFile(api, 'spec.md')
  const closes = appWindow(app)

  press(app, 'w')
  editor(app).value = '# Typed\n'
  assert.equal(app.run('onCloseRequested()'), false)
  assert.equal(app.elements.get('modal').open, true)
  assert.equal(app.elements.get('modal-text').textContent, 'Discard your changes?')
  assert.equal(app.run('onCloseRequested()'), false, 'a second request while the modal is open')

  closeModal(app, 'cancel')
  await settle()
  assert.equal(closes.count, 0)
  assert.equal(app.run('editing.editor.value()'), '# Typed\n')

  assert.equal(app.run('onCloseRequested()'), false)
  closeModal(app, 'ok')
  await settle()
  assert.equal(closes.count, 1)
  assert.equal(app.run('editing'), null)
  assert.equal(app.run('onCloseRequested()'), true)
  assert.deepEqual(api.puts, [])
})

// Dispatches `beforeunload` to `app` and returns true when the page asks to stay.
function unload(app) {
  let prevented = false
  app.window.dispatch('beforeunload', { preventDefault: () => { prevented = true } })
  return prevented
}

test('a reload or page close asks to stay only while the editor holds unsaved changes', async () => {
  const app = await openFile(fileApi({ 'spec.md': '# Spec\n' }), 'spec.md')
  assert.equal(unload(app), false)

  press(app, 'w')
  assert.equal(unload(app), false)

  editor(app).value = '# Typed\n'
  assert.equal(unload(app), true)

  press(app, 's', { metaKey: true }, editor(app))
  await settle()
  assert.equal(unload(app), false)
})

// Returns a fake diff block of index 0, its body, and its Unified and Split buttons.
function diffBlock() {
  const body = {}
  const block = {
    dataset: { diff: '0' },
    querySelector: (selector) => (selector === '.diff-body' ? body : null),
    querySelectorAll: () => buttons,
  }
  const button = (layout, pressed) => {
    const el = {
      dataset: { layout },
      attributes: { 'aria-pressed': pressed },
      setAttribute: (name, value) => { el.attributes[name] = value },
      closest: (selector) => (selector.includes('button') ? el : selector.startsWith('.diff[') ? block : null),
    }
    return el
  }
  const buttons = [button('line-by-line', 'true'), button('side-by-side', 'false')]
  return { block, body, buttons }
}

test('a shown diff draws through diff2html and redraws in the clicked layout', async () => {
  const app = markdownDashboard({ fetcher: fileApi({ 'steps/01.md': diffFence }).fetcher })
  const draws = []
  app.context.Diff2HtmlUI = class {
    constructor(body, text, config, hljs) { this.call = { body, text, config, hljs } }
    draw() { draws.push(this.call) }
  }

  app.context.session = editSession
  app.run('state.sessions = [session]')
  app.context.location.hash = app.run('fileHref(session, "steps/01.md")')
  app.run('render()')

  const view = app.elements.get('view')
  const { block, body, buttons } = diffBlock()
  view.querySelectorAll = (selector) => (selector === '.diff[data-diff]' ? [block] : [])
  await settle()

  assert.ok(view.innerHTML.includes('<div class="diff" data-diff="0">'), view.innerHTML)
  assert.equal(draws.length, 1)
  assert.equal(draws[0].body, body)
  assert.equal(draws[0].text, diffText)
  assert.deepEqual(plain(draws[0].config), { outputFormat: 'line-by-line', drawFileList: false, matching: 'lines', highlight: true })
  assert.equal(draws[0].hljs, app.context.hljs)

  app.run('pendingDiffs = []')
  view.dispatch('click', { target: buttons[1] })
  assert.equal(draws.length, 2)
  assert.equal(draws[1].text, diffText)
  assert.equal(draws[1].config.outputFormat, 'side-by-side')
  assert.deepEqual(buttons.map((button) => button.attributes['aria-pressed']), ['false', 'true'])
})

// Returns a dashboard showing `report.md` with `text`, and the URLs it posts.
async function citationApp(text, reply = () => response('', true, { status: 204 })) {
  const api = fileApi({ 'report.md': text })
  const posts = []
  const app = markdownDashboard({
    fetcher: (url, options = {}) => {
      if (options.method !== 'POST') return api.fetcher(url, options)
      posts.push(url)
      return reply()
    },
  })

  app.context.session = editSession
  app.run('state.sessions = [session]')
  app.context.location.hash = app.run('fileHref(session, "report.md")')
  app.run('render()')
  await settle()
  return { app, posts }
}

// Clicks a `file-ref` link and returns true if the handler called `preventDefault`.
function clickCitation(app, dataset, modifiers = {}) {
  let prevented = false
  const link = { dataset }
  const target = { closest: (selector) => (selector === 'a.file-ref' ? link : null) }
  app.elements.get('view').dispatch('click', { target, altKey: false, ...modifiers, preventDefault: () => { prevented = true } })
  return prevented
}

test('click on a citation opens it in zed', async () => {
  const { app, posts } = await citationApp('See a/b.rs:3 now.\n')
  assert.ok(app.elements.get('view').innerHTML.includes(fileRef('a/b.rs', 3, 'a/b.rs:3')), app.elements.get('view').innerHTML)

  assert.ok(clickCitation(app, { file: 'a/b.rs', line: '3' }))
  await settle()
  assert.deepEqual(posts, ['api/open/zed/o/r/main/s?file=a%2Fb.rs&line=3'])
})

test('command click opens it in intellij', async () => {
  const { app, posts } = await citationApp('See a/b.rs:3 now.\n')

  assert.ok(clickCitation(app, { file: 'a/b.rs', line: '3' }, { metaKey: true }))
  await settle()
  assert.deepEqual(posts, ['api/open/intellij/o/r/main/s?file=a%2Fb.rs&line=3'])
})

test('citation without a line sends no line field', async () => {
  const { app, posts } = await citationApp('See a/b.rs now.\n')

  assert.ok(clickCitation(app, { file: 'a/b.rs' }))
  await settle()
  assert.deepEqual(posts, ['api/open/zed/o/r/main/s?file=a%2Fb.rs'])
})

test('file names are percent-encoded', async () => {
  const { app, posts } = await citationApp('See a/b.rs now.\n')

  assert.ok(clickCitation(app, { file: 'a b/c?d#e.rs', line: '3' }))
  await settle()
  assert.deepEqual(posts, ['api/open/zed/o/r/main/s?file=a%20b%2Fc%3Fd%23e.rs&line=3'])
})

test('a failed open tells the user', async () => {
  const { app, posts } = await citationApp('See a/b.rs:3 now.\n', () => response('boom', false))

  assert.ok(clickCitation(app, { file: 'a/b.rs', line: '3' }))
  await settle()
  assert.deepEqual(posts, ['api/open/zed/o/r/main/s?file=a%2Fb.rs&line=3'])
  assert.equal(app.elements.get('modal').open, true)
  assert.equal(app.elements.get('modal-text').textContent, 'Could not open a/b.rs in Zed: boom')
})

// Returns a walk session of `editSession` at `stage`, with `done` of `planned` steps written.
const walkSession = (stage, done = 1, planned = 2, fields = {}) => ({
  ...editSession,
  flow: 'walk',
  stage,
  counts: { stepsPlanned: planned, stepsDone: done },
  blocked: null,
  ...fields,
})

const walkJson = JSON.stringify({
  mode: 'changes',
  summary: 'Adds rate limiting.',
  steps: [
    { n: 1, title: 'A', summary: 'The limiter.' },
    { n: 2, title: 'B', summary: 'The wiring.' },
  ],
})

// Returns the nodes of `session` over `files` and `walkJson`.
function walkNodes(app, session, files) {
  app.context.session = session
  app.context.files = files
  app.context.walkText = walkJson
  return plain(app.run('buildNodes(session, files, [], {}, parseWalk(walkText))'))
}

// Returns a dashboard that shows the session page of `session` from `api`.
async function openSession(api, session) {
  const app = dashboard({ fetcher: api.fetcher })
  app.context.session = session
  app.run('state.sessions = [session]')
  app.context.location.hash = app.run('sessionHref(session)')
  app.run('render()')
  await settle()
  return app
}

test('classes sessions by flow', () => {
  const app = dashboard()
  const classOf = (flow) => {
    app.context.session = { ...session, flow }
    return app.run('sessionClass(session)')
  }

  assert.equal(classOf('build'), 'implementation')
  assert.equal(classOf('vibe'), 'implementation')
  assert.equal(classOf('review'), 'review')
  assert.equal(classOf('walk'), 'walk-through')
  assert.equal(classOf(undefined), 'implementation')
  assert.equal(classOf('other'), 'other')
})

test('the folder category sets the session class', () => {
  const app = dashboard()
  app.context.session = { ...session, flow: 'walk', category: 'walk' }
  assert.equal(app.run('sessionClass(session)'), 'walk')

  app.context.session = { ...session, category: 'review' }
  assert.equal(app.run('sessionClass(session)'), 'review')
})

test('walk nodes follow walk.json and the step files', () => {
  const app = dashboard()
  const nodes = walkNodes(app, walkSession('walk'), ['overview.md', 'walk.json', 'steps/01.md'])

  assert.deepEqual(nodes.map((node) => node.label), ['Overview', 'Step 1: A', 'Step 2: B'])
  assert.deepEqual(nodes.map((node) => node.file), ['overview.md', 'steps/01.md', null])
  assert.deepEqual(nodes.map((node) => node.state), ['done', 'done', 'writing'])
  assert.deepEqual(nodes.map((node) => node.summary), ['Adds rate limiting.', 'The limiter.', 'The wiring.'])

  app.context.node = nodes[2]
  const card = app.run('nodeCardHtml(node, null, false)')
  assert.match(card, /<span class="title">Step 2: B<\/span>/)
  assert.match(card, /<div class="card-foot"><span class="badge">writing<\/span><\/div>\s*<\/div>$/)
  assert.match(card, /<div class="note">The wiring\.<\/div>/)
  assert.doesNotMatch(card, /data-path=/)
  assert.match(html, /\.node\.writing \{ --tone: var\(--accent\); \}/)
})

test('a done walk marks every written step done', () => {
  const app = dashboard()
  const done = walkSession('done', 2, 2)

  assert.deepEqual(walkNodes(app, done, ['overview.md', 'steps/01.md', 'steps/02.md']).map((node) => node.state), ['done', 'done', 'done'])
  assert.deepEqual(walkNodes(app, done, ['overview.md', 'steps/01.md']).map((node) => node.state), ['done', 'done', 'pending'])
})

test('a blocked walk shows its reason on the overview', () => {
  const app = dashboard()
  const blocked = walkSession('blocked', 1, 2, { blocked: { stage: 'walk', reason: 'git failed' } })
  const nodes = walkNodes(app, blocked, ['overview.md', 'steps/01.md'])

  assert.deepEqual(nodes.map((node) => node.state), ['blocked', 'done', 'pending'])
  assert.equal(nodes[0].file, 'overview.md')
  assert.equal(nodes[0].note, 'git failed')
  assert.deepEqual(nodes[0].links, [{ label: 'session.json', path: 'session.json' }])
  assert.equal(app.run('defaultFile(session, [], 0)'), 'session.json')
  assert.equal(app.run('nodeIndexForFile(buildNodes(session, files, [], {}, parseWalk(walkText)), "session.json")'), 0)
})

test('a walk without walk.json shows only the overview', async () => {
  const app = dashboard({ fetcher: () => response('', false) })
  for (const text of ['{', '{}', 'null', '7', '{"steps":{}}']) {
    assert.equal(app.run(`parseWalk(${JSON.stringify(text)})`), null, text)
  }

  app.context.walkText = JSON.stringify({
    summary: 7,
    steps: [{ n: 1, title: 'A', summary: 'S' }, { n: '2', title: 'B' }, { n: 3 }, null, { n: 4.5, title: 'C' }, { n: 5, title: 'E', summary: 1 }],
  })
  assert.deepEqual(plain(app.run('parseWalk(walkText)')), {
    summary: null,
    steps: [{ n: 1, title: 'A', summary: 'S' }, { n: 5, title: 'E', summary: null }],
  })

  assert.equal(await app.run('loadWalk("api/file/o/r/main/s/", ["session.json"])'), null)
  assert.deepEqual(app.calls, [])
  assert.equal(await app.run('loadWalk("api/file/o/r/main/s/", ["walk.json"])'), null)
  assert.deepEqual(app.calls, ['api/file/o/r/main/s/walk.json'])

  app.context.session = walkSession('walk', 0, 0)
  const nodes = plain(app.run('buildNodes(session, ["request.md"], [], {}, null)'))
  assert.equal(nodes.length, 1)
  assert.equal(nodes[0].label, 'Overview')
  assert.equal(nodes[0].file, 'overview.md')
  assert.equal(nodes[0].state, 'done')
  assert.equal(nodes[0].summary, null)
})

test('the session strip of a walk reads n/m steps', () => {
  const app = dashboard()
  const facts = () => [...app.run('sessionStripHtml(session, [])').matchAll(/<span class="pill">([^<]*)<\/span>/g)].map((match) => match[1])

  app.context.session = walkSession('walk', 1, 2)
  assert.deepEqual(facts(), ['walk-through', 'walk', '1/2 steps'])

  app.context.session = walkSession('walk', 1, 2, { counts: undefined })
  assert.deepEqual(facts(), ['walk-through', 'walk', '0/0 steps'])
})

test('a walk opens its overview by default', async () => {
  const api = fileApi({ 'session.json': '{}', 'walk.json': walkJson, 'overview.md': '# Overview\n', 'steps/01.md': '## Step 1: A\n' })
  const app = await openSession(api, walkSession('walk'))

  assert.equal(app.run('defaultFile(session, [], 0)'), 'overview.md')
  assert.equal(app.run('sessionView.selected'), 0)
  assert.deepEqual(plain(app.run('sessionView.nodes.map((node) => node.label)')), ['Overview', 'Step 1: A', 'Step 2: B'])
  assert.match(app.elements.get('viewer-head').innerHTML, /<span class="path">overview\.md<\/span><span class="by">Overview<\/span>/)
  assert.match(app.elements.get('view').innerHTML, /# Overview/)
})

test('a done review opens its comment by default', async () => {
  const api = fileApi({
    'session.json': '{}',
    'request.md': '# Request\n',
    'round-1/report.md': '# Verify\n',
    'round-1/reviews/independent-review.md': '# R\n',
    'round-1/submit.md': '**[should-fix]**\nA title\n',
  })
  const app = await openSession(api, { ...editSession, flow: 'review', category: 'review', stage: 'done', round: 1, pr: 42 })

  app.context.files = Object.keys(api.files)
  assert.equal(app.run('defaultFile(session, files, sessionRound(session))'), 'round-1/submit.md')

  const selected = plain(app.run('sessionView.nodes[sessionView.selected]'))
  assert.equal(selected.kind, 'comment')
  assert.equal(selected.file, 'round-1/submit.md')

  assert.match(app.elements.get('viewer-head').innerHTML, /<span class="path">round-1\/submit\.md<\/span><span class="by">Comment<\/span>/)
  assert.match(app.elements.get('view').innerHTML, /A title/)
  assert.match(app.elements.get('timeline').innerHTML, /<div class="card selected" data-path="round-1\/submit\.md">\s*<div class="card-head">\s*<span class="title">Comment<\/span>/)
})

const reviewSession = { ...editSession, flow: 'review', category: 'review', stage: 'done', round: 1, pr: 42 }
const submitFiles = () => ({ 'round-1/report.md': '# Verify\n', 'round-1/submit.md': '**[should-fix]**\nA title\n' })
const submitUrl = 'api/submit/o/r/main/s?round=1'
const submitReply = () => response(JSON.stringify({ url: 'https://github.com/o/r/pull/42#pullrequestreview-7', posted: '2026-12-05T18:02:11Z' }))
const viewerHead = (app) => app.elements.get('viewer-head').innerHTML

// Returns a dashboard on `path` of `reviewSession` with `fields` over `files`, which lists the session on a poll and answers each POST with `reply`, and the POST URLs.
async function submitApp({ fields = {}, path = 'round-1/submit.md', files = submitFiles(), reply = submitReply } = {}) {
  const shown = { ...reviewSession, ...fields }
  const api = fileApi(files)
  const posts = []
  const fetcher = (url, options) => {
    if (url === 'api/sessions') return sessionsReply([sessionEntry(shown)])
    if (options?.method !== 'POST') return api.fetcher(url, options)

    posts.push(url)
    return reply(url)
  }

  const app = dashboard({ fetcher })
  app.context.session = shown
  app.context.messages = []
  app.run('tell = async (message) => { messages.push(message) }')
  app.run('state.sessions = [session]')
  app.context.location.hash = app.run(`fileHref(session, ${JSON.stringify(path)})`)
  app.run('render()')
  await settle()
  return { app, posts }
}

// Clicks the Submit button of the viewer head.
function clickSubmit(app) {
  const target = { closest: (selector) => (selector === 'button[data-action="submit"]' ? {} : null) }
  app.elements.get('viewer-head').dispatch('click', { target })
}

test('postableRound covers each condition', () => {
  const app = dashboard()
  const files = ['round-1/report.md', 'round-1/submit.md']
  const postable = (fields, list = files) => {
    app.context.session = { ...reviewSession, ...fields }
    app.context.files = list
    return app.run('postableRound(session, files)')
  }

  assert.equal(postable({}), 1)
  assert.equal(postable({ flow: 'build' }), null)
  assert.equal(postable({ stage: 'submit' }), null)
  assert.equal(postable({}, [...files, 'round-1/submitted.md']), null)
  assert.equal(postable({}, ['round-1/report.md']), null)
  assert.equal(postable({ pr: undefined }), null)
})

test('the viewer head offers Submit for a postable submit.md', async () => {
  const { app } = await submitApp()
  assert.match(viewerHead(app), /data-action="submit" title="Post the comment on PR #42 \(s\)"/)
  assert.equal(app.run('sessionView.submit'), 1)

  const report = await submitApp({ path: 'round-1/report.md' })
  assert.doesNotMatch(viewerHead(report.app), /data-action="submit"/)
  assert.equal(report.app.run('sessionView.submit'), null)

  const files = { ...submitFiles(), 'round-2/submit.md': '**[nit]**\nB\n' }
  const older = await submitApp({ fields: { round: 2 }, files })
  assert.match(viewerHead(older.app), /round-1\/submit\.md/)
  assert.doesNotMatch(viewerHead(older.app), /data-action="submit"/)
})

test('Submit asks, then posts the round', async () => {
  const files = submitFiles()
  const reply = () => {
    files['round-1/submitted.md'] = '# Submitted: round 1\n'
    return submitReply()
  }
  const { app, posts } = await submitApp({ files, reply })

  clickSubmit(app)
  assert.equal(app.elements.get('modal').open, true)
  assert.equal(app.elements.get('modal-text').textContent, "Post round 1's comment on PR #42?")
  closeModal(app, 'cancel')
  await settle()
  assert.deepEqual(posts, [])

  clickSubmit(app)
  closeModal(app, 'ok')
  await settle()
  assert.deepEqual(posts, [submitUrl])
  assert.deepEqual(app.context.messages, [])
  assert.doesNotMatch(viewerHead(app), /data-action="submit"/)
})

test('a refused post shows the server reason', async () => {
  const { app, posts } = await submitApp({ reply: () => response('Round 1 was already posted', false, { status: 409 }) })

  clickSubmit(app)
  closeModal(app, 'ok')
  await settle()
  assert.deepEqual(posts, [submitUrl])
  assert.deepEqual(app.context.messages, ["Could not post round 1's comment: Round 1 was already posted"])
})

test('a post without a record shows the reply as is', async () => {
  const posted = 'Posted https://github.com/o/r/pull/42#pullrequestreview-7, but could not write submitted.md: disk full'
  const { app, posts } = await submitApp({ reply: () => response(posted, false, { status: 500 }) })

  clickSubmit(app)
  closeModal(app, 'ok')
  await settle()
  assert.deepEqual(posts, [submitUrl])
  assert.deepEqual(app.context.messages, [posted])
})

test('s posts only while Submit shows', async () => {
  const { app } = await submitApp()
  assert.ok(press(app, 's'))
  assert.equal(app.elements.get('modal').open, true)
  assert.equal(app.elements.get('modal-text').textContent, "Post round 1's comment on PR #42?")

  for (const options of [{ path: 'round-1/report.md' }, { fields: { flow: 'build' } }]) {
    const other = await submitApp(options)
    assert.equal(press(other.app, 's'), false)
    assert.notEqual(other.app.elements.get('modal').open, true)
    assert.deepEqual(other.posts, [])
  }
})

test('a second press while posting sends no second POST', async () => {
  let release = null
  const held = new Promise((resolve) => { release = resolve })
  const { app, posts } = await submitApp({ reply: () => held.then(submitReply) })

  assert.ok(press(app, 's'))
  closeModal(app, 'ok')
  await settle()
  assert.match(viewerHead(app), /<button type="button" class="submit" data-action="submit" title="[^"]*" disabled>Submit<\/button>/)

  assert.ok(press(app, 's'))
  clickSubmit(app)
  await settle()
  assert.notEqual(app.elements.get('modal').open, true)
  assert.deepEqual(posts, [submitUrl])

  release()
  await settle()
  assert.deepEqual(posts, [submitUrl])
  assert.match(viewerHead(app), /data-action="submit"/)
  assert.doesNotMatch(viewerHead(app), /disabled/)
})

test('the editor hides Submit', async () => {
  const { app, posts } = await submitApp()
  assert.match(viewerHead(app), /data-action="submit"/)

  app.run('startEditing()')
  assert.equal(app.run('editing.path'), 'round-1/submit.md')
  assert.match(viewerHead(app), /<span class="path">round-1\/submit\.md<\/span>/)
  assert.doesNotMatch(viewerHead(app), /data-action="submit"/)

  assert.equal(press(app, 's'), false)
  app.run('render()')
  await settle()
  assert.doesNotMatch(viewerHead(app), /data-action="submit"/)
  assert.notEqual(app.elements.get('modal').open, true)
  assert.deepEqual(posts, [])
})

test('the shortcuts list s on a session item', () => {
  const app = dashboard()
  const sections = app.run('shortcutsHtml()').split('<h3>')
  const sessionItem = sections.find((section) => section.startsWith('Session item</h3>'))

  assert.ok(sessionItem.includes('<kbd>s</kbd></dt><dd>Post the round&#39;s comment on the PR</dd>'))
})

const postedUrl = 'https://github.com/o/r/pull/42#pullrequestreview-7'

// Returns the `submitted.md` of round 1 for a review at `url`.
const submittedRecord = (url = postedUrl) =>
  `# Submitted: round 1\n\n- pr: 42\n- review: 7\n- url: ${url}\n- posted: 2026-12-05T18:02:11Z\n\n## Body\n\n🤖 says...\n\n**[should-fix]**\nA title`

// Returns the files of a posted round 1 whose review is at `url`.
const postedFiles = (url = postedUrl) => ({ ...submitFiles(), 'round-1/submitted.md': submittedRecord(url) })

// Returns the local time the board shows for the posted time of `submittedRecord`.
const postedTime = (app) => app.run('localTime(new Date("2026-12-05T18:02:11Z"))')

test('parseSubmitted reads the url and the posted time', () => {
  const app = dashboard()
  const parse = (text) => plain(app.run(`parseSubmitted(${JSON.stringify(text)})`))

  assert.deepEqual(parse(submittedRecord()), { url: postedUrl, posted: '2026-12-05T18:02:11Z' })
  assert.deepEqual(parse('# Submitted: round 1\n\n- pr: 42\n\n## Body\n\n- url: https://example.com\n- posted: 2026-12-05T18:02:11Z\n'), { url: null, posted: null })
  assert.deepEqual(parse(''), { url: null, posted: null })
})

test('a posted round shows its time and link in the head', async () => {
  const { app } = await submitApp({ files: postedFiles() })

  assert.ok(viewerHead(app).includes(`posted ${postedTime(app)} · `))
  assert.ok(viewerHead(app).includes(`<a href="${postedUrl}" target="_blank" rel="noopener">on GitHub</a>`))
  assert.doesNotMatch(viewerHead(app), /data-action="submit"/)
})

test('a url that is not https shows no link', async () => {
  const { app } = await submitApp({ files: postedFiles('javascript:alert(1)') })

  assert.ok(viewerHead(app).includes(`posted ${postedTime(app)}`))
  assert.doesNotMatch(viewerHead(app), /<a/)
})

test('the Comment node of a posted round shows the note and the submitted link', async () => {
  const { app } = await submitApp({ files: postedFiles() })

  app.context.files = Object.keys(postedFiles())
  const comment = plain(app.run('buildNodes(session, files, []).find((node) => node.kind === "comment")'))
  assert.deepEqual(comment.links, [{ label: 'submitted', path: 'round-1/submitted.md' }])

  const timeline = app.elements.get('timeline').innerHTML
  assert.ok(timeline.includes(`<div class="note">posted ${postedTime(app)}</div>`))
  assert.match(timeline, /<button type="button" class="file" data-path="round-1\/submitted\.md">submitted<\/button>/)

  const index = app.run('sessionView.nodes.findIndex((node) => node.kind === "comment")')
  const found = { '[data-path]': { dataset: { path: 'round-1/submitted.md' } }, '.node[data-index]': { dataset: { index: String(index) } } }
  app.elements.get('timeline').dispatch('click', { target: { closest: (selector) => found[selector] ?? null } })
  app.run('render()')
  await settle()

  assert.equal(app.run('sessionView.selected'), index)
  assert.match(viewerHead(app), /<span class="path">round-1\/submitted\.md<\/span><span class="by">Comment<\/span>/)
  assert.match(app.elements.get('view').innerHTML, /Submitted: round 1/)
})

test('the blocked Comment node of a posted round keeps its reason', async () => {
  const { app } = await submitApp({ fields: { stage: 'blocked', blocked: { stage: 'submit', reason: 'gh failed' } }, files: postedFiles() })

  const comment = plain(app.run('sessionView.nodes.find((node) => node.kind === "comment")'))
  assert.equal(comment.state, 'blocked')
  assert.equal(comment.note, 'gh failed')
})

test('a round without submitted.md has no note or link', async () => {
  const { app } = await submitApp()

  const comment = plain(app.run('sessionView.nodes.find((node) => node.kind === "comment")'))
  assert.equal(comment.note, null)
  assert.deepEqual(comment.links, [])
  assert.doesNotMatch(app.elements.get('timeline').innerHTML, /posted|submitted/)
  assert.doesNotMatch(viewerHead(app), /posted/)
})

test('moving between walk nodes skips unwritten steps', async () => {
  const steps = [1, 2, 3].map((n) => ({ n, title: `S${n}` }))
  const api = fileApi({ 'walk.json': JSON.stringify({ steps }), 'overview.md': '# Overview\n', 'steps/01.md': '## 1\n', 'steps/03.md': '## 3\n' })
  const app = await openSession(api, walkSession('walk', 2, 3))
  const at = () => [app.run('sessionView.selected'), app.context.location.hash]
  const href = (path) => app.run(`fileHref(session, ${JSON.stringify(path)})`)

  assert.ok(press(app, 'ArrowDown'))
  assert.deepEqual(at(), [1, href('steps/01.md')])
  assert.ok(press(app, 'ArrowDown'))
  assert.deepEqual(at(), [3, href('steps/03.md')])
  assert.equal(press(app, 'ArrowDown'), false)
  assert.ok(press(app, 'ArrowUp'))
  assert.deepEqual(at(), [1, href('steps/01.md')])
  assert.ok(press(app, 'ArrowUp'))
  assert.deepEqual(at(), [0, href('overview.md')])
})

// Returns a lesson session of `editSession` at `stage`, with `done` of `planned` lessons written.
const lessonSession = (stage, done = 1, planned = 2, fields = {}) => ({
  ...editSession,
  flow: 'lesson',
  stage,
  counts: { lessonsPlanned: planned, lessonsDone: done },
  blocked: null,
  ...fields,
})

const trackJson = JSON.stringify({
  summary: 'How a trace forms.',
  lessons: [
    { n: 1, title: 'A', summary: 'Spans.', file: 'lessons/0001-a.html' },
    { n: 2, title: 'B', summary: 'Context.', file: 'lessons/0002-b.html' },
  ],
  reference: [{ title: 'Glossary', file: 'reference/glossary.html' }],
})

// Returns the nodes of `session` over `files` and `trackJson`.
function lessonNodes(app, session, files) {
  app.context.session = session
  app.context.files = files
  app.context.trackText = trackJson
  return plain(app.run('buildNodes(session, files, [], {}, parseTrack(trackText))'))
}

test('lesson nodes follow track.json', () => {
  const app = dashboard()
  const nodes = lessonNodes(app, lessonSession('lesson'), ['index.html', 'track.json', 'lessons/0001-a.html'])

  assert.deepEqual(nodes.map((node) => node.kind), ['track', 'lesson', 'lesson', 'reference'])
  assert.deepEqual(nodes.map((node) => node.label), ['Track', '0001: A', '0002: B', 'Glossary'])
  assert.deepEqual(nodes.map((node) => node.file), ['index.html', 'lessons/0001-a.html', null, null])
  assert.deepEqual(nodes.map((node) => node.summary), ['How a trace forms.', 'Spans.', 'Context.', null])

  const later = lessonNodes(app, lessonSession('lesson'), ['lessons/0002-b.html', 'reference/glossary.html'])
  assert.deepEqual(later.map((node) => node.file), [null, null, 'lessons/0002-b.html', 'reference/glossary.html'])
})

test('a writing lesson track', () => {
  const app = dashboard()

  const nodes = lessonNodes(app, lessonSession('lesson'), ['index.html', 'lessons/0001-a.html'])
  assert.deepEqual(nodes.map((node) => node.state), ['done', 'done', 'writing', 'pending'])

  app.context.node = nodes[2]
  const card = app.run('nodeCardHtml(node, null, false)')
  assert.match(card, /<span class="title">0002: B<\/span>/)
  assert.match(card, /<div class="card-foot"><span class="badge">writing<\/span><\/div>\s*<\/div>$/)
  assert.doesNotMatch(card, /data-path=/)

  const started = lessonNodes(app, lessonSession('lesson', 0), [])
  assert.deepEqual(started.map((node) => node.state), ['pending', 'writing', 'pending', 'pending'])
})

test('a done lesson track', () => {
  const app = dashboard()
  const files = ['index.html', 'lessons/0001-a.html', 'lessons/0002-b.html', 'reference/glossary.html']
  const nodes = lessonNodes(app, lessonSession('done', 2, 2), files)

  assert.deepEqual(nodes.map((node) => node.state), ['done', 'done', 'done', 'done'])
})

test('a blocked lesson track', () => {
  const app = dashboard()
  const blocked = lessonSession('blocked', 1, 2, { blocked: { stage: 'lesson', reason: 'boom' } })
  const nodes = lessonNodes(app, blocked, ['index.html', 'lessons/0001-a.html'])

  assert.deepEqual(nodes.map((node) => node.state), ['blocked', 'done', 'pending', 'pending'])
  assert.equal(nodes[0].file, 'index.html')
  assert.equal(nodes[0].note, 'boom')
  assert.deepEqual(nodes[0].links, [{ label: 'session.json', path: 'session.json' }])
  assert.equal(app.run('nodeIndexForFile(buildNodes(session, files, [], {}, parseTrack(trackText)), "session.json")'), 0)
})

test('no or invalid track.json', () => {
  const app = dashboard()
  for (const text of ['{', '{}', 'null', '7', '{"lessons":{}}']) {
    assert.equal(app.run(`parseTrack(${JSON.stringify(text)})`), null, text)
  }

  app.context.trackText = JSON.stringify({
    summary: 7,
    lessons: [
      { n: 1, title: 'A', summary: 'S', file: 'lessons/0001-a.html' },
      { n: '2', title: 'B', file: 'lessons/0002-b.html' },
      { n: 3, file: 'lessons/0003-c.html' },
      { n: 4, title: 'D' },
      null,
      { n: 5.5, title: 'E', file: 'lessons/0005-e.html' },
      { n: 6, title: 'F', summary: 1, file: 'lessons/0006-f.html' },
    ],
    reference: [{ title: 'G', file: 'reference/g.html' }, { title: 'H' }, { file: 'reference/i.html' }, null],
  })
  assert.deepEqual(plain(app.run('parseTrack(trackText)')), {
    summary: null,
    lessons: [
      { n: 1, title: 'A', summary: 'S', file: 'lessons/0001-a.html' },
      { n: 6, title: 'F', summary: null, file: 'lessons/0006-f.html' },
    ],
    reference: [{ title: 'G', file: 'reference/g.html' }],
  })
  assert.deepEqual(plain(app.run('parseTrack(\'{"lessons":[],"reference":{}}\')')), { summary: null, lessons: [], reference: [] })

  app.context.session = lessonSession('lesson', 0, 0)
  const nodes = plain(app.run('buildNodes(session, ["index.html"], [], {}, null)'))
  assert.equal(nodes.length, 1)
  assert.equal(nodes[0].label, 'Track')
  assert.equal(nodes[0].file, 'index.html')
  assert.equal(nodes[0].state, 'done')
  assert.equal(nodes[0].summary, null)
})

test('loadTrack reads track.json only when listed', async () => {
  const app = dashboard({ fetcher: () => response(trackJson) })

  assert.equal(await app.run('loadTrack("api/file/o/r/main/s/", ["session.json"])'), null)
  assert.deepEqual(app.calls, [])

  const track = plain(await app.run('loadTrack("api/file/o/r/main/s/", ["track.json"])'))
  assert.deepEqual(track.lessons.map((lesson) => lesson.title), ['A', 'B'])
  assert.deepEqual(app.calls, ['api/file/o/r/main/s/track.json'])

  const failing = dashboard({ fetcher: () => response('', false) })
  assert.equal(await failing.run('loadTrack("api/file/o/r/main/s/", ["track.json"])'), null)
})

test('the session strip of a lesson track reads n/m lessons', () => {
  const app = dashboard()
  const facts = () => [...app.run('sessionStripHtml(session, [])').matchAll(/<span class="pill">([^<]*)<\/span>/g)].map((match) => match[1])

  app.context.session = lessonSession('lesson', 1, 2)
  assert.equal(app.run('sessionClass(session)'), 'lesson')
  assert.deepEqual(facts(), ['lesson', 'lesson', '1/2 lessons'])

  app.context.session = lessonSession('lesson', 1, 2, { counts: undefined })
  assert.deepEqual(facts(), ['lesson', 'lesson', '0/0 lessons'])
})

test('a lesson session opens index.html by default', async () => {
  const api = fileApi({ 'session.json': '{}', 'track.json': trackJson, 'index.html': '<h1>Track</h1>\n', 'lessons/0001-a.html': '<h1>A</h1>\n' })
  const app = await openSession(api, lessonSession('lesson'))

  assert.equal(app.run('defaultFile(session, [], 0)'), 'index.html')
  assert.equal(app.run('sessionView.selected'), 0)
  assert.deepEqual(plain(app.run('sessionView.nodes.map((node) => node.label)')), ['Track', '0001: A', '0002: B', 'Glossary'])
  assert.match(app.elements.get('viewer-head').innerHTML, /<span class="path">index\.html<\/span><span class="by">Track<\/span>/)

  app.context.session = lessonSession('blocked', 1, 2, { blocked: { stage: 'lesson', reason: 'boom' } })
  assert.equal(app.run('defaultFile(session, [], 0)'), 'session.json')
})

test('moving between lesson nodes skips unwritten lessons', async () => {
  const lessons = [1, 2, 3].map((n) => ({ n, title: `L${n}`, file: `lessons/000${n}-l.html` }))
  const reference = [{ title: 'Glossary', file: 'reference/glossary.html' }]
  const api = fileApi({
    'track.json': JSON.stringify({ lessons, reference }),
    'index.html': '<h1>Track</h1>\n',
    'lessons/0001-l.html': '<h1>1</h1>\n',
    'lessons/0003-l.html': '<h1>3</h1>\n',
    'reference/glossary.html': '<h1>G</h1>\n',
  })
  const app = await openSession(api, lessonSession('lesson', 2, 3))
  const at = () => [app.run('sessionView.selected'), app.context.location.hash]
  const href = (path) => app.run(`fileHref(session, ${JSON.stringify(path)})`)

  assert.ok(press(app, 'ArrowDown'))
  assert.deepEqual(at(), [1, href('lessons/0001-l.html')])
  assert.ok(press(app, 'ArrowDown'))
  assert.deepEqual(at(), [3, href('lessons/0003-l.html')])
  assert.ok(press(app, 'ArrowDown'))
  assert.deepEqual(at(), [4, href('reference/glossary.html')])
  assert.equal(press(app, 'ArrowDown'), false)
  assert.ok(press(app, 'ArrowUp'))
  assert.deepEqual(at(), [3, href('lessons/0003-l.html')])
  assert.ok(press(app, 'ArrowUp'))
  assert.deepEqual(at(), [1, href('lessons/0001-l.html')])
  assert.ok(press(app, 'ArrowUp'))
  assert.deepEqual(at(), [0, href('index.html')])
})

test('the lesson-flow self-check passes', () => {
  modelGate(dashboard())

  const original = "const writing = session.stage === 'lesson' ? nodes.findIndex(unwritten) : -1"
  assert.ok(source.includes(original), 'setLessonStates mutation target changed')
  const script = source.replace(original, 'const writing = -1')
  assert.throws(() => modelGate(dashboard({ script })), /timeline self-check failed:.*lesson-flow/)
})

const lessonRoot = 'http://h/api/file/o/r/b/id/'
const lessonBase = `${lessonRoot}lessons/`

const lessonFiles = {
  'session.json': '{}',
  'track.json': trackJson,
  'index.html': '<html><head><title>Track</title></head><body><h1>Track</h1></body></html>',
  'lessons/0001-a.html': '<html><head><title>A</title></head><body><p>See app/a.rs:12</p></body></html>',
}

// Returns `text` with its numeric character references decoded.
const decodeHtml = (text) => text.replace(/&#(\d+);/g, (_, code) => String.fromCharCode(code))

// Returns the decoded `srcdoc` of the lesson frame that `html` holds, or null when it holds no lesson frame.
function frameSrcdoc(html) {
  const frame = html.match(/^<iframe class="lesson-frame" sandbox="allow-scripts" srcdoc="([^"]*)"><\/iframe>$/)
  return frame === null ? null : decodeHtml(frame[1])
}

// Returns a dashboard that shows `path` of a lesson session over `lessonFiles`, the URLs it posts, and the stub of its lesson frame.
async function lessonApp(path) {
  const api = fileApi({ ...lessonFiles })
  const posts = []
  const app = dashboard({
    fetcher: (url, options = {}) => {
      if (options.method !== 'POST') return api.fetcher(url, options)
      posts.push(url)
      return response('', true, { status: 204 })
    },
  })

  app.context.session = lessonSession('lesson')
  app.run('state.sessions = [session]')
  app.context.location.hash = app.run(`fileHref(session, ${JSON.stringify(path)})`)
  app.run('render()')
  await settle()

  const view = app.elements.get('view')
  const frame = { contentWindow: {} }
  view.querySelector = (selector) => (selector === 'iframe.lesson-frame' && frameSrcdoc(view.innerHTML) !== null ? frame : null)
  return { app, api, posts, frame }
}

// Posts `data` from `source` to the board window of `app`.
function postToBoard(app, source, data) {
  app.window.dispatch('message', { source, data })
}

test('lessonSrcdoc puts base and the bridge in head', () => {
  const app = dashboard()
  const srcdoc = (text) => app.run(`lessonSrcdoc(${JSON.stringify(text)}, ${JSON.stringify(lessonBase)}, ${JSON.stringify(lessonRoot)})`)

  const page = srcdoc('<html><head><title>x</title></head><body></body></html>')
  assert.ok(page.startsWith(`<html><head><base href="${lessonBase}"><script>(function lessonBridge(`), page)
  assert.ok(page.endsWith('</script><title>x</title></head><body></body></html>'), page)
  assert.ok(page.includes(`})(${JSON.stringify(lessonRoot)}, ${JSON.stringify(app.run('CITATION.source'))}, ["java","scala",`), page)
  assert.equal(page.match(/<\/script>/g).length, 1)

  assert.ok(srcdoc('<HEAD lang="en"><title>x</title>').startsWith(`<HEAD lang="en"><base href="${lessonBase}"><script>`))
  assert.ok(srcdoc('<!DOCTYPE html><p>x</p>').startsWith(`<!DOCTYPE html><base href="${lessonBase}"><script>`))
  assert.ok(srcdoc('<p>no head</p>').startsWith('<base '))
  assert.ok(srcdoc('<header>x</header>').startsWith('<base '))
})

test('sessionPathOf keeps paths inside the session', () => {
  const app = dashboard()
  const pathOf = (url) => app.run(`sessionPathOf(${JSON.stringify(url)}, ${JSON.stringify(lessonRoot)})`)

  assert.equal(pathOf(`${lessonRoot}lessons/0002-b.html`), 'lessons/0002-b.html')
  assert.equal(pathOf(`${lessonRoot}lessons/0002-b.html?x=1#q`), 'lessons/0002-b.html')
  assert.equal(pathOf('http://h/api/file/o/r/b/other/x.html'), null)
  assert.equal(pathOf('https://opentelemetry.io/'), null)
  assert.equal(pathOf(`${lessonRoot}.hidden/x.html`), null)
  assert.equal(pathOf(lessonRoot), null)

  for (const path of ['index.html', 'lessons/0001-a.html', 'assets/course.css']) {
    assert.equal(app.run(`isSessionPath(${JSON.stringify(path)})`), true, path)
  }
  for (const path of ['', '/x.html', '../x.html', 'a/../x.html', './x.html', 'a//x.html', 'a/', 'a\\x.html', 'a\0x.html', 7, null]) {
    assert.equal(app.run(`isSessionPath(${JSON.stringify(path)})`), false, String(path))
  }
})

test('an html file renders in a sandboxed frame', async () => {
  const { app } = await lessonApp('lessons/0001-a.html')
  const view = app.elements.get('view').innerHTML
  const srcdoc = frameSrcdoc(view)

  assert.ok(srcdoc !== null, view)
  assert.equal(view.match(/<iframe/g).length, 1)
  assert.ok(srcdoc.startsWith('<html><head><base href="http://127.0.0.1:8731/api/file/o/r/main/s/lessons/"><script>(function lessonBridge('), srcdoc)
  assert.ok(srcdoc.includes('})("http://127.0.0.1:8731/api/file/o/r/main/s/", '), srcdoc)
  assert.ok(srcdoc.endsWith('</script><title>A</title></head><body><p>See app/a.rs:12</p></body></html>'), srcdoc)

  assert.equal(app.run('dirOf("lessons/a.html")'), 'lessons/')
  assert.equal(app.run('dirOf("index.html")'), '')
  assert.deepEqual(plain(app.run('lessonFrame(session, "index.html")')), {
    root: 'http://127.0.0.1:8731/api/file/o/r/main/s/',
    baseHref: 'http://127.0.0.1:8731/api/file/o/r/main/s/',
  })
  assert.match(html, /#view:has\(\.lesson-frame\) \{ padding: 0; \}/)
})

test('the same html text keeps the frame', async () => {
  const { app, api } = await lessonApp('lessons/0001-a.html')
  const writes = countHtmlWrites(app, 'view')

  app.run('render()')
  await settle()
  assert.equal(writes.count, 0)

  api.touch('lessons/0001-a.html', '<p>Changed</p>')
  app.run('render()')
  await settle()
  assert.equal(writes.count, 1)
  assert.match(frameSrcdoc(app.elements.get('view').innerHTML), /<p>Changed<\/p>$/)
})

test('a lesson open message opens the file', async () => {
  const { app, frame } = await lessonApp('lessons/0001-a.html')
  const href = (path) => app.run(`fileHref(session, ${JSON.stringify(path)})`)

  postToBoard(app, frame.contentWindow, { kind: 'open', path: 'index.html' })
  assert.equal(app.context.location.hash, href('index.html'))
  app.window.dispatch('hashchange')
  await settle()
  assert.match(frameSrcdoc(app.elements.get('view').innerHTML), /<h1>Track<\/h1>/)
  assert.equal(app.run('sessionView.selected'), 0)

  postToBoard(app, frame.contentWindow, { kind: 'open', path: 'lessons/0002-b.html' })
  assert.equal(app.context.location.hash, href('lessons/0002-b.html'))
  app.window.dispatch('hashchange')
  await settle()
  assert.equal(app.elements.get('view').innerHTML, '')
  assert.notEqual(app.elements.get('modal').open, true)
})

test('a lesson cite message opens the editor', async () => {
  const { app, posts, frame } = await lessonApp('lessons/0001-a.html')

  postToBoard(app, frame.contentWindow, { kind: 'cite', path: 'app/a.rs', line: '12', meta: false })
  postToBoard(app, frame.contentWindow, { kind: 'cite', path: 'app/a.rs', line: '12', meta: true })
  postToBoard(app, frame.contentWindow, { kind: 'cite', path: 'app/b.rs' })
  postToBoard(app, frame.contentWindow, { kind: 'cite', path: 'app/b.rs', line: '3&file=x' })
  await settle()

  assert.deepEqual(posts, [
    'api/open/zed/o/r/main/s?file=app%2Fa.rs&line=12',
    'api/open/intellij/o/r/main/s?file=app%2Fa.rs&line=12',
    'api/open/zed/o/r/main/s?file=app%2Fb.rs',
    'api/open/zed/o/r/main/s?file=app%2Fb.rs',
  ])
})

test('foreign lesson messages are ignored', async () => {
  const { app, posts, frame } = await lessonApp('lessons/0001-a.html')
  const hash = app.context.location.hash
  const calls = app.calls.length
  const open = { kind: 'open', path: 'index.html' }

  postToBoard(app, {}, open)
  postToBoard(app, app.window, open)
  postToBoard(app, null, open)
  for (const data of [
    { kind: 'external', url: 'https://example.org/' },
    { kind: 'open', path: '../x.html' },
    { kind: 'open', path: '/x.html' },
    { kind: 'open', path: 'lessons/./x.html' },
    { kind: 'cite', path: 7 },
    'open',
    null,
  ]) {
    postToBoard(app, frame.contentWindow, data)
  }

  const stale = frame.contentWindow
  frame.contentWindow = {}
  postToBoard(app, stale, open)

  app.elements.get('view').innerHTML = ''
  postToBoard(app, frame.contentWindow, open)
  await settle()

  assert.equal(app.context.location.hash, hash)
  assert.equal(app.calls.length, calls)
  assert.deepEqual(posts, [])
})

// Returns a stub lesson element of `tag` over `children`, with the attributes `attributes`.
function lessonElement(tag, children = [], attributes = {}) {
  const el = {
    nodeType: 1,
    tagName: tag.toUpperCase(),
    className: attributes.class ?? '',
    parentElement: null,
    children,
    dataset: {},
    getAttribute: (name) => attributes[name] ?? null,
    closest: (selector) => (selector.split(',').some((part) => lessonMatches(el, part.trim())) ? el : el.parentElement?.closest(selector) ?? null),
  }
  for (const child of children) child.parentElement = el
  return el
}

// Tells whether the stub element `el` matches `selector`, an optional tag with an optional class and an optional attribute.
function lessonMatches(el, selector) {
  const [, tag, cls, attribute] = selector.match(/^(\w+)?(?:\.([\w-]+))?(?:\[(\w+)\])?$/)
  return (tag === undefined || el.tagName === tag.toUpperCase()) && (cls === undefined || el.className === cls) && (attribute === undefined || el.getAttribute(attribute) !== null)
}

// Returns a stub lesson text node of `text` that records its replacement.
function lessonText(text) {
  return {
    nodeType: 3,
    textContent: text,
    parentElement: null,
    replaced: null,
    replaceWith(...nodes) { this.replaced = nodes },
  }
}

// Runs the bridge script of the board in a fresh context over a lesson whose body holds `children`, and returns its click listeners, its posts and its scrolls.
function runBridge(children) {
  const board = dashboard()
  const srcdoc = board.run(`lessonSrcdoc('', ${JSON.stringify(lessonBase)}, ${JSON.stringify(lessonRoot)})`)
  const script = srcdoc.match(/<script>([\s\S]*)<\/script>/)[1]

  const listeners = []
  const posts = []
  const scrolls = []
  const body = lessonElement('body', children)
  const document = {
    readyState: 'complete',
    baseURI: lessonBase,
    body,
    createTreeWalker: (root) => {
      const nodes = []
      const visit = (node) => {
        for (const child of node.children ?? []) {
          nodes.push(child)
          visit(child)
        }
      }
      visit(root)
      return { nextNode: () => nodes.shift() ?? null }
    },
    createElement: (tag) => lessonElement(tag),
    createTextNode: (text) => lessonText(text),
    addEventListener: (type, listener, capture) => listeners.push({ type, listener, capture }),
    getElementById: (id) => ({ scrollIntoView: () => scrolls.push(id) }),
  }

  const context = vm.createContext({
    document,
    Node: { TEXT_NODE: 3 },
    URL,
    parent: { postMessage: (message, origin) => posts.push({ message: plain(message), origin }) },
  })
  vm.runInContext(script, context, { filename: 'lesson.html' })
  return { listeners, posts, scrolls }
}

// Clicks `target` through the click listener of the bridge, and returns true when the bridge prevented the default.
function clickInLesson(bridge, target, modifiers = {}) {
  let prevented = false
  const click = bridge.listeners.find(({ type }) => type === 'click')
  click.listener({ target, metaKey: false, ...modifiers, preventDefault: () => { prevented = true } })
  return prevented
}

test('the bridge runs on its parameters alone', () => {
  const bridge = runBridge([lessonElement('p')])

  assert.deepEqual(bridge.listeners.map(({ type, capture }) => [type, capture]), [['click', true]])
  assert.deepEqual(bridge.posts, [])
})

test('the bridge links citations outside links only', () => {
  const inCode = lessonText('see app/a.rs:12')
  const inLink = lessonText('app/b.rs:3')
  const inScript = lessonText('app/c.rs:4')
  const plainText = lessonText('no citation here')
  runBridge([
    lessonElement('p', [lessonElement('code', [inCode])]),
    lessonElement('a', [inLink], { href: '#x' }),
    lessonElement('script', [inScript]),
    lessonElement('p', [plainText]),
  ])

  assert.equal(inLink.replaced, null)
  assert.equal(inScript.replaced, null)
  assert.equal(plainText.replaced, null)

  const [before, link, after] = inCode.replaced
  assert.equal(before.textContent, 'see ')
  assert.equal(link.tagName, 'A')
  assert.equal(link.className, 'file-ref')
  assert.equal(link.href, '#')
  assert.deepEqual(plain(link.dataset), { file: 'app/a.rs', line: '12' })
  assert.equal(link.textContent, 'app/a.rs:12')
  assert.equal(after.textContent, '')
})

test('the bridge leaves citations in SVG diagrams as text', () => {
  const inLabel = lessonText('reads app/store/src/sessions.rs:166 first')
  const inParagraph = lessonText('see app/a.rs:12')
  runBridge([
    lessonElement('svg', [lessonElement('g', [lessonElement('text', [inLabel])])]),
    lessonElement('p', [inParagraph]),
  ])

  assert.equal(inLabel.replaced, null)
  assert.equal(inParagraph.replaced.length, 3)
})

test('the bridge leaves citations in quiz options as text', () => {
  const inOption = lessonText('app/store/src/sessions.rs:166')
  const inParagraph = lessonText('see app/a.rs:12')
  runBridge([
    lessonElement('div', [lessonElement('ol', [lessonElement('li', [inOption])])], { class: 'quiz' }),
    lessonElement('p', [inParagraph]),
  ])

  assert.equal(inOption.replaced, null)
  assert.equal(inParagraph.replaced.length, 3)
})

test('the bridge posts citation clicks and session link clicks', () => {
  const inCode = lessonText('see app/a.rs:12 and README.md')
  const bridge = runBridge([lessonElement('code', [inCode])])
  const [, cite, , bare] = inCode.replaced

  assert.ok(clickInLesson(bridge, cite))
  assert.ok(clickInLesson(bridge, cite, { metaKey: true }))
  assert.ok(clickInLesson(bridge, bare))

  // Returns a span inside a link to `href`.
  const link = (href) => lessonElement('a', [lessonElement('span')], { href }).children[0]

  assert.ok(clickInLesson(bridge, link('0002-b.html?x=1#q')))
  assert.ok(clickInLesson(bridge, link('../index.html')))
  assert.ok(clickInLesson(bridge, link('#q')))
  assert.equal(clickInLesson(bridge, link('https://opentelemetry.io/')), false)
  assert.equal(clickInLesson(bridge, link('../../other/x.html')), false)
  assert.equal(clickInLesson(bridge, lessonElement('p')), false)

  assert.deepEqual(bridge.posts, [
    { message: { kind: 'cite', path: 'app/a.rs', line: '12', meta: false }, origin: '*' },
    { message: { kind: 'cite', path: 'app/a.rs', line: '12', meta: true }, origin: '*' },
    { message: { kind: 'cite', path: 'README.md', meta: false }, origin: '*' },
    { message: { kind: 'open', path: 'lessons/0002-b.html' }, origin: '*' },
    { message: { kind: 'open', path: 'index.html' }, origin: '*' },
  ])
  assert.deepEqual(bridge.scrolls, ['q'])
})

// Returns the bytes of a `Uint8Array` from any realm, and any other value unchanged.
const bytes = (value) => (Object.prototype.toString.call(value) === '[object Uint8Array]' ? Array.from(value) : value)

// Gives `app` fake xterm, fit addon, socket and resize observer classes, and returns the instances they create.
function terminalStubs(app) {
  const sockets = []
  const terminals = []
  const observers = []
  const { document } = app.context

  // Records what the page writes and focuses, and keeps the handlers it registers. `size` is what the next fit gives.
  class Terminal {
    cols = 80
    rows = 24
    size = { cols: 100, rows: 30 }
    written = []
    cleared = 0
    focused = false
    disposed = false
    fits = 0
    element = null
    handlers = { data: null, binary: null, resize: null, key: null }

    constructor(options) {
      this.options = options
      terminals.push(this)
    }

    loadAddon(addon) { addon.activate(this) }

    open(container) {
      this.element = document.createElement('div')
      container.replaceChildren(this.element)
    }

    write(data) { this.written.push(data) }
    reset() { this.written = [] }
    clear() { this.cleared += 1 }
    focus() { this.focused = true }
    blur() { this.focused = false }
    dispose() { this.disposed = true }
    onData(handler) { this.handlers.data = handler }
    onBinary(handler) { this.handlers.binary = handler }
    onResize(handler) { this.handlers.resize = handler }
    attachCustomKeyEventHandler(handler) { this.handlers.key = handler }
  }

  // Sets its terminal to the terminal's `size`, and calls the resize handler when the size changed.
  class FitAddon {
    activate(terminal) { this.terminal = terminal }

    fit() {
      const terminal = this.terminal
      const { cols, rows } = terminal.size
      terminal.fits += 1
      if (terminal.cols === cols && terminal.rows === rows) return

      terminal.cols = cols
      terminal.rows = rows
      terminal.handlers.resize?.({ cols, rows })
    }
  }

  // Records its URL, binary type, sent frames and close. A test fires its handlers by hand.
  class WebSocket {
    static OPEN = 1
    readyState = 1
    binaryType = 'blob'
    sent = []
    closed = false

    constructor(url) {
      this.url = url
      sockets.push(this)
    }

    send(data) { this.sent.push(data) }

    close() {
      this.closed = true
      this.readyState = 3
    }
  }

  // Records its target and its callback. A test calls the callback by hand.
  class ResizeObserver {
    target = null
    disconnected = false

    constructor(callback) {
      this.callback = callback
      observers.push(this)
    }

    observe(target) { this.target = target }
    disconnect() { this.disconnected = true }
  }

  app.context.location.host = '127.0.0.1:8731'
  Object.assign(app.context, {
    Terminal,
    FitAddon: { FitAddon },
    WebSocket,
    ResizeObserver,
    TextEncoder,
  })
  return { sockets, terminals, observers }
}

const mainPath = '/s/o/r/main'
const worktreePath = "/s/o/r/work tree's"
const encodedWorktree = "%2Fs%2Fo%2Fr%2Fwork%20tree's"
const worktreeRepos = {
  error: null,
  repos: [
    {
      org: 'o',
      repo: 'r',
      path: mainPath,
      error: null,
      worktrees: [
        { path: mainPath, branch: 'main', head: null },
        { path: worktreePath, branch: 'feature', head: null },
      ],
    },
  ],
}

// The repos of `worktreeRepos` as `api/repos` lists them: without the main checkout among `worktrees`.
const linkedRepos = { error: null, repos: [{ ...worktreeRepos.repos[0], worktrees: [worktreeRepos.repos[0].worktrees[1]] }] }

// Returns the hash of the worktree page of `path`.
const worktreeHashOf = (path) => `#/worktree/${encodeURIComponent(path)}`

// Returns a session `id` of `o/r` in the worktree `worktree`.
const sessionAt = (id, worktree) => ({ ...session, org: 'o', repo: 'r', id, dir: `api/file/o/r/main/${id}/`, worktree })

// Returns a dashboard on the worktree page of `path` after one poll of an api that lists `sessions`, answers `api/repos` with `reposReply()`, `api/terminals` with `terminalsReply()`,
// each post with `postReply()` and `api/github` with `githubReply()`, with fake terminal classes, the instances they create and the URLs it posts.
async function worktreeApp(
  path = worktreePath,
  sessions = [],
  reposReply = () => response(JSON.stringify(worktreeRepos)),
  terminalsReply = () => response('', false, { status: 404 }),
  postReply = () => response('', true, { status: 204 }),
  githubReply = () => response('', false, { status: 404 }),
) {
  const posts = []
  const app = dashboard({
    fetcher: (url, options) => {
      if (options?.method === 'POST') {
        posts.push(options.body === undefined ? url : `${url} ${options.body}`)
        return postReply()
      }
      if (url === 'api/repos') return reposReply()
      if (url === 'api/terminals') return terminalsReply()
      if (url === 'api/sessions') return sessionsReply(sessions.map(sessionEntry))
      if (url.startsWith('api/github?')) return githubReply()
      return response('', false, { status: 404 })
    },
  })
  const stubs = terminalStubs(app)
  app.context.location.hash = worktreeHashOf(path)
  await app.run('poll()')
  return { app, posts, ...stubs }
}

// Goes to `hash` as a click on a link does.
function navigate(app, hash) {
  app.context.location.hash = hash
  app.window.dispatch('hashchange')
}

// Goes to the Terminal item of `path` from the shown item of its worktree page.
function toTerminalItem(app, path = worktreePath) {
  navigate(app, worktreeHashOf(path))
}

// Clicks the tab strip button of `action` for the tab `id`.
function clickTab(app, action, id) {
  const button = { dataset: { term: action, tab: String(id) } }
  const target = { closest: (selector) => (selector === 'button[data-term]' ? button : null) }
  app.elements.get('term-tabs').dispatch('click', { target })
}

// Clicks the worktree card button of `action`.
function clickCard(app, action) {
  const button = { dataset: { action } }
  const target = { closest: (selector) => (selector === 'button[data-action]' ? button : null) }
  app.elements.get('worktree-card').dispatch('click', { target })
}

// Returns the terminal tabs of the worktree at `path`.
const tabsOf = (app, path = worktreePath) => Array.from(app.run(`worktreeTerms.get(${JSON.stringify(path)})?.tabs ?? []`))

// Returns the names in the tab strip, with `*` after the selected tab and `!` after a failed one.
const tabNames = (app) => [...app.elements.get('term-tabs').innerHTML.matchAll(/<span class="term-tab( failed)?">\s*<button type="button" class="term-name" data-term="select" data-tab="\d+" aria-pressed="(true|false)">([^<]*)<\/button>/g)]
  .map((match) => `${match[3]}${match[2] === 'true' ? '*' : ''}${match[1] ? '!' : ''}`)

// Returns the elements in the terminal pane of the worktree page.
const shownTerms = (app) => app.elements.get('term-view').children

// Returns the items of the bar `id`, each with its decoded link and its text.
const barLinks = (app, id = 'worktree-bar') => [...app.elements.get(id).innerHTML.matchAll(/<a class="bar-item[^"]*" href="([^"]*)"[^>]*>([\s\S]*?)<\/a>/g)]
  .map((match) => ({ href: unescapeHtml(match[1]), text: textOf(match[2]) }))

// Returns the decoded links of the items of the bar `id` that carry `aria-current`.
const currentBarLinks = (app, id = 'worktree-bar') => [...app.elements.get(id).innerHTML.matchAll(/href="([^"]*)" aria-current="page"/g)]
  .map((match) => unescapeHtml(match[1]))

// Returns the element ids in the markup of the shown page.
const pageIds = (app) => [...app.elements.get('page').innerHTML.matchAll(/ id="([^"]+)"/g)].map((match) => match[1])

test('the bar lists the Terminal item while the worktree has tabs, then the sessions of the worktree', async () => {
  const sessions = [
    sessionAt('s1', worktreePath),
    { ...sessionAt('s2', `${worktreePath}/`), flow: 'review', stage: 'verify' },
    sessionAt('s3', mainPath),
  ]
  const { app } = await worktreeApp(worktreePath, sessions)
  const sessionLinks = [
    { href: '#/o/r/main/s1', text: 's1 build implement' },
    { href: '#/o/r/main/s2', text: 's2 review verify' },
  ]
  const links = [{ href: worktreeHashOf(worktreePath), text: '▣ Terminal' }, ...sessionLinks]

  assert.deepEqual(barLinks(app), sessionLinks)
  assert.deepEqual(currentBarLinks(app), ['#/o/r/main/s1'])

  toTerminalItem(app)
  clickTab(app, 'add')
  assert.deepEqual(barLinks(app), links)
  assert.deepEqual(currentBarLinks(app), [worktreeHashOf(worktreePath)])

  navigate(app, '#/o/r/main/s2')
  await settle()
  assert.deepEqual(barLinks(app), links)
  assert.deepEqual(currentBarLinks(app), ['#/o/r/main/s2'])

  sessions[0] = { ...sessions[0], stage: 'blocked', blocked: { stage: 'implement' } }
  await app.run('poll()')
  await settle()
  assert.match(app.elements.get('worktree-bar').innerHTML, /<a class="bar-item blocked" href="#\/o\/r\/main\/s1">/)
  assert.match(app.elements.get('worktree-bar').innerHTML, /<a class="bar-item" href="#\/o\/r\/main\/s2" aria-current="page">/)
})

test('the Terminal item shows the tab strip at full width', async () => {
  const { app } = await worktreeApp(worktreePath, [sessionAt('s1', worktreePath)])
  toTerminalItem(app)

  assert.deepEqual(pageIds(app), ['worktree-card', 'worktree-bar', 'term-tabs', 'term-view'])
  assert.match(app.elements.get('page').innerHTML, /<div class="session-page terminal-item">/)
  assert.match(app.elements.get('term-tabs').innerHTML, /<button type="button" class="term-add" data-term="add" title="[^"]*">\+<\/button>/)
  assert.match(html, /\.session-page\.terminal-item \{\s*grid-template-columns: minmax\(0, 1fr\);\s*grid-template-rows: auto auto minmax\(0, 1fr\);\s*\}/)
})

test('a session item shows its strip, timeline and viewer', async () => {
  const { app } = await worktreeApp(worktreePath, [sessionAt('s1', worktreePath)])
  navigate(app, '#/o/r/main/s1')
  await settle()

  assert.deepEqual(pageIds(app), ['worktree-card', 'worktree-bar', 'session-card', 'timeline-pane', 'timeline', 'splitter', 'viewer-head', 'view'])
  assert.match(app.elements.get('page').innerHTML, /<div class="session-page">/)

  const strip = app.elements.get('session-card').innerHTML
  assert.equal(textOf(strip), 'build default implement')
  assert.deepEqual([...strip.matchAll(/data-action="([^"]*)"/g)].map((match) => match[1]), ['archive'])

  const card = app.elements.get('worktree-card').innerHTML
  assert.equal(textOf(card), "o/r o/r/work tree's feature")
  assert.deepEqual([...card.matchAll(/data-action="([^"]*)"/g)].map((match) => match[1]), ['lazygit', 'iterm', 'zed', 'intellij', 'github'])

  for (const part of ['session-bar', 'worktree-bar', 'session-strip']) {
    assert.match(html, new RegExp(`\\.${part} \\{[^}]*grid-column: 1 / -1;`), part)
  }
})

test('switching items parks the terminal and keeps it running', async () => {
  const { app, sockets } = await worktreeApp(worktreePath, [sessionAt('s1', worktreePath)])
  toTerminalItem(app)
  clickTab(app, 'add')
  const [tab] = tabsOf(app)

  navigate(app, '#/o/r/main/s1')
  await settle()
  assert.deepEqual(app.elements.get('term-store').children, [tab.el])
  assert.equal(sockets[0].closed, false)

  navigate(app, worktreeHashOf(worktreePath))
  assert.deepEqual(shownTerms(app), [tab.el])
  assert.deepEqual(tabNames(app), ['shell 1*'])
  assert.equal(sockets.length, 1)
})

test('a session on an unlisted worktree renders the page with the reason', async () => {
  const gone = '/s/o/r/gone'
  const { app } = await worktreeApp(worktreePath, [sessionAt('s1', gone)])
  navigate(app, '#/o/r/main/s1')
  await settle()

  assert.deepEqual(barLinks(app), [{ href: '#/o/r/main/s1', text: 's1 build implement' }])
  assert.equal(textOf(app.elements.get('worktree-card').innerHTML), `${gone} not a configured worktree`)
  assert.ok(pageIds(app).includes('timeline'))

  navigate(app, worktreeHashOf(gone))
  assert.deepEqual(pageIds(app), ['worktree-card', 'worktree-bar', 'term-tabs', 'term-view'])
  assert.deepEqual(currentBarLinks(app), [])
  assert.equal(textOf(app.elements.get('term-tabs').innerHTML), 'not a configured worktree')
})

test('a session without a worktree renders its page', async () => {
  for (const shown of [session, { ...session, worktree: '' }]) {
    const other = { ...shown, org: 'other', id: 'other', dir: 'api/file/other/repo/main/other/' }
    const { app } = await worktreeApp(worktreePath, [shown, other])
    navigate(app, '#/org/repo/main/session')
    await settle()

    assert.deepEqual(barLinks(app), [{ href: '#/org/repo/main/session', text: 'session build implement' }])
    assert.deepEqual(currentBarLinks(app), ['#/org/repo/main/session'])
    assert.doesNotMatch(app.elements.get('worktree-bar').innerHTML, /#\/worktree\//)
    assert.ok(pageIds(app).includes('timeline'))

    for (const hash of ['#/org/repo/main/session', '#/org/repo/main/session/spec.md']) {
      navigate(app, hash)
      await settle()
      assert.ok(pressBar(app, 'next'))
      assert.ok(pressBar(app, 'previous'))
      assert.equal(app.context.location.hash, hash)
    }

    await archive(app, shown)
    assert.equal(app.context.location.hash, '#/')
  }
})

test('switching items with unsaved changes asks to discard them', async () => {
  const app = dashboard({ fetcher: fileApi({ 'spec.md': '# Spec\n' }).fetcher })
  terminalStubs(app)
  app.context.session = { ...editSession, worktree: worktreePath }
  app.run('state.sessions = [session]')
  const href = app.run('fileHref(session, "spec.md")')
  navigate(app, href)
  await settle()

  press(app, 'w')
  editor(app).value = '# Typed\n'
  navigate(app, worktreeHashOf(worktreePath))
  assert.equal(app.elements.get('modal').open, true)
  assert.equal(app.elements.get('modal-text').textContent, 'Discard your changes?')

  closeModal(app, 'cancel')
  await settle()
  assert.equal(app.context.location.hash, href)
  assert.equal(app.run('editing.editor.value()'), '# Typed\n')
  assert.ok(pageIds(app).includes('view'))
})

test('the worktree buttons show their keys', async () => {
  const { app } = await worktreeApp()

  const card = app.elements.get('worktree-card').innerHTML
  assert.deepEqual([...card.matchAll(/data-action="([^"]*)" title="([^"]*)"/g)].map((match) => `${match[1]}: ${match[2]}`), [
    'lazygit: Open lazygit in a tab (g)',
    'iterm: Open in iTerm',
    'zed: Open in Zed (e)',
    'intellij: Open in IntelliJ (i)',
    'github: Open on GitHub (o). ⌘-click: show the GitHub item (⌘G)',
  ])
  assert.match(app.elements.get('term-tabs').innerHTML, /<button type="button" class="term-add" data-term="add" title="Open a shell \(t\)">\+<\/button>/)
})

test('plus opens a shell tab on the terminal route', async () => {
  const { app, sockets, terminals } = await worktreeApp()

  clickTab(app, 'add')
  const [first] = tabsOf(app)
  assert.equal(sockets.length, 1)
  assert.equal(sockets[0].url, `ws://127.0.0.1:8731/api/terminal?path=${encodedWorktree}&program=shell&name=shell%201&cols=100&rows=30`)
  assert.equal(sockets[0].binaryType, 'arraybuffer')
  assert.deepEqual(tabNames(app), ['shell 1*'])
  assert.deepEqual(shownTerms(app), [first.el])
  assert.equal(terminals[0].element.parentElement, first.el)
  assert.equal(terminals[0].focused, true)
  assert.equal(terminals[0].options.theme, app.run('TERMINAL_THEME'))

  clickTab(app, 'add')
  const [, second] = tabsOf(app)
  assert.equal(sockets[1].url, `ws://127.0.0.1:8731/api/terminal?path=${encodedWorktree}&program=shell&name=shell%202&cols=100&rows=30`)
  assert.deepEqual(tabNames(app), ['shell 1', 'shell 2*'])
  assert.deepEqual(shownTerms(app), [second.el])
  assert.equal(first.el.parentElement, app.elements.get('term-store'))

  const view = app.elements.get('term-view')
  await app.run('poll()')
  assert.equal(app.elements.get('term-view'), view, 'a poll keeps the page')
  assert.deepEqual(shownTerms(app), [second.el])
})

test('the lazygit button opens a lazygit tab', async () => {
  const { app, sockets } = await worktreeApp()

  clickCard(app, 'lazygit')
  assert.equal(sockets.length, 1)
  assert.equal(sockets[0].url, `ws://127.0.0.1:8731/api/terminal?path=${encodedWorktree}&program=lazygit&name=lazygit&cols=100&rows=30`)
  assert.deepEqual(tabNames(app), ['lazygit*'])

  clickTab(app, 'add')
  assert.deepEqual(tabNames(app), ['lazygit', 'shell 1*'])
})

test('closing a tab closes its socket', async () => {
  const { app, sockets, terminals, observers } = await worktreeApp()
  clickTab(app, 'add')
  clickTab(app, 'add')
  const [first, second] = tabsOf(app)

  clickTab(app, 'close', second.id)
  assert.equal(sockets[1].closed, true)
  assert.equal(sockets[1].onclose, null)
  assert.equal(terminals[1].disposed, true)
  assert.equal(observers[1].disconnected, true)
  assert.equal(second.el.parentElement, null)
  assert.equal(sockets[0].closed, false)
  assert.deepEqual(tabNames(app), ['shell 1*'])
  assert.deepEqual(shownTerms(app), [first.el])

  clickTab(app, 'close', first.id)
  assert.equal(sockets[0].closed, true)
  assert.deepEqual(tabNames(app), [])
  assert.deepEqual(shownTerms(app), [])

  clickTab(app, 'add')
  assert.deepEqual(tabNames(app), ['shell 3*'])
})

test('program exit closes its tab', async () => {
  const { app, sockets, terminals } = await worktreeApp()
  clickTab(app, 'add')
  clickTab(app, 'add')
  const [first] = tabsOf(app)

  sockets[1].onclose({ code: 1000, reason: '' })
  assert.equal(terminals[1].disposed, true)
  assert.deepEqual(tabNames(app), ['shell 1*'])
  assert.deepEqual(shownTerms(app), [first.el])
  assert.equal(app.elements.get('modal').open, undefined)
})

test('a failed start keeps the tab with the reason', async () => {
  const { app, sockets, terminals } = await worktreeApp()
  clickTab(app, 'add')
  const [first] = tabsOf(app)

  sockets[0].onclose({ code: 1011, reason: 'not a configured worktree' })
  assert.equal(first.failed, 'not a configured worktree')
  assert.equal(terminals[0].disposed, false)
  assert.ok(terminals[0].written.some((data) => String(data).includes('not a configured worktree')), terminals[0].written.join())
  assert.deepEqual(tabNames(app), ['shell 1*!'])
  assert.deepEqual(shownTerms(app), [first.el])
  assert.equal(app.elements.get('modal').open, undefined)

  clickTab(app, 'add')
  sockets[1].onclose({ code: 1006, reason: '' })
  assert.equal(tabsOf(app)[1].failed, 'the connection closed')

  clickTab(app, 'close', first.id)
  assert.deepEqual(tabNames(app), ['shell 2*!'])
})

test('terminals survive leaving and returning', async () => {
  const at = { ...session, org: 'o', repo: 'r', id: 's1', dir: 'api/file/o/r/main/s1/', worktree: worktreePath }
  const { app, sockets, terminals } = await worktreeApp(worktreePath, [at])
  toTerminalItem(app)
  clickTab(app, 'add')
  clickTab(app, 'add')
  const [first, second] = tabsOf(app)
  clickTab(app, 'select', first.id)
  assert.deepEqual(tabNames(app), ['shell 1*', 'shell 2'])

  navigate(app, '#/o/r/main/s1')
  await settle()
  assert.match(app.elements.get('page').innerHTML, /id="timeline-pane"/)
  assert.deepEqual(new Set(app.elements.get('term-store').children), new Set([first.el, second.el]))

  app.run('render()')
  await settle()
  navigate(app, worktreeHashOf(worktreePath))
  assert.equal(terminals.length, 2)
  assert.deepEqual(tabsOf(app).map((tab) => tab.term), terminals)
  assert.deepEqual(sockets.map((socket) => socket.closed), [false, false])
  assert.deepEqual(terminals.map((terminal) => terminal.disposed), [false, false])
  assert.deepEqual(tabNames(app), ['shell 1*', 'shell 2'])
  assert.deepEqual(shownTerms(app), [first.el])
  assert.deepEqual(app.elements.get('term-store').children, [second.el])
})

test('each worktree keeps its own tabs', async () => {
  const { app, sockets } = await worktreeApp()
  clickTab(app, 'add')
  clickTab(app, 'add')
  const own = tabsOf(app)

  navigate(app, worktreeHashOf(mainPath))
  assert.deepEqual(tabNames(app), [])
  assert.deepEqual(shownTerms(app), [])

  clickTab(app, 'add')
  const [other] = tabsOf(app, mainPath)
  assert.equal(sockets[2].url, 'ws://127.0.0.1:8731/api/terminal?path=%2Fs%2Fo%2Fr%2Fmain&program=shell&name=shell%201&cols=100&rows=30')
  assert.deepEqual(tabNames(app), ['shell 1*'])
  assert.deepEqual(shownTerms(app), [other.el])

  navigate(app, worktreeHashOf(worktreePath))
  assert.deepEqual(tabNames(app), ['shell 1', 'shell 2*'])
  assert.deepEqual(shownTerms(app), [own[1].el])
  assert.equal(other.el.parentElement, app.elements.get('term-store'))
  assert.deepEqual(sockets.map((socket) => socket.closed), [false, false, false])
})

// Returns a reply to `api/terminals` that lists `terminals`.
const terminalsReply = (terminals) => response(JSON.stringify({ terminals }))

// Returns `worktreeApp()` whose server runs the terminals the array `running` holds at each poll.
const runningApp = (running) => worktreeApp(worktreePath, [], undefined, () => terminalsReply(running))

const shellOnServer = { id: 7, path: worktreePath, program: 'shell', name: 'shell 4' }
const claudeOnServer = { id: 8, path: worktreePath, program: 'claude', name: 'claude' }
const mainOnServer = { id: 9, path: mainPath, program: 'lazygit', name: 'lazygit' }

test('the hello frame gives a tab its server id, and closing the tab kills its terminal', async () => {
  const { app, posts, sockets } = await worktreeApp()
  clickTab(app, 'add')
  const [tab] = tabsOf(app)

  sockets[0].onmessage({ data: '{"id":7}' })
  assert.equal(tab.serverId, 7)

  clickTab(app, 'close', tab.id)
  await settle()
  assert.deepEqual(posts, ['api/terminals/7/kill'])
})

test('program exit or a tab without a server id posts no kill', async () => {
  const { app, posts, sockets } = await worktreeApp()
  clickTab(app, 'add')
  clickTab(app, 'add')
  sockets[1].onmessage({ data: '{"id":7}' })

  sockets[1].onclose({ code: 1000, reason: '' })
  clickTab(app, 'close', tabsOf(app)[0].id)
  await settle()
  assert.deepEqual(posts, [])
})

test('a poll adds a tab for each running terminal and connects only the shown one', async () => {
  const { app, sockets } = await runningApp([shellOnServer, claudeOnServer, mainOnServer])

  assert.deepEqual(tabNames(app), ['shell 4*', 'claude'])
  assert.deepEqual(sockets.map((socket) => socket.url), ['ws://127.0.0.1:8731/api/terminal?id=7&cols=100&rows=30'])

  const [, claude] = tabsOf(app)
  clickTab(app, 'select', claude.id)
  assert.equal(sockets[1].url, 'ws://127.0.0.1:8731/api/terminal?id=8&cols=100&rows=30')
  assert.equal(sockets[0].closed, false)

  clickTab(app, 'add')
  assert.deepEqual(tabNames(app), ['shell 4', 'claude', 'shell 5*'])

  navigate(app, worktreeHashOf(mainPath))
  assert.deepEqual(tabNames(app), ['lazygit*'])
  assert.equal(sockets.at(-1).url, 'ws://127.0.0.1:8731/api/terminal?id=9&cols=100&rows=30')
})

test('a terminal that ended elsewhere leaves its tab without a kill', async () => {
  let running = [shellOnServer, claudeOnServer]
  const { app, posts } = await worktreeApp(worktreePath, [], undefined, () => terminalsReply(running))
  const [, claude] = tabsOf(app)

  running = [shellOnServer]
  await app.run('poll()')
  assert.deepEqual(tabNames(app), ['shell 4*'])
  assert.equal(claude.term.disposed, true)
  assert.deepEqual(posts, [])
})

test('a poll takes the names the server holds', async () => {
  let running = [shellOnServer]
  const { app } = await worktreeApp(worktreePath, [], undefined, () => terminalsReply(running))

  running = [{ ...shellOnServer, name: 'build' }]
  await app.run('poll()')
  assert.deepEqual(tabNames(app), ['build*'])
})

test('a poll adds no tab to a worktree whose new tab waits for its server id', async () => {
  let running = []
  const { app, sockets } = await worktreeApp(worktreePath, [], undefined, () => terminalsReply(running))
  clickTab(app, 'add')

  running = [shellOnServer]
  await app.run('poll()')
  assert.deepEqual(tabNames(app), ['shell 1*'])

  sockets[0].onmessage({ data: JSON.stringify({ id: shellOnServer.id }) })
  await app.run('poll()')
  assert.deepEqual(tabNames(app), ['shell 4*'])
})

test('a take-over leaves the tab to the other window until the tab is selected again', async () => {
  const { app, sockets, terminals } = await runningApp([shellOnServer])
  const [tab] = tabsOf(app)
  terminals[0].write('old output')

  sockets[0].onclose({ code: 4001, reason: 'attached in another window' })
  assert.equal(tab.away, true)
  assert.ok(terminals[0].written.some((data) => String(data).includes('Attached in another window')), terminals[0].written.join())
  assert.equal(tab.failed, null)

  await app.run('poll()')
  assert.equal(sockets.length, 1, 'a poll leaves the terminal to the other window')

  clickTab(app, 'select', tab.id)
  assert.equal(sockets.length, 2)
  assert.equal(sockets[1].url, 'ws://127.0.0.1:8731/api/terminal?id=7&cols=100&rows=30')
  assert.deepEqual(terminals[0].written, [], 'the replay starts on a clean terminal')
})

test('the replay and the live output reach the terminal of an attached tab', async () => {
  const { sockets, terminals } = await runningApp([shellOnServer])

  sockets[0].onmessage({ data: new TextEncoder().encode('kept').buffer })
  assert.deepEqual(terminals[0].written.map((data) => Buffer.from(data).toString()), ['kept'])
})

test('a rename posts the new name for a tab with a server id', async () => {
  const { app, posts } = await runningApp([shellOnServer])

  press(app, 'i', cmd)
  app.elements.get('term-rename').value = 'build'
  pressInRename(app, 'Enter')
  await settle()
  assert.deepEqual(posts, ['api/terminals/7/name build'])
})

test('a shell tab shows the command it runs until a user names it', async () => {
  let running = [{ ...shellOnServer, command: 'claude' }, { ...claudeOnServer, command: 'node' }]
  const { app, posts } = await worktreeApp(worktreePath, [], undefined, () => terminalsReply(running))
  assert.deepEqual(tabNames(app), ['claude*', 'claude'])

  running = [{ ...shellOnServer, command: null }, claudeOnServer]
  await app.run('poll()')
  assert.deepEqual(tabNames(app), ['shell 4*', 'claude'])

  running = [{ ...shellOnServer, name: 'build', renamed: true, command: 'vim' }, claudeOnServer]
  await app.run('poll()')
  assert.deepEqual(tabNames(app), ['build*', 'claude'])

  press(app, 'i', cmd)
  pressInRename(app, 'Enter')
  await settle()
  assert.deepEqual(posts, [], 'an unchanged name posts nothing')
})

test('a polled terminal state reaches its tab', async () => {
  let running = [{ ...shellOnServer, state: 'idle' }]
  const { app } = await worktreeApp(worktreePath, [], undefined, () => terminalsReply(running))
  const [tab] = tabsOf(app)
  assert.equal(tab.state, 'idle')

  running = [{ ...shellOnServer, state: 'asleep' }]
  await app.run('poll()')
  assert.equal(tab.state, 'busy', 'an unknown state is busy')

  clickTab(app, 'add')
  assert.equal(tabsOf(app)[1].state, 'busy', 'a new tab is busy')
})

test('a shown tab in attention posts seen and turns idle', async () => {
  const { app, posts } = await runningApp([{ ...shellOnServer, state: 'attention' }])
  await settle()

  assert.deepEqual(posts, ['api/terminals/7/seen'])
  assert.equal(tabsOf(app)[0].state, 'idle')
})

test('a hidden tab in attention stays and posts nothing', async () => {
  let running = []
  const { app, posts } = await worktreeApp(worktreePath, [], undefined, () => terminalsReply(running))
  navigate(app, '#/')

  running = [{ ...shellOnServer, state: 'attention' }]
  await app.run('poll()')
  await settle()
  assert.deepEqual(posts, [])
  assert.equal(tabsOf(app)[0].state, 'attention')
})

test("an active tab in attention on another worktree's page stays and posts nothing", async () => {
  const { app, posts } = await runningApp([shellOnServer, { ...mainOnServer, state: 'attention' }])
  await settle()

  const [lazygit] = tabsOf(app, mainPath)
  assert.equal(app.run(`worktreeTerms.get(${JSON.stringify(mainPath)}).active`), lazygit.id)
  assert.deepEqual(posts, [])
  assert.equal(lazygit.state, 'attention')
})

test('a shown tab in an unfocused window stays and posts nothing', async () => {
  let running = []
  const { app, posts } = await worktreeApp(worktreePath, [], undefined, () => terminalsReply(running))
  app.context.document.focused = false

  running = [{ ...shellOnServer, state: 'attention' }]
  await app.run('poll()')
  await settle()
  assert.deepEqual(posts, [])
  assert.equal(tabsOf(app)[0].state, 'attention')
})

test('a shown tab in a hidden document stays and posts nothing', async () => {
  let running = []
  const { app, posts } = await worktreeApp(worktreePath, [], undefined, () => terminalsReply(running))
  app.context.document.visibilityState = 'hidden'

  running = [{ ...shellOnServer, state: 'attention' }]
  await app.run('poll()')
  await settle()
  assert.deepEqual(posts, [])
  assert.equal(tabsOf(app)[0].state, 'attention')
})

test('an away tab in attention stays and posts nothing', async () => {
  let running = [shellOnServer]
  const { app, posts, sockets } = await worktreeApp(worktreePath, [], undefined, () => terminalsReply(running))
  sockets[0].onclose({ code: 4001, reason: 'attached in another window' })

  running = [{ ...shellOnServer, state: 'attention' }]
  await app.run('poll()')
  await settle()
  assert.deepEqual(posts, [])
  assert.equal(tabsOf(app)[0].state, 'attention')
})

test('a failed tab in attention stays and posts nothing', async () => {
  let running = [shellOnServer]
  const { app, posts, sockets } = await worktreeApp(worktreePath, [], undefined, () => terminalsReply(running))
  sockets[0].onclose({ code: 1006, reason: '' })

  running = [{ ...shellOnServer, state: 'attention' }]
  await app.run('poll()')
  await settle()
  assert.deepEqual(posts, [])
  assert.equal(tabsOf(app)[0].state, 'attention')
})

test('selecting a tab in attention posts seen', async () => {
  const { app, posts } = await runningApp([shellOnServer, { ...claudeOnServer, state: 'attention' }])
  const [, claude] = tabsOf(app)
  await settle()
  assert.deepEqual(posts, [], 'a tab that is not active stays')

  clickTab(app, 'select', claude.id)
  await settle()
  assert.deepEqual(posts, ['api/terminals/8/seen'])
  assert.equal(claude.state, 'idle')
})

test('opening the worktree page posts seen for its active tab in attention', async () => {
  let running = []
  const { app, posts } = await worktreeApp(worktreePath, [], undefined, () => terminalsReply(running))
  navigate(app, '#/')
  running = [{ ...shellOnServer, state: 'attention' }]
  await app.run('poll()')

  navigate(app, worktreeHashOf(worktreePath))
  await settle()
  assert.deepEqual(posts, ['api/terminals/7/seen'])
  assert.equal(tabsOf(app)[0].state, 'idle')
})

test('the window focus posts seen for the shown tab in attention', async () => {
  let running = []
  const { app, posts } = await worktreeApp(worktreePath, [], undefined, () => terminalsReply(running))
  app.context.document.focused = false
  running = [{ ...shellOnServer, state: 'attention' }]
  await app.run('poll()')

  app.context.document.focused = true
  app.window.dispatch('focus')
  await settle()
  assert.deepEqual(posts, ['api/terminals/7/seen'])
  assert.equal(tabsOf(app)[0].state, 'idle')
})

test('a seen post that gets 404 tells nothing', async () => {
  const running = () => terminalsReply([{ ...shellOnServer, state: 'attention' }])
  const { app, posts } = await worktreeApp(worktreePath, [], undefined, running, () => response('no such terminal', false, { status: 404 }))
  await settle()

  assert.deepEqual(posts, ['api/terminals/7/seen'])
  assert.notEqual(app.elements.get('modal').open, true)
})

test('a seen post that fails tells nothing', async () => {
  const running = () => terminalsReply([{ ...shellOnServer, state: 'attention' }])
  const { app, posts } = await worktreeApp(worktreePath, [], undefined, running, () => response('boom', false))
  await settle()

  assert.deepEqual(posts, ['api/terminals/7/seen'])
  assert.notEqual(app.elements.get('modal').open, true)
})

const codexOnServer = { id: 10, path: worktreePath, program: 'codex', name: 'codex' }

// Returns the state of the worktree at `path`.
const worktreeStateOf = (app, path = worktreePath) => app.run(`worktreeState(${JSON.stringify(path)})`)

test('the worktree state takes attention over busy over idle', async () => {
  let running = [{ ...shellOnServer, state: 'idle' }, { ...claudeOnServer, state: 'busy' }]
  const { app } = await worktreeApp(worktreePath, [], undefined, () => terminalsReply(running))
  navigate(app, '#/')
  assert.equal(worktreeStateOf(app), 'busy')
  assert.equal(app.run('anyAttention()'), false)

  running = [...running, { ...codexOnServer, state: 'attention' }]
  await app.run('poll()')
  assert.equal(worktreeStateOf(app), 'attention')
  assert.equal(app.run('anyAttention()'), true)

  running = [{ ...shellOnServer, state: 'idle' }, { ...claudeOnServer, state: 'idle' }]
  await app.run('poll()')
  assert.equal(worktreeStateOf(app), 'idle')
  assert.equal(app.run('anyAttention()'), false)

  running = []
  await app.run('poll()')
  assert.equal(worktreeStateOf(app), null)
  assert.equal(worktreeStateOf(app, mainPath), null)
})

// Returns each tab of the tab strip as its name and the markup of its dot, or null.
const tabDots = (app) => [...app.elements.get('term-tabs').innerHTML.matchAll(/class="term-name"[^>]*>(<span class="term-dot[^"]*"[^>]*>●<\/span>)?([^<]*)<\/button>/g)]
  .map((match) => [match[2], match[1] ?? null])

test('the tab strip shows a dot for attention and idle, none for busy', async () => {
  const { app } = await runningApp([shellOnServer, { ...claudeOnServer, state: 'attention' }, { ...codexOnServer, state: 'idle' }])

  assert.deepEqual(tabDots(app), [
    ['shell 4', null],
    ['claude', '<span class="term-dot term-attention" title="needs you">●</span>'],
    ['codex', '<span class="term-dot term-idle" title="idle">●</span>'],
  ])
})

test('Shift+Enter sends Escape and Return to a worktree terminal', async () => {
  const { sockets, terminals } = await runningApp([shellOnServer])
  const key = (type, modifiers) => ({ type, key: 'Enter', shiftKey: true, altKey: false, ctrlKey: false, metaKey: false, ...modifiers })

  assert.equal(terminals[0].handlers.key(key('keydown')), false)
  assert.equal(terminals[0].handlers.key(key('keypress')), false)
  assert.deepEqual(sockets[0].sent.map(bytes), [[27, 13]])

  assert.equal(terminals[0].handlers.key(key('keydown', { shiftKey: false })), true)
  assert.equal(sockets[0].sent.length, 1)
})

test('card buttons post to the worktree open route', async () => {
  const { app, posts, sockets } = await worktreeApp()

  for (const tool of ['zed', 'iterm', 'intellij']) clickCard(app, tool)
  await settle()
  assert.deepEqual(posts, ['zed', 'iterm', 'intellij'].map((tool) => `api/open/${tool}?path=${encodedWorktree}`))
  assert.equal(sockets.length, 0)
  assert.equal(app.elements.get('modal').open, undefined)
})

test('an unknown worktree path says so', async () => {
  const { app } = await worktreeApp('/s/o/r')
  assert.equal(pageText(app), 'not a configured worktree')
  assert.doesNotMatch(app.elements.get('page').innerHTML, /term-tabs/)

  const loading = dashboard()
  loading.context.location.hash = worktreeHashOf(worktreePath)
  loading.run('render()')
  assert.equal(pageText(loading), 'loading…')
})

test('a worktree page without tabs shows the repos error', async () => {
  const { app } = await worktreeApp(worktreePath, [], () => response('', false, { status: 500 }))
  assert.equal(pageText(app), '500 api/repos')
  assert.match(app.elements.get('page').innerHTML, /class="config-error"/)
  assert.doesNotMatch(app.elements.get('page').innerHTML, /term-tabs/)
})

test('a config error keeps the terminal tabs and shows the error', async () => {
  const error = 'Cannot read the repos from /h/.jam-factory/config.json: expected value'
  let repos = worktreeRepos
  const { app, sockets, terminals } = await worktreeApp(worktreePath, [], () => response(JSON.stringify(repos)))
  clickTab(app, 'add')
  const [first] = tabsOf(app)
  const view = app.elements.get('term-view')
  const card = () => app.elements.get('worktree-card').innerHTML

  repos = { error, repos: [] }
  await app.run('poll()')
  assert.equal(app.elements.get('term-view'), view)
  assert.deepEqual(tabNames(app), ['shell 1*'])
  assert.deepEqual(shownTerms(app), [first.el])
  assert.equal(sockets[0].closed, false)
  assert.equal(textOf(card()), `/s/o/r/work tree's ${error}`)
  assert.match(card(), /class="config-error"/)
  assert.doesNotMatch(card(), /data-action/)

  repos = worktreeRepos
  await app.run('poll()')
  assert.equal(app.elements.get('term-view'), view)
  assert.deepEqual(shownTerms(app), [first.el])
  assert.equal(terminals[0].focused, true)
  assert.equal(sockets[0].closed, false)
  assert.equal(textOf(card()), "o/r o/r/work tree's feature")
})

test('a removed worktree keeps its open tabs reachable and closable', async () => {
  const [main] = worktreeRepos.repos[0].worktrees
  let repos = worktreeRepos
  const { app, sockets } = await worktreeApp(worktreePath, [], () => response(JSON.stringify(repos)))
  clickTab(app, 'add')
  clickTab(app, 'add')
  const [first, second] = tabsOf(app)

  repos = { error: null, repos: [{ ...worktreeRepos.repos[0], worktrees: [main] }] }
  await app.run('poll()')
  assert.equal(textOf(app.elements.get('worktree-card').innerHTML), "/s/o/r/work tree's not a configured worktree")
  assert.deepEqual(tabNames(app), ['shell 1', 'shell 2*'])
  assert.deepEqual(shownTerms(app), [second.el])

  navigate(app, '#/')
  navigate(app, worktreeHashOf(worktreePath))
  assert.deepEqual(tabNames(app), ['shell 1', 'shell 2*'])
  assert.deepEqual(shownTerms(app), [second.el])

  clickTab(app, 'select', first.id)
  assert.deepEqual(tabNames(app), ['shell 1*', 'shell 2'])
  assert.deepEqual(shownTerms(app), [first.el])

  clickTab(app, 'close', first.id)
  assert.equal(sockets[0].closed, true)
  assert.deepEqual(tabNames(app), ['shell 2*'])

  clickTab(app, 'close', second.id)
  assert.equal(sockets[1].closed, true)
  assert.equal(pageText(app), 'not a configured worktree')
  assert.doesNotMatch(app.elements.get('page').innerHTML, /term-tabs/)
})

test('keys inside a worktree terminal fire no board shortcut', async () => {
  const { app, terminals } = await worktreeApp()
  clickTab(app, 'add')
  const hash = app.context.location.hash

  assert.equal(press(app, 'l', {}, terminals[0].element), false)
  assert.equal(press(app, 'Escape', {}, terminals[0].element), false)
  assert.equal(app.context.location.hash, hash)

  assert.ok(press(app, 'Escape'))
  assert.equal(app.context.location.hash, '#/')
})

test('a font size change resizes the worktree terminals', async () => {
  const { app, sockets, terminals } = await worktreeApp()
  clickTab(app, 'add')

  terminals[0].size = { cols: 120, rows: 36 }
  app.run('stepFontSize(1)')
  assert.equal(terminals[0].options.fontSize, Math.round((18 + 1) * 0.8))
  assert.deepEqual(sockets[0].sent, ['{"cols":120,"rows":36}'])
})

test('Cmd+= and Cmd+- step the terminal font size on the Terminal item and store it', async () => {
  const { app, terminals } = await worktreeApp()
  clickTab(app, 'add')
  assert.equal(app.context.location.hash, worktreeHashOf(worktreePath))

  assert.ok(press(app, '=', { metaKey: true }, terminals[0].element))
  assert.ok(press(app, '=', { metaKey: true }))
  assert.equal(terminals[0].options.fontSize, Math.round(18 * 0.8) + 2)
  assert.equal(app.run('fontSize'), 18)

  assert.ok(press(app, '-', { metaKey: true }))
  assert.equal(terminals[0].options.fontSize, Math.round(18 * 0.8) + 1)
  assert.equal(app.run("localStorage.getItem('jam-board-terminal-font-size')"), String(Math.round(18 * 0.8) + 1))
})

test('a stored terminal font size outlives a board font size change', async () => {
  const { app, terminals } = await worktreeApp()
  clickTab(app, 'add')
  app.run('stepTerminalSize(1)')

  app.run('stepFontSize(2)')
  assert.equal(terminals[0].options.fontSize, Math.round(18 * 0.8) + 1)
})

test('Cmd+= and Cmd+- step the viewer zoom on a session and store it', async () => {
  const { app } = await worktreeApp(worktreePath, [sessionAt('s1', worktreePath)])
  navigate(app, '#/o/r/main/s1')
  await settle()
  const zoom = () => app.context.document.documentElement.style['--viewer-zoom']
  assert.equal(zoom(), '1')

  assert.ok(press(app, '+', { metaKey: true, shiftKey: true }))
  assert.equal(zoom(), '1.1')
  assert.ok(press(app, '-', { metaKey: true }))
  assert.ok(press(app, '-', { metaKey: true }))
  assert.equal(zoom(), '0.9')
  assert.equal(app.run('fontSize'), 18)
  assert.equal(app.run("localStorage.getItem('jam-board-viewer-zoom')"), '0.9')
})

test('Cmd+= steps the board font size on the board pages', () => {
  for (const hash of ['', '#/']) {
    const storage = new Map()
    const app = dashboard({ hash, storage })
    assert.ok(press(app, '=', { metaKey: true }))
    assert.equal(app.run('fontSize'), 19)
    assert.equal(storage.get('jam-board-font-size'), '19')
  }
})

test('the stored tab text sizes come back when the board opens', () => {
  const storage = new Map([['jam-board-terminal-font-size', '20'], ['jam-board-viewer-zoom', '1.25'], ['jam-board-github-zoom', '0.8']])
  const app = dashboard({ storage })

  assert.equal(app.run('terminalFontSize()'), 20)
  assert.equal(app.context.document.documentElement.style['--viewer-zoom'], '1.25')
  assert.equal(app.run('githubZoom'), 0.8)
})

test('stored tab text sizes out of range fall back to the defaults', () => {
  const storage = new Map([['jam-board-terminal-font-size', '99'], ['jam-board-viewer-zoom', '1.3'], ['jam-board-github-zoom', 'big']])
  const app = dashboard({ storage })

  assert.equal(app.run('terminalFontSize()'), Math.round(18 * 0.8))
  assert.equal(app.context.document.documentElement.style['--viewer-zoom'], '1')
  assert.equal(app.run('githubZoom'), 1)
})

test('the zoom stops at the first and the last level', () => {
  const app = dashboard()
  assert.equal(app.run('stepZoom(2, 1)'), 2)
  assert.equal(app.run('stepZoom(0.5, -1)'), 0.5)
  assert.equal(app.run('stepZoom(1, 1)'), 1.1)
})

test('the app leaves Cmd+= and Cmd+- to its menu', () => {
  const app = dashboard({ tauri: { core: { invoke: async () => {} } } })

  assert.equal(press(app, '=', { metaKey: true }), false)
  assert.equal(press(app, '-', { metaKey: true }), false)
  assert.equal(app.run('fontSize'), 18)
})

test('worktree terminals keep the text size keys', async () => {
  const { app, terminals } = await worktreeApp()
  clickTab(app, 'add')
  const { key } = terminals[0].handlers
  const event = (name, modifiers = {}) => ({ key: name, metaKey: true, ctrlKey: false, altKey: false, shiftKey: false, ...modifiers })

  assert.equal(key(event('=')), false)
  assert.equal(key(event('+', { shiftKey: true })), false)
  assert.equal(key(event('-')), false)
  assert.equal(key(event('-', { metaKey: false })), true)
})

const zoomKeys = { metaKey: true, shiftKey: true }

test('Shift+Cmd+K zooms the worktree terminal in and Shift+Cmd+J zooms it out', async () => {
  for (const [zoomIn, zoomOut] of [['K', 'J'], ['k', 'j']]) {
    for (const inside of [true, false]) {
      const { app, terminals } = await worktreeApp()
      clickTab(app, 'add')
      const [xterm] = terminals
      const page = app.elements.get('session-page')
      const target = inside ? xterm.element : undefined
      const fits = xterm.fits

      xterm.blur()
      assert.ok(press(app, zoomIn, zoomKeys, target), `${zoomIn} is taken`)
      assert.equal(page.classList.contains('zoomed'), true)
      assert.equal(xterm.fits, fits + 1)
      assert.equal(xterm.focused, true)

      xterm.blur()
      assert.ok(press(app, zoomOut, zoomKeys, target), `${zoomOut} is taken`)
      assert.equal(page.classList.contains('zoomed'), false)
      assert.equal(xterm.fits, fits + 2)
      assert.equal(xterm.focused, true)
    }
  }
})

test('the zoom keys do nothing on a worktree page without tabs', async () => {
  const { app } = await worktreeApp()
  const page = app.elements.get('session-page')

  assert.equal(press(app, 'K', zoomKeys), false)
  assert.equal(page.classList.contains('zoomed'), false)
})

test('closing a tab keeps the zoom until the last one', async () => {
  const { app } = await worktreeApp()
  clickTab(app, 'add')
  clickTab(app, 'add')
  const [first, second] = tabsOf(app)
  const page = app.elements.get('session-page')
  assert.ok(press(app, 'K', zoomKeys))

  clickTab(app, 'close', second.id)
  assert.equal(page.classList.contains('zoomed'), true)
  assert.deepEqual(shownTerms(app), [first.el])

  clickTab(app, 'close', first.id)
  assert.equal(page.classList.contains('zoomed'), false)
})

test('worktree terminals keep the zoom keys', async () => {
  const { app, terminals } = await worktreeApp()
  clickTab(app, 'add')
  const { key } = terminals[0].handlers
  const event = (name, modifiers = {}) => ({ key: name, metaKey: false, ctrlKey: false, altKey: false, shiftKey: false, ...modifiers })

  for (const name of ['K', 'k', 'J', 'j']) assert.equal(key(event(name, zoomKeys)), false, `${name} stays out of the terminal`)
  assert.equal(key(event('k')), true)
})

test('leaving the worktree page drops the zoom', async () => {
  const { app } = await worktreeApp()
  clickTab(app, 'add')
  assert.ok(press(app, 'K', zoomKeys))
  assert.equal(app.elements.get('session-page').classList.contains('zoomed'), true)

  navigate(app, '#/')
  navigate(app, worktreeHashOf(worktreePath))
  assert.equal(app.elements.get('session-page').classList.contains('zoomed'), false)
})

test('the zoom keys leave a parked worktree terminal alone on another page', async () => {
  const { app, terminals } = await worktreeApp()
  clickTab(app, 'add')
  navigate(app, '#/')
  terminals[0].blur()

  assert.equal(press(app, 'K', zoomKeys), false)
  assert.equal(terminals[0].focused, false)
})

test('zoom acts only on the Terminal item', async () => {
  const { app, terminals } = await worktreeApp(worktreePath, [sessionAt('s1', worktreePath)])
  toTerminalItem(app)
  clickTab(app, 'add')
  navigate(app, '#/o/r/main/s1')
  await settle()
  terminals[0].blur()

  assert.equal(press(app, 'K', zoomKeys), false)
  assert.equal(app.elements.get('session-page').classList.contains('zoomed'), false)
  assert.equal(terminals[0].focused, false)
})

test('a window resize on the Terminal item is safe', async () => {
  const { app } = await worktreeApp(worktreePath, [sessionAt('s1', worktreePath)])
  toTerminalItem(app)

  assert.doesNotThrow(() => app.window.dispatch('resize'))
  assert.equal(app.elements.get('session-page').style.getPropertyValue('--left'), '')
})

const tabKeyModifiers = { metaKey: true, shiftKey: true }
const cmd = { metaKey: true }

// Presses `key` in the tab name field and returns true when the page took it.
function pressInRename(app, key) {
  let prevented = false
  app.elements.get('term-tabs').dispatch('keydown', {
    key,
    target: app.elements.get('term-rename'),
    stopPropagation: () => {},
    preventDefault: () => { prevented = true },
  })
  return prevented
}

test('Shift+Cmd+[ and Shift+Cmd+] move through the tabs and wrap around', async () => {
  const { app, terminals } = await worktreeApp()
  for (let i = 0; i < 3; i += 1) clickTab(app, 'add')
  const tabs = tabsOf(app)
  assert.deepEqual(tabNames(app), ['shell 1', 'shell 2', 'shell 3*'])

  assert.ok(press(app, '}', tabKeyModifiers, terminals[2].element))
  assert.deepEqual(tabNames(app), ['shell 1*', 'shell 2', 'shell 3'])
  assert.deepEqual(shownTerms(app), [tabs[0].el])
  assert.equal(terminals[0].focused, true)

  assert.ok(press(app, '{', tabKeyModifiers))
  assert.deepEqual(tabNames(app), ['shell 1', 'shell 2', 'shell 3*'])

  assert.ok(press(app, '[', tabKeyModifiers))
  assert.deepEqual(tabNames(app), ['shell 1', 'shell 2*', 'shell 3'])

  assert.ok(press(app, ']', tabKeyModifiers))
  assert.deepEqual(tabNames(app), ['shell 1', 'shell 2', 'shell 3*'])
})

test('Cmd+T opens a shell tab', async () => {
  const { app, sockets, terminals } = await worktreeApp()

  assert.ok(press(app, 't', cmd))
  assert.equal(sockets[0].url, `ws://127.0.0.1:8731/api/terminal?path=${encodedWorktree}&program=shell&name=shell%201&cols=100&rows=30`)
  assert.deepEqual(tabNames(app), ['shell 1*'])

  assert.ok(press(app, 't', cmd, terminals[0].element))
  assert.deepEqual(tabNames(app), ['shell 1', 'shell 2*'])
})

test('Cmd+T on a session item goes to the Terminal item and keeps its active tab', async () => {
  const { app, sockets } = await worktreeApp(worktreePath, [sessionAt('s1', worktreePath)])
  toTerminalItem(app)
  clickTab(app, 'add')
  clickTab(app, 'add')
  navigate(app, '#/o/r/main/s1')
  await settle()

  assert.ok(press(app, 't', cmd))
  app.window.dispatch('hashchange')
  await settle()

  assert.equal(app.context.location.hash, worktreeHashOf(worktreePath))
  assert.deepEqual(tabNames(app), ['shell 1', 'shell 2*'])
  assert.equal(sockets.length, 2)
})

test('Cmd+T on a session item opens a shell when the Terminal item has no tab', async () => {
  const { app, sockets } = await worktreeApp(worktreePath, [sessionAt('s1', worktreePath)])
  navigate(app, '#/o/r/main/s1')
  await settle()

  assert.ok(press(app, 't', cmd))
  app.window.dispatch('hashchange')
  await settle()

  assert.equal(app.context.location.hash, worktreeHashOf(worktreePath))
  assert.deepEqual(tabNames(app), ['shell 1*'])
  assert.equal(sockets.length, 1)
})

test('Cmd+S goes to the first session item', async () => {
  const { app } = await worktreeApp(worktreePath, [sessionAt('s1', worktreePath), sessionAt('s2', worktreePath)])

  assert.ok(press(app, 's', cmd))
  assert.equal(app.context.location.hash, '#/o/r/main/s1')

  navigate(app, '#/o/r/main/s2')
  await settle()
  assert.ok(press(app, 's', cmd))
  assert.equal(app.context.location.hash, '#/o/r/main/s1')

  navigate(app, '#/o/r/main/s1/request.md')
  await settle()
  assert.ok(press(app, 's', cmd))
  assert.equal(app.context.location.hash, '#/o/r/main/s1/request.md')
})

test('Cmd+S and Cmd+G do nothing when the bar lacks the item', async () => {
  const { app } = await worktreeApp()
  const hash = app.context.location.hash

  assert.equal(press(app, 's', cmd), false)
  assert.equal(press(app, 'g', cmd), false)
  assert.equal(app.context.location.hash, hash)

  navigate(app, '#/')
  assert.equal(press(app, 't', cmd), false)
  assert.equal(press(app, 's', cmd), false)
})

test('Cmd+K clears the active terminal', async () => {
  const { app, terminals } = await worktreeApp()
  clickTab(app, 'add')
  clickTab(app, 'add')
  terminals[1].blur()

  assert.ok(press(app, 'k', cmd))
  assert.deepEqual(terminals.map((terminal) => terminal.cleared), [0, 1])
  assert.equal(terminals[1].focused, true)

  assert.ok(press(app, 'K', cmd, terminals[1].element))
  assert.deepEqual(terminals.map((terminal) => terminal.cleared), [0, 2])
  assert.equal(app.run('jump'), null)
})

test('the terminal leaves Cmd+K to the board', async () => {
  const { terminals } = await runningApp([shellOnServer])
  const key = (modifiers) => ({ type: 'keydown', key: 'k', metaKey: true, shiftKey: false, altKey: false, ctrlKey: false, ...modifiers })

  assert.equal(terminals[0].handlers.key(key()), false)
  assert.equal(terminals[0].handlers.key(key({ metaKey: false })), true)
})

test('Cmd+K does nothing without tabs, off the Terminal item or under the modal', async () => {
  const { app, terminals } = await worktreeApp(worktreePath, [sessionAt('s1', worktreePath)])
  toTerminalItem(app)
  assert.equal(press(app, 'k', cmd), false)

  clickTab(app, 'add')
  app.elements.get('modal').open = true
  assert.equal(press(app, 'k', cmd), false)
  app.elements.get('modal').open = false

  navigate(app, '#/o/r/main/s1')
  await settle()
  assert.equal(press(app, 'k', cmd), false)
  assert.equal(terminals[0].cleared, 0)
})

test('the tab keys do nothing without tabs or off the worktree page', async () => {
  const { app, sockets } = await worktreeApp()

  assert.equal(press(app, ']', tabKeyModifiers), false)
  assert.equal(press(app, 'i', cmd), false)
  assert.equal(app.elements.get('term-rename'), undefined)

  navigate(app, '#/')
  assert.equal(press(app, 't', cmd), false)
  assert.equal(sockets.length, 0)
})

test('the tab keys do nothing on a session item', async () => {
  const { app, sockets } = await worktreeApp(worktreePath, [sessionAt('s1', worktreePath)])
  toTerminalItem(app)
  clickTab(app, 'add')
  clickTab(app, 'add')
  navigate(app, '#/o/r/main/s1')
  await settle()

  assert.equal(press(app, 'i', cmd), false)
  assert.equal(press(app, ']', tabKeyModifiers), false)
  assert.equal(sockets.length, 2)
  assert.equal(app.context.location.hash, '#/o/r/main/s1')

  navigate(app, worktreeHashOf(worktreePath))
  assert.deepEqual(tabNames(app), ['shell 1', 'shell 2*'])
})

test('worktree terminals keep the tab keys', async () => {
  const { app, terminals } = await worktreeApp()
  clickTab(app, 'add')
  const { key } = terminals[0].handlers
  const event = (name, modifiers = {}) => ({ key: name, metaKey: false, ctrlKey: false, altKey: false, shiftKey: false, ...modifiers })

  for (const name of ['[', '{', ']', '}']) assert.equal(key(event(name, tabKeyModifiers)), false, `${name} stays out of the terminal`)
  for (const name of ['i', 't']) assert.equal(key(event(name, cmd)), false, `${name} stays out of the terminal`)
  assert.equal(key(event('i')), true)
  assert.equal(key(event('[', cmd)), true)
})

const barModifiers = { metaKey: true, altKey: true }

// Presses Alt+Cmd+[ when `step` is `previous`, else Alt+Cmd+], with the keys macOS gives under Alt and `modifiers`, on `target`. Returns true when the page took it.
function pressBar(app, step, target = undefined, modifiers = {}) {
  const [key, code] = step === 'previous' ? ['“', 'BracketLeft'] : ['‘', 'BracketRight']
  return press(app, key, { ...barModifiers, code, ...modifiers }, target)
}

test('Alt+Cmd+[ and Alt+Cmd+] step through the bar and wrap', async () => {
  const { app } = await worktreeApp(worktreePath, [sessionAt('s1', worktreePath), sessionAt('s2', worktreePath)])

  // Presses the bar key of `direction`, follows the new hash, and returns it.
  const step = async (direction) => {
    assert.ok(pressBar(app, direction), `${direction} is taken`)
    app.window.dispatch('hashchange')
    await settle()
    return app.context.location.hash
  }

  assert.equal(await step('next'), '#/o/r/main/s2')
  assert.equal(await step('next'), '#/o/r/main/s1')
  assert.equal(await step('previous'), '#/o/r/main/s2')
  assert.deepEqual(currentBarLinks(app), ['#/o/r/main/s2'])
  assert.equal(await step('previous'), '#/o/r/main/s1')

  toTerminalItem(app)
  clickTab(app, 'add')
  assert.equal(await step('previous'), '#/o/r/main/s2')
  assert.equal(await step('next'), worktreeHashOf(worktreePath))
})

test('Alt+Cmd+[ and Alt+Cmd+] go to the last and first items when no item is current', async () => {
  const { app } = await worktreeApp(worktreePath, [sessionAt('s1', worktreePath), sessionAt('s2', worktreePath)])
  toTerminalItem(app)
  assert.deepEqual(currentBarLinks(app), [])

  assert.ok(pressBar(app, 'previous'))
  assert.equal(app.context.location.hash, '#/o/r/main/s2')

  navigate(app, worktreeHashOf(worktreePath))
  assert.ok(pressBar(app, 'next'))
  assert.equal(app.context.location.hash, '#/o/r/main/s1')
})

test('Alt+Cmd+] with an empty bar or only the Terminal item stays put', async () => {
  const { app } = await worktreeApp()

  assert.ok(pressBar(app, 'next'))
  assert.ok(pressBar(app, 'previous'))
  assert.equal(app.context.location.hash, worktreeHashOf(worktreePath))
  assert.deepEqual(barLinks(app), [])

  clickTab(app, 'add')
  assert.ok(pressBar(app, 'next'))
  assert.ok(pressBar(app, 'previous'))
  assert.equal(app.context.location.hash, worktreeHashOf(worktreePath))
  assert.deepEqual(currentBarLinks(app), [worktreeHashOf(worktreePath)])
})

test('a worktree terminal passes Alt+Cmd+[ / ] to the board', async () => {
  const { app, terminals } = await worktreeApp(worktreePath, [sessionAt('s1', worktreePath)])
  toTerminalItem(app)
  clickTab(app, 'add')
  const { key } = terminals[0].handlers
  const event = (name, code, modifiers) => ({ key: name, code, metaKey: false, ctrlKey: false, altKey: false, shiftKey: false, ...modifiers })

  assert.equal(key(event('“', 'BracketLeft', barModifiers)), false)
  assert.equal(key(event('‘', 'BracketRight', barModifiers)), false)
  assert.equal(key(event('“', 'BracketLeft', { altKey: true })), true)

  assert.ok(pressBar(app, 'next', terminals[0].element))
  assert.equal(app.context.location.hash, '#/o/r/main/s1')
})

test('the bar keys do nothing off the worktree page or with Shift or Ctrl', async () => {
  const { app } = await worktreeApp(worktreePath, [sessionAt('s1', worktreePath)])

  for (const modifiers of [{ shiftKey: true }, { ctrlKey: true }]) assert.equal(pressBar(app, 'next', undefined, modifiers), false)
  assert.equal(app.context.location.hash, '#/o/r/main/s1')

  navigate(app, '#/')
  assert.equal(pressBar(app, 'next'), false)
  assert.equal(pressBar(app, 'previous'), false)
  assert.equal(app.context.location.hash, '#/')
})

test('Cmd+I edits the active tab name and Enter saves it', async () => {
  const { app, terminals } = await worktreeApp()
  clickTab(app, 'add')
  clickTab(app, 'add')

  assert.ok(press(app, 'i', cmd, terminals[1].element))
  const input = app.elements.get('term-rename')
  assert.equal(input.value, 'shell 2')
  assert.equal(input.focused, true)
  assert.equal(input.selected, true)
  assert.deepEqual(tabNames(app), ['shell 1'])

  assert.equal(press(app, '}', tabKeyModifiers), false, 'the tab keys wait for the edit')
  assert.equal(press(app, 'i', cmd), false)

  terminals[1].blur()
  input.value = '  build  '
  assert.ok(pressInRename(app, 'Enter'))
  assert.deepEqual(tabNames(app), ['shell 1', 'build*'])
  assert.equal(app.elements.get('term-rename'), undefined)
  assert.equal(terminals[1].focused, true)
})

test('Escape drops the edit, and a blank name keeps the old one', async () => {
  const { app } = await worktreeApp()
  clickTab(app, 'add')

  press(app, 'i', cmd)
  app.elements.get('term-rename').value = 'build'
  assert.ok(pressInRename(app, 'Escape'))
  assert.deepEqual(tabNames(app), ['shell 1*'])
  assert.equal(app.context.location.hash, worktreeHashOf(worktreePath))

  press(app, 'i', cmd)
  app.elements.get('term-rename').value = '   '
  pressInRename(app, 'Enter')
  assert.deepEqual(tabNames(app), ['shell 1*'])
})

test('leaving the text field saves the name', async () => {
  const { app } = await worktreeApp()
  clickTab(app, 'add')

  press(app, 'i', cmd)
  const input = app.elements.get('term-rename')
  input.value = 'build'
  app.elements.get('term-tabs').dispatch('focusout', { target: input })
  assert.deepEqual(tabNames(app), ['build*'])
})

test('a poll keeps the text field and its draft', async () => {
  const { app } = await worktreeApp()
  clickTab(app, 'add')

  press(app, 'i', cmd)
  const input = app.elements.get('term-rename')
  input.value = 'bui'
  await app.run('poll()')
  assert.equal(app.elements.get('term-rename'), input)
  assert.equal(input.value, 'bui')
})

test('the edit ends when its tab closes or the page changes', async () => {
  const { app, sockets } = await worktreeApp()
  clickTab(app, 'add')
  clickTab(app, 'add')

  press(app, 'i', cmd)
  sockets[1].onclose({ code: 1000, reason: '' })
  assert.equal(app.elements.get('term-rename'), undefined)
  assert.deepEqual(tabNames(app), ['shell 1*'])

  press(app, 'i', cmd)
  app.elements.get('term-rename').value = 'build'
  navigate(app, '#/')
  navigate(app, worktreeHashOf(worktreePath))
  assert.equal(app.elements.get('term-rename'), undefined)
  assert.deepEqual(tabNames(app), ['shell 1*'])
})

test('i and e post to the worktree open route and stay on the worktree page', async () => {
  const { app, posts, sockets } = await worktreeApp()

  for (const key of ['i', 'e']) assert.ok(press(app, key), `${key} is taken`)
  await settle()
  assert.deepEqual(posts, ['intellij', 'zed'].map((tool) => `api/open/${tool}?path=${encodedWorktree}`))
  assert.equal(app.context.location.hash, worktreeHashOf(worktreePath))
  assert.equal(sockets.length, 0)
})

test('t opens one shell on the worktree page', async () => {
  const { app, sockets, terminals } = await worktreeApp()

  assert.ok(press(app, 't'))
  assert.equal(app.context.location.hash, worktreeHashOf(worktreePath))
  assert.equal(sockets.length, 1)
  assert.equal(sockets[0].url, `ws://127.0.0.1:8731/api/terminal?path=${encodedWorktree}&program=shell&name=shell%201&cols=100&rows=30`)
  assert.deepEqual(tabNames(app), ['shell 1*'])
  assert.equal(terminals[0].focused, true)

  assert.ok(press(app, 't'))
  assert.equal(sockets.length, 1)
  assert.deepEqual(tabNames(app), ['shell 1*'])
})

test('t keeps the active shell', async () => {
  const { app } = await worktreeApp()
  press(app, 't')
  clickTab(app, 'add')
  const [, second] = tabsOf(app)
  clickTab(app, 'select', second.id)

  assert.ok(press(app, 't'))
  assert.deepEqual(tabNames(app), ['shell 1', 'shell 2*'])
})

test('t with only lazygit open opens a shell', async () => {
  const { app } = await worktreeApp()

  assert.ok(press(app, 'g'))
  assert.ok(press(app, 't'))
  assert.deepEqual(tabNames(app), ['lazygit', 'shell 1*'])
  assert.deepEqual(tabsOf(app).map((tab) => tab.program), ['lazygit', 'shell'])
})

test('g opens lazygit once', async () => {
  const { app, sockets } = await worktreeApp()

  assert.ok(press(app, 'g'))
  assert.ok(press(app, 'g'))
  assert.equal(sockets.length, 1)
  assert.equal(sockets[0].url, `ws://127.0.0.1:8731/api/terminal?path=${encodedWorktree}&program=lazygit&name=lazygit&cols=100&rows=30`)
  assert.deepEqual(tabNames(app), ['lazygit*'])
})

test('t opens a new shell beside a failed one', async () => {
  const { app, sockets } = await worktreeApp()
  assert.ok(press(app, 't'))
  sockets[0].onclose({ code: 1006, reason: '' })

  assert.ok(press(app, 't'))
  assert.equal(sockets.length, 2)
  assert.deepEqual(tabNames(app), ['shell 1!', 'shell 2*'])
})

test('g opens a new lazygit beside a failed one', async () => {
  const { app, sockets } = await worktreeApp()
  assert.ok(press(app, 'g'))
  sockets[0].onclose({ code: 1006, reason: '' })

  assert.ok(press(app, 'g'))
  assert.equal(sockets.length, 2)
  assert.deepEqual(tabNames(app), ['lazygit!', 'lazygit*'])
})

// Answers `api/github` with the URL of PR 7.
const prPageReply = () => response(JSON.stringify({ url: 'https://github.com/o/r/pull/7', error: null }))

test('the worktree keys work on a worktree page', async () => {
  const { app, posts } = await worktreeApp(worktreePath, [], undefined, undefined, undefined, prPageReply)

  assert.ok(press(app, 'o'))
  await settle()
  assert.ok(app.calls.includes(`api/github?path=${encodedWorktree}`))
  assert.deepEqual(app.context.location.assigned, ['https://github.com/o/r/pull/7'])
  assert.deepEqual(posts, [])

  assert.ok(press(app, 't'))
  assert.equal(app.context.location.hash, worktreeHashOf(worktreePath))
  assert.deepEqual(tabNames(app), ['shell 1*'])
})

test("the worktree card's GitHub button in a browser shows the GitHub page in this tab", async () => {
  const { app, posts } = await worktreeApp(worktreePath, [], undefined, undefined, undefined, prPageReply)

  clickCard(app, 'github')
  await settle()
  assert.deepEqual(app.context.location.assigned, ['https://github.com/o/r/pull/7'])
  assert.deepEqual(posts, [])
})

test("the worktree card's GitHub button in a browser tells the error of a reply without a URL", async () => {
  const githubReply = () => response(JSON.stringify({ url: null, error: 'gh failed' }))
  const { app, posts } = await worktreeApp(worktreePath, [], undefined, undefined, undefined, githubReply)

  clickCard(app, 'github')
  await settle()
  assert.equal(app.elements.get('modal-text').textContent, `Could not open ${worktreePath} on GitHub: gh failed`)
  assert.deepEqual(app.context.location.assigned, [])
  assert.deepEqual(posts, [])
})

test("the worktree card's GitHub button in Jam Board Desktop asks the server to open GitHub", async () => {
  const { app, posts } = await worktreeApp()
  app.window.__TAURI__ = { core: { invoke: async () => {} } }

  clickCard(app, 'github')
  await settle()
  assert.deepEqual(posts, [`api/open/github?path=${encodedWorktree}`])
  assert.deepEqual(app.context.location.assigned, [])
})

test('the action keys do nothing on an unknown worktree page', async () => {
  const { app, posts, sockets } = await worktreeApp('/s/o/r')

  for (const key of ['t', 'g', 'o']) assert.equal(press(app, key), false, `${key} needs a configured worktree`)
  await settle()
  assert.deepEqual(posts, [])
  assert.equal(sockets.length, 0)
  assert.equal(app.context.location.hash, worktreeHashOf('/s/o/r'))

  assert.ok(press(app, 'Escape'))
  assert.equal(app.context.location.hash, '#/')
})

test("the worktree card's lazygit button still opens a new tab", async () => {
  const { app, sockets } = await worktreeApp()

  clickCard(app, 'lazygit')
  clickCard(app, 'lazygit')
  assert.equal(sockets.length, 2)
  assert.deepEqual(tabNames(app), ['lazygit', 'lazygit*'])
})

const worktreeSession = { ...session, org: 'o', repo: 'r', id: 's1', dir: 'api/file/o/r/main/s1/', worktree: worktreePath }

// Returns a dashboard on the item of `s1` of the worktree page of `worktreePath`, after one poll of an api that lists `sessions`, answers `api/repos` with `reposReply()` and `api/github` with `githubReply()`,
// with fake terminal classes, the instances they create and the URLs it posts.
async function sessionItemApp(sessions = [worktreeSession], reposReply = undefined, githubReply = undefined) {
  const stubs = await worktreeApp(worktreePath, sessions, reposReply, undefined, undefined, githubReply)
  navigate(stubs.app, '#/o/r/main/s1')
  await settle()
  return stubs
}

test('g on a session item selects the Terminal item with a lazygit tab', async () => {
  const { app, posts } = await sessionItemApp()

  assert.ok(press(app, 'g'))
  assert.equal(app.context.location.hash, worktreeHashOf(worktreePath))
  assert.deepEqual(currentBarLinks(app), [worktreeHashOf(worktreePath)])
  assert.deepEqual(tabNames(app), ['lazygit*'])
  assert.deepEqual(posts, [])
})

test("the worktree card's lazygit button on a session item selects the Terminal item with a lazygit tab", async () => {
  const { app, posts, sockets } = await sessionItemApp()

  clickCard(app, 'lazygit')
  assert.equal(app.context.location.hash, worktreeHashOf(worktreePath))
  assert.deepEqual(currentBarLinks(app), [worktreeHashOf(worktreePath)])
  assert.deepEqual(tabNames(app), ['lazygit*'])
  assert.equal(sockets.length, 1)
  assert.deepEqual(posts, [])
})

test('t on a session item selects the Terminal item with a shell tab', async () => {
  const { app, posts, sockets } = await sessionItemApp()

  assert.ok(press(app, 't'))
  await settle()
  assert.equal(app.context.location.hash, worktreeHashOf(worktreePath))
  assert.deepEqual(currentBarLinks(app), [worktreeHashOf(worktreePath)])
  assert.deepEqual(tabNames(app), ['shell 1*'])
  assert.equal(sockets[0].url, `ws://127.0.0.1:8731/api/terminal?path=${encodedWorktree}&program=shell&name=shell%201&cols=100&rows=30`)
  assert.deepEqual(posts, [])
})

test('g with unsaved editor changes asks to discard first', async () => {
  const app = await openFile(fileApi({ 'spec.md': '# Spec\n' }), 'spec.md')
  const { sockets } = terminalStubs(app)
  const shown = app.context.location.hash
  app.context.session = { ...editSession, worktree: worktreePath }
  app.context.repos = worktreeRepos
  app.run('state.sessions = [session]')
  app.run('reposState = repos')

  press(app, 'w')
  editor(app).value = '# Typed\n'
  assert.ok(press(app, 'g'))
  assert.equal(app.elements.get('modal-text').textContent, 'Discard your changes?')

  closeModal(app, 'cancel')
  await settle()
  assert.equal(app.context.location.hash, shown)
  assert.equal(app.run('editing.editor.value()'), '# Typed\n')
  assert.equal(sockets.length, 0)

  press(app, 'g')
  closeModal(app, 'ok')
  await settle()
  assert.equal(app.run('editing'), null)
  assert.equal(app.context.location.hash, worktreeHashOf(worktreePath))
  assert.deepEqual(tabNames(app), ['lazygit*'])
})

const otherSession = sessionAt('s2', worktreePath)

test('back from a page entered from the home page goes to the home page', async () => {
  const { app } = await worktreeApp(worktreePath, [worktreeSession])
  navigate(app, '#/')
  navigate(app, worktreeHashOf(worktreePath))
  navigate(app, '#/o/r/main/s1')
  await settle()

  assert.ok(press(app, 'Escape'))
  assert.equal(app.context.location.hash, '#/')
})

test('files and items of the same page keep the origin', async () => {
  const { app } = await worktreeApp(worktreePath, [worktreeSession])
  navigate(app, prsHashOf(mainPath))
  navigate(app, '#/o/r/main/s1')
  await settle()
  navigate(app, '#/o/r/main/s1/spec.md')
  await settle()
  navigate(app, worktreeHashOf(worktreePath))

  assert.ok(press(app, 'Escape'))
  assert.equal(app.context.location.hash, prsHashOf(mainPath))
})

test('a page entered again from another page takes the new origin', async () => {
  const { app } = await worktreeApp(worktreePath, [worktreeSession])
  navigate(app, prsHashOf(mainPath))
  navigate(app, '#/o/r/main/s1')
  await settle()
  navigate(app, '#/')
  navigate(app, '#/o/r/main/s1')
  await settle()

  assert.ok(press(app, 'Escape'))
  assert.equal(app.context.location.hash, '#/')
})

const prList = [
  {
    number: 12, title: 'Fix login', author: 'alice', base: 'main', branch: 'alice/fix-login', draft: false, additions: 10, deletions: 3, url: 'https://github.com/acme/foo/pull/12',
    ci: 'passing', review: 'approved', reviewers: [{ login: 'carol', state: 'approved' }, { login: 'dan', state: 'commented' }], reviewRequested: false,
  },
  {
    number: 7, title: 'Add <b>docs</b>', author: 'bob', base: 'main', branch: 'docs', draft: true, additions: 5, deletions: 0, url: 'https://github.com/acme/foo/pull/7',
    ci: 'none', review: 'none', reviewers: [], reviewRequested: true,
  },
]
const fixLogin = { path: '/s/acme/foo/fix-login', branch: 'alice/fix-login', head: null }
// The repos of `selectRepos` without the linked worktrees of `fooMain`.
const prPageRepos = { ...selectRepos, repos: [{ ...selectRepos.repos[0], worktrees: [] }, selectRepos.repos[1]] }

// Returns a reply function that answers `api/prs` with `prs` and `error`.
const prsJson = (prs, error = null) => () => response(JSON.stringify({ error, prs }))

// Returns a dashboard on `hash` after one poll of an api that answers `api/repos` with `repos`, `api/prs?path=…` with `prsReply()`,
// `api/prs/cached?path=…` with `cachedReply()` and `api/worktrees/stats?path=…` with `statsReply()`, once a reply that is ready has landed.
async function prsApp(repos, prsReply, hash = prsHashOf(fooMain), cachedReply = () => response('', false, { status: 404 }), statsReply = () => response('', false, { status: 404 })) {
  const app = dashboard({
    fetcher: (url) => {
      if (url === 'api/repos') return response(JSON.stringify(repos))
      if (url === 'api/sessions') return sessionsReply([])
      if (url.startsWith('api/prs?path=')) return prsReply()
      if (url.startsWith('api/prs/cached?path=')) return cachedReply()
      if (url.startsWith('api/worktrees/stats?path=')) return statsReply()
      return response('', false, { status: 404 })
    },
  })
  app.context.location.hash = hash
  await app.run('poll()')
  await settle()
  return app
}

// Returns the `api/prs?path=…` URLs the dashboard fetched.
const prsCalls = (app) => app.calls.filter((url) => url.startsWith('api/prs?path='))

// Returns the `api/prs/cached?path=…` URLs the dashboard fetched.
const cachedCalls = (app) => app.calls.filter((url) => url.startsWith('api/prs/cached?path='))

// Returns the PR rows of the PRs page, each with its class, its number, its body text, its chips text and its icons HTML.
const prRows = (app) => [...app.elements.get('pr-list').innerHTML.matchAll(/<div class="(row pr[^"]*)" data-number="(\d+)">\s*<div class="body">([\s\S]*?)<\/div>\s*<div class="foot">\s*<div class="pr-chips">([\s\S]*?)<\/div>\s*<div class="actions">([\s\S]*?)<\/div>/g)]
  .map((match) => ({ class: match[1], number: Number(match[2]), text: textOf(match[3]), chips: textOf(match[4]), actions: match[5] }))

// Returns the HTML of the row of PR `number` on the PRs page.
const prRowOf = (app, number) => app.elements.get('pr-list').innerHTML.split('<div class="row ').find((row) => row.includes(`data-number="${number}"`))

const prNumbers = (app) => prRows(app).map((row) => row.number)
const prClasses = (app) => prRows(app).map((row) => row.class)
const prListText = (app) => textOf(app.elements.get('pr-list').innerHTML)
const prCardText = (app) => textOf(app.elements.get('pr-card').innerHTML)

// Types `text` into the filter field of the PRs page.
function typePrFilter(app, text) {
  const field = app.elements.get('pr-filter')
  field.value = text
  field.dispatch('input')
}

// Clicks the row of PR `number` with `modifiers`, or outside every row when `number` is null.
function clickPr(app, number, modifiers = {}) {
  const row = { dataset: { number: String(number) } }
  const target = { closest: (selector) => (selector === '.row.pr' && number !== null ? row : null) }
  app.elements.get('pr-list').dispatch('click', { target, ...modifiers })
}

const prTexts = ['#12 Fix login alice · +10 −3 main ← alice/fix-login CI passing · approved', '#7 Add <b>docs</b> bob · +5 −0 main ← docs no CI · no reviews']

test('the PRs page fetches the list once and shows it', async () => {
  const app = await prsApp(prPageRepos, prsJson(prList))

  assert.deepEqual(prsCalls(app), ['api/prs?path=%2Fs%2Facme%2Ffoo%2Fmain'])
  assert.deepEqual(cachedCalls(app), ['api/prs/cached?path=%2Fs%2Facme%2Ffoo%2Fmain'])
  await app.run('poll()')
  await settle()
  assert.deepEqual(prsCalls(app), ['api/prs?path=%2Fs%2Facme%2Ffoo%2Fmain'])
  assert.equal(cachedCalls(app).length, 1)

  assert.match(app.elements.get('page').innerHTML, /<input type="search" class="repo-filter" id="pr-filter" placeholder="Filter by number, title, author or branch"/)
  assert.equal(prCardText(app), 'acme/foo acme/foo/main 2 PRs')
  assert.deepEqual(prRows(app).map((row) => row.text), prTexts)
  assert.doesNotMatch(app.elements.get('pr-list').innerHTML, /<b>/)

  const quoted = { error: null, repos: [{ org: 'o', repo: 'r', path: worktreePath, branch: 'main', error: null, worktrees: [] }] }
  const other = await prsApp(quoted, prsJson([]), prsHashOf(worktreePath))
  assert.deepEqual(prsCalls(other), [`api/prs?path=${encodedWorktree}`])
  assert.equal(prCardText(other), "o/r o/r/work tree's 0 PRs")
})

test('a checked-out PR shows the marker and its worktree', async () => {
  const repos = plain(prPageRepos)
  repos.repos[1].worktrees.push({ path: '/s/o/r/docs', branch: 'docs', head: null })
  const app = await prsApp(repos, prsJson(prList))

  assert.deepEqual(prRows(app).map((row) => row.text), prTexts)

  repos.repos[0].worktrees.push(fixLogin)
  await app.run('poll()')
  await settle()
  assert.deepEqual(prRows(app).map((row) => row.text), ['#12 Fix login alice · +10 −3 acme/foo/fix-login main ← alice/fix-login CI passing · approved', prTexts[1]])
  assert.ok(prRowOf(app, 12).includes('<span class="label path"><span class="marker">acme/foo/fix-login</span></span>'), prRowOf(app, 12))
  assert.doesNotMatch(prRowOf(app, 12), /●/)
  assert.equal(prsCalls(app).length, 1)
  assert.equal(app.run('prWorktree(reposState.repos[0], prsState.prs[0]).path'), fixLogin.path)
  assert.equal(app.run('prWorktree(reposState.repos[0], prsState.prs[1])'), undefined)
})

test('a PR row shows the checkout and refresh states on the path line', async () => {
  const repos = plain(prPageRepos)
  repos.repos[0].worktrees.push(fixLogin)
  const app = await prsApp(repos, prsJson(prList))

  app.run('prBusy.add(prBusyKey(reposState.repos[0].path, prsState.prs.find((pr) => pr.number === 7)))')
  app.run('render()')
  const docs = prRowOf(app, 7)
  assert.ok(docs.includes('<span class="label path"><span class="marker">checking out…</span></span>'), docs)
  assert.ok(docs.indexOf('checking out…') < docs.indexOf('main ← docs'), docs)

  app.run('prRefreshing.add(prBusyKey(reposState.repos[0].path, prsState.prs.find((pr) => pr.number === 12)))')
  app.run('render()')
  const login = prRowOf(app, 12)
  assert.ok(login.includes('<span class="label path"><span class="marker">refreshing…</span></span>'), login)
  assert.ok(login.indexOf('refreshing…') < login.indexOf('main ← alice/fix-login'), login)
  assert.doesNotMatch(login, /acme\/foo\/fix-login/)
})

test('the path marker is green', () => {
  assert.match(html, /\.row \.marker \{ color: var\(--good\); \}/)
})

test('the path line spans both columns of a row and the right cells sit at its end', () => {
  assert.match(html, /\.row \.body > \.path \{ grid-column: 1 \/ -1; \}/)
  assert.match(html, /\.row \.body > \.end \{ justify-self: end; \}/)
  assert.doesNotMatch(html, /nth-child\(even\)/)
})

// Returns the classes of the top-level spans in the body of the row of PR `number` on the PRs page.
function prBodyClasses(app, number) {
  const body = prRowOf(app, number).match(/<div class="body">([\s\S]*?)<\/div>/)[1]
  const classes = []
  let depth = 0

  for (const [, close, name] of body.matchAll(/<(\/?)span(?: class="([^"]*)")?[^>]*>/g)) {
    if (close === '/') {
      depth -= 1
    } else {
      if (depth === 0) classes.push(name)
      depth += 1
    }
  }
  return classes
}

test('the author and CI cells of a PR row sit at its end, with or without a path line', async () => {
  const repos = plain(prPageRepos)
  repos.repos[0].worktrees.push(fixLogin)
  const app = await prsApp(repos, prsJson(prList))

  assert.deepEqual(prBodyClasses(app, 7), ['name', 'label end', 'label', 'label end'])
  assert.deepEqual(prBodyClasses(app, 12), ['name', 'label end', 'label path', 'label', 'label end'])
})

test('a temp worktree on a PR branch leaves the PR row without a path line', async () => {
  const repos = plain(prPageRepos)
  repos.repos[0].worktrees.push({ path: '/private/tmp/claude-502/x', branch: 'alice/fix-login', head: null })
  const app = await prsApp(repos, prsJson(prList))

  assert.equal(app.run('prWorktree(reposState.repos[0], prsState.prs[0])'), undefined)
  assert.equal(prRows(app).find((row) => row.number === 12).text, prTexts[0])
})

test('a PR row shows its chips, its CI and review states, and its reviewers on hover', async () => {
  const failing = { ...prList[0], number: 3, ci: 'failing', review: 'changes-requested', reviewers: [{ login: 'erin', state: 'changes requested' }], draft: true }
  const idle = { ...prList[1], number: 2, draft: false, reviewRequested: false, ci: 'pending' }
  const requested = { ...prList[0], number: 5, reviewRequested: true }
  const app = await prsApp(prPageRepos, prsJson([...prList, failing, idle, requested]))
  const html = app.elements.get('pr-list').innerHTML

  assert.deepEqual(prRows(app).map((row) => [row.number, row.chips]), [[2, ''], [12, ''], [5, 'to review'], [7, 'to review draft'], [3, 'draft']])
  assert.doesNotMatch(html, /pr-chip reviewed/)
  assert.match(html, /<span class="pr-chip to-review">to review<\/span><span class="pr-chip draft">draft<\/span>/)

  assert.match(html, /<span class="ci passing">CI passing<\/span> · <span class="review approved" title="Reviewed by carol \(approved\), dan \(commented\)">approved<\/span>/)
  assert.match(html, /<span class="ci none">no CI<\/span> · <span class="review none" title="No reviews yet">no reviews<\/span>/)
  assert.match(html, /<span class="ci failing">CI failing<\/span> · <span class="review changes-requested" title="Reviewed by erin \(changes requested\)">changes requested<\/span>/)
  assert.match(html, /<span class="ci pending">CI running<\/span>/)
})

test('a PR row shows its target branch and its branch, or only its branch without a target', async () => {
  const untargeted = { ...prList[1], number: 4, base: '' }
  const unknown = { ...prList[1], number: 5 }
  delete unknown.base
  const app = await prsApp(prPageRepos, prsJson([prList[0], untargeted, unknown]))

  assert.deepEqual(prRows(app).map((row) => row.text), [
    prTexts[0],
    '#4 Add <b>docs</b> bob · +5 −0 docs no CI · no reviews',
    '#5 Add <b>docs</b> bob · +5 −0 docs no CI · no reviews',
  ])
})

// Returns the class and the hover text of each mark in `html`.
const marksOf = (html) => [...html.matchAll(/<span class="pr-mark ([^"]*)" title="([^"]*)">/g)].map((match) => `${match[1]}: ${match[2]}`)

test('a PR row shows the terminal mark and the session mark of its worktree in the color of their state', async () => {
  const repos = plain(prPageRepos)
  repos.repos[0].worktrees.push(fixLogin)
  const app = await prsApp(repos, prsJson(prList))
  const marks = (number) => marksOf(app.run(`prRowHtml(reposState.repos[0], prsState.prs.find((pr) => pr.number === ${number}), false)`))

  assert.deepEqual(marks(12), [])

  app.run(`worktreeTerms.set(${JSON.stringify(fixLogin.path)}, { tabs: [{ state: 'idle' }, { state: 'busy' }], active: null, shells: 0 })`)
  app.run(`state.sessions = [{ id: 's1', worktree: ${JSON.stringify(fixLogin.path)}, stage: 'done' }]`)
  assert.deepEqual(marks(12), ['term-busy: Terminal: busy', 'session-done: Sessions done: s1 done'])
  assert.deepEqual(marks(7), [])

  app.run(`state.sessions.push({ id: 's2', worktree: ${JSON.stringify(fixLogin.path)}, stage: 'implement' })`)
  assert.deepEqual(marks(12)[1], 'session-ongoing: Sessions ongoing: s1 done, s2 implement')

  app.run(`state.sessions.push({ id: 's3', worktree: ${JSON.stringify(fixLogin.path)}, stage: 'triage', mode: 'interactive' })`)
  assert.deepEqual(marks(12)[1], 'session-waiting: Sessions needs you: s1 done, s2 implement, s3 triage')

  app.run(`state.sessions.push({ id: 's4', worktree: ${JSON.stringify(fixLogin.path)}, stage: 'blocked' })`)
  app.run(`worktreeTerms.get(${JSON.stringify(fixLogin.path)}).tabs.push({ state: 'attention' })`)
  assert.deepEqual(marks(12), ['term-attention: Terminal: needs you', 'session-blocked: Sessions blocked: s1 done, s2 implement, s3 triage, s4 blocked'])

  const prsHtml = app.run(`prRowHtml(reposState.repos[0], prsState.prs[0], false)`)
  assert.match(prsHtml, /<div class="pr-chips"><span class="pr-mark term-attention"/)
  assert.match(prsHtml, /<svg viewBox="0 0 16 16" aria-hidden="true"><rect x="2" y="2" width="12" height="12" rx="1.5"\/>/)
})

test('a worktree row without a PR shows the terminal mark and the session mark of its worktree', async () => {
  const app = await prsApp(prPageRepos, prsJson(prList))
  const worktree = { path: '/s/acme/foo/wip', branch: 'wip', head: null }
  const marks = () => marksOf(app.run(`wipRowHtml(${JSON.stringify(worktree)}, false)`))

  assert.deepEqual(marks(), [])

  app.run(`worktreeTerms.set(${JSON.stringify(worktree.path)}, { tabs: [{ state: 'idle' }], active: null, shells: 0 })`)
  app.run(`state.sessions = [{ id: 's1', worktree: ${JSON.stringify(`${worktree.path}/`)}, stage: 'implement' }]`)
  assert.deepEqual(marks(), ['term-idle: Terminal: idle', 'session-ongoing: Sessions ongoing: s1 implement'])
})

const brokenPath = '/s/x/broken'

// The repos of the home page: `selectRepos`, then a checkout with an error.
const tileRepos = { error: null, repos: [...selectRepos.repos, { org: 'x', repo: 'broken', path: brokenPath, branch: null, error: 'not a git checkout', worktrees: [] }] }

// The GitHub data of `acme/foo`.
const fooGithub = { name: 'acme-javafoo', version: 'v3.4.1', prs: 3, error: null, fetchedAt: '2026-12-05T08:00:00Z' }

// Returns the path that the URL `url` names after `prefix`, or null when `url` does not start with `prefix`.
const pathAfter = (url, prefix) => (url.startsWith(prefix) ? decodeURIComponent(url.slice(prefix.length)) : null)

// Returns a dashboard on `hash` after one poll, and the `[command, args]` of each invoke in the app when `inApp` is set.
// It answers `api/repos` with `repos`, `api/notifications` with `notifications` and `reviewed`, `api/repos/github/cached?path=…` with the entry of `cached` for the path or null,
// and `api/repos/github?path=…` with `fresh(path)`.
async function tilesApp({ cached = { [fooMain]: fooGithub }, fresh = () => response('', false, { status: 404 }), repos = tileRepos, hash = '#/', inApp = false, notifications = [], reviewed = [] } = {}) {
  const invoked = []
  const invoke = async (command, args) => {
    invoked.push([command, plain(args)])
  }

  const app = dashboard({
    hash,
    tauri: inApp ? { core: { invoke } } : undefined,
    fetcher: (url) => {
      if (url === 'api/repos') return response(JSON.stringify(repos))
      if (url === 'api/sessions') return sessionsReply([])
      if (url === 'api/notifications') return response(JSON.stringify({ notifications, reviewed }))

      const cachedPath = pathAfter(url, 'api/repos/github/cached?path=')
      if (cachedPath !== null) return response(JSON.stringify(cached[cachedPath] ?? null))

      const freshPath = pathAfter(url, 'api/repos/github?path=')
      if (freshPath !== null) return fresh(freshPath)
      return response('', false, { status: 404 })
    },
  })
  await app.run('poll()')
  await settle()
  return { app, invoked }
}

// Returns the org titles of the home page.
function orgTitles(app) {
  return [...app.elements.get('dashboard').innerHTML.matchAll(/<h2 class="org-title">([^<]*)<\/h2>/g)].map((match) => match[1])
}

// Returns the repo tiles of the home page, each with its path, its text, its marks and its HTML.
function repoTiles(app) {
  const chunks = app.elements.get('dashboard').innerHTML.split(/<div class="repo-tile(?: broken)?" /).slice(1)

  return chunks.map((chunk) => chunk.split('<h2 class="org-title">')[0]).map((html) => ({
    path: unescapeHtml(html.match(/^data-path="([^"]*)"/)[1]),
    text: textOf(`<div ${html}`),
    marks: marksOf(html),
    html,
  }))
}

// Clicks the tile of `path` with `modifiers`, on its button `action` when `action` is set.
function clickTile(app, path, action = null, modifiers = {}) {
  const found = { '.repo-tile': { dataset: { path } }, 'button[data-action]': action === null ? null : { dataset: { action } } }
  const target = { closest: (selector) => found[selector] ?? null }
  app.elements.get('dashboard').dispatch('click', { target, ...modifiers })
}

// Returns the URLs of the GitHub route of the repos that the dashboard fetched.
const repoGithubCalls = (app) => app.calls.filter((url) => url.startsWith('api/repos/github?'))

test('the root route shows the repo dashboard in the app and in a browser', async () => {
  for (const inApp of [false, true]) {
    for (const hash of ['', '#/']) {
      const { app } = await tilesApp({ hash, inApp })

      assert.deepEqual(pageIds(app), ['dashboard'], `${JSON.stringify(hash)}, in the app: ${inApp}`)
      assert.match(app.elements.get('dashboard').innerHTML, /^<h2 class="org-title">acme<\/h2><div class="repo-tiles">/)
      assert.equal(repoTiles(app).length, 3)
    }
  }

  assert.match(html, /\.repo-tiles \{\s*display: grid;\s*grid-template-columns: repeat\(auto-fill, minmax\(18em, 1fr\)\);/)
})

test('tiles follow the config order and show name, key, version and counts', async () => {
  const orGithub = { name: 'or-on-github', version: 'v1', prs: 1, error: null, fetchedAt: '2026-12-05T08:00:00Z' }
  const { app } = await tilesApp({ cached: { [fooMain]: fooGithub, [orMain]: orGithub } })
  app.run(`state.sessions = [{ id: 's1', worktree: ${JSON.stringify(pathA)}, stage: 'implement' }, { id: 's2', worktree: ${JSON.stringify(pathB)}, stage: 'done' }, { id: 's3', worktree: ${JSON.stringify(fooMain)}, stage: 'verify' }]`)
  app.run(`worktreeTerms.set(${JSON.stringify(pathA)}, { tabs: [{ state: 'idle' }, { state: 'busy' }], active: null, shells: 0 })`)
  app.run(`worktreeTerms.set(${JSON.stringify(fooMain)}, { tabs: [{ state: 'idle' }], active: null, shells: 0 })`)
  app.run('render()')

  const [foo, or, broken] = repoTiles(app)
  assert.deepEqual([foo.path, or.path, broken.path], [fooMain, orMain, brokenPath])
  assert.equal(foo.text, 'acme-javafoo acme/foo v3.4.1 3 PRs 2 worktrees 2 sessions 3 terminals')
  assert.equal(or.text, 'or-on-github o/r v1 1 PR 1 worktree 0 sessions 0 terminals')
  assert.match(foo.html, /<div class="title">acme-javafoo<\/div>\s*<div class="key">acme\/foo<\/div>/)
  assert.match(foo.html, /<div class="version">v3\.4\.1<\/div>/)
  assert.deepEqual(app.calls.filter((url) => url.startsWith('api/repos/github/cached?')), [fooMain, orMain].map((path) => `api/repos/github/cached?path=${encodeURIComponent(path)}`))
})

test('the repos list drops worktrees in temp folders', async () => {
  const temps = ['/tmp/claude-502/a', '/private/tmp/claude-502/b', '/var/folders/xy/T/c', '/private/var/folders/xy/T/d']
  const worktrees = [fixLogin, ...temps.map((path, index) => ({ path, branch: `agent-${index}`, head: null }))]
  const { app } = await tilesApp({ repos: { error: null, repos: [{ ...selectRepos.repos[0], worktrees }] } })

  assert.deepEqual(plain(app.run('reposState.repos[0].worktrees.map((w) => w.path)')), ['/s/acme/foo/fix-login'])
  assert.equal(repoTiles(app)[0].text, 'acme-javafoo acme/foo v3.4.1 3 PRs 1 worktree 0 sessions 0 terminals')
  assert.deepEqual(plain(app.run("jumpRows().filter((row) => row.kind === 'worktree').map((row) => row.path)")), ['/s/acme/foo/fix-login'])
})

test('a tile shows the config repo name until the GitHub data loads', async () => {
  let release
  const { app } = await tilesApp({ cached: {}, fresh: () => new Promise((resolve) => { release = resolve }) })
  assert.equal(repoTiles(app)[0].text, 'foo acme/foo – PRs 2 worktrees 0 sessions 0 terminals')

  clickTile(app, fooMain, 'refresh')
  assert.equal(repoTiles(app)[0].text, 'foo acme/foo – PRs 2 worktrees 0 sessions 0 terminals')

  release(response(JSON.stringify(fooGithub)))
  await settle()
  assert.equal(repoTiles(app)[0].text, 'acme-javafoo acme/foo v3.4.1 3 PRs 2 worktrees 0 sessions 0 terminals')
})

test('a spinner replaces the refresh button while the repo refreshes', async () => {
  let release
  const { app } = await tilesApp({ fresh: () => new Promise((resolve) => { release = resolve }) })
  const foo = () => repoTiles(app)[0].html
  assert.match(foo(), /data-action="refresh"/)
  assert.doesNotMatch(foo(), /class="icon spinner"/)

  clickTile(app, fooMain, 'refresh')
  assert.match(foo(), /<div class="actions"><span class="icon spinner" title="Refreshing">/)
  assert.doesNotMatch(foo(), /data-action="refresh"/)
  assert.match(foo(), /data-action="new-worktree"/)

  release(response(JSON.stringify(fooGithub)))
  await settle()
  assert.match(foo(), /data-action="refresh"/)
  assert.doesNotMatch(foo(), /class="icon spinner"/)

  assert.match(html, /\.repo-tile \.spinner svg \{ animation: spin 1s linear infinite; \}/)
})

test('tiles group by org under a title, orgs in alphabetical order and tiles in config order', async () => {
  const repo = (org, name) => ({ org, repo: name, path: `/s/${org}/${name}/main`, branch: 'main', error: null, worktrees: [] })
  const repos = { error: null, repos: [repo('octonato', 'jam'), repo('acme', 'foo'), repo('octonato', 'board'), repo('acme', 'bar')] }
  const { app } = await tilesApp({ repos, cached: {} })

  assert.deepEqual(orgTitles(app), ['acme', 'octonato'])
  assert.deepEqual(repoTiles(app).map((tile) => tile.path), ['/s/acme/foo/main', '/s/acme/bar/main', '/s/octonato/jam/main', '/s/octonato/board/main'])
})

test('a tile shows the config name before the GitHub name', async () => {
  const repos = { error: null, repos: [{ ...tileRepos.repos[0], name: 'acme FOO' }, ...tileRepos.repos.slice(1)] }
  const { app } = await tilesApp({ repos })

  assert.match(repoTiles(app)[0].html, /<div class="title">acme FOO<\/div>\s*<div class="key">acme\/foo<\/div>/)
  assert.match(repoTiles(app)[1].html, /<div class="title">r<\/div>/)
})

test('entering the dashboard scrolls the page to the top', async () => {
  const { app } = await tilesApp()

  navigate(app, prsHashOf(fooMain))
  await settle()
  app.elements.get('page').scrollTop = 600

  navigate(app, '#/')
  await settle()
  assert.equal(app.elements.get('page').scrollTop, 0)
})

test('a tile without a version shows no version', async () => {
  const { app } = await tilesApp({ cached: { [fooMain]: { ...fooGithub, version: null } } })
  const [foo] = repoTiles(app)

  assert.equal(foo.text, 'acme-javafoo acme/foo 3 PRs 2 worktrees 0 sessions 0 terminals')
  assert.doesNotMatch(foo.html, /class="version"|class="config-error"/)
})

test('a tile shows the GitHub error, and a failed refresh keeps its values', async () => {
  let reply = response(JSON.stringify({ ...fooGithub, error: 'gh: not logged in' }))
  const { app } = await tilesApp({ fresh: () => reply })

  clickTile(app, fooMain, 'refresh')
  await settle()
  assert.equal(repoTiles(app)[0].text, 'acme-javafoo acme/foo v3.4.1 3 PRs 2 worktrees 0 sessions 0 terminals gh: not logged in')
  assert.match(repoTiles(app)[0].html, /<div class="config-error">gh: not logged in<\/div>/)

  reply = response('', false, { status: 500 })
  clickTile(app, fooMain, 'refresh')
  await settle()
  assert.equal(repoTiles(app)[0].text, `acme-javafoo acme/foo v3.4.1 3 PRs 2 worktrees 0 sessions 0 terminals 500 api/repos/github?path=${encodeURIComponent(fooMain)}`)
  assert.equal(app.run('repoGithub.get(reposState.repos[0].path).refreshing'), false)
})

test('a failed refresh with no cached values on the server keeps the shown values', async () => {
  const { app } = await tilesApp({ fresh: () => response(JSON.stringify({ name: null, version: null, prs: null, error: 'gh: offline', fetchedAt: '2026-12-05T08:05:00Z' })) })
  assert.equal(repoTiles(app)[0].text, 'acme-javafoo acme/foo v3.4.1 3 PRs 2 worktrees 0 sessions 0 terminals')

  clickTile(app, fooMain, 'refresh')
  await settle()
  assert.equal(repoTiles(app)[0].text, 'acme-javafoo acme/foo v3.4.1 3 PRs 2 worktrees 0 sessions 0 terminals gh: offline')
  assert.equal(app.run('repoGithub.get(reposState.repos[0].path).fetchedAt'), '2026-12-05T08:05:00Z')
})

test('the session and terminal marks take the most urgent state', async () => {
  const { app } = await tilesApp()
  const marks = (index = 0) => repoTiles(app)[index].marks
  const none = ['none: No sessions', 'none: No terminals']
  assert.deepEqual(marks(), none)

  app.run(`state.sessions = [{ id: 's1', worktree: ${JSON.stringify(pathA)}, stage: 'implement' }, { id: 's2', worktree: ${JSON.stringify(pathB)}, stage: 'done' }]`)
  app.run(`worktreeTerms.set(${JSON.stringify(pathA)}, { tabs: [{ state: 'idle' }], active: null, shells: 0 })`)
  app.run(`worktreeTerms.set(${JSON.stringify(fooMain)}, { tabs: [{ state: 'busy' }], active: null, shells: 0 })`)
  app.run('render()')
  assert.deepEqual(marks(), ['session-ongoing: Sessions ongoing: s1 implement', 'term-busy: Terminal: busy'])

  app.run(`state.sessions.push({ id: 's3', worktree: ${JSON.stringify(pathB)}, stage: 'triage', mode: 'interactive' })`)
  app.run('render()')
  assert.deepEqual(marks()[0], 'session-waiting: Sessions needs you: s1 implement, s3 triage')

  app.run(`state.sessions.push({ id: 's4', worktree: ${JSON.stringify(fooMain)}, stage: 'blocked' })`)
  app.run(`worktreeTerms.set(${JSON.stringify(pathB)}, { tabs: [{ state: 'attention' }], active: null, shells: 0 })`)
  app.run('render()')
  assert.deepEqual(marks(), ['session-blocked: Sessions blocked: s4 blocked, s1 implement, s3 triage', 'term-attention: Terminal: needs you'])
  assert.deepEqual(marks(1), none)

  assert.match(html, /\.pr-mark\.none \{ color: var\(--muted\); \}/)
})

test('a tile click opens the PRs page and a command click opens its window', async () => {
  const { app: browser } = await tilesApp()
  clickTile(browser, fooMain)
  assert.equal(browser.context.location.hash, prsHashOf(fooMain))

  const { app: commanded } = await tilesApp()
  clickTile(commanded, orMain, null, { metaKey: true })
  assert.equal(commanded.context.location.hash, prsHashOf(orMain), 'a command click in a browser opens the page in place')

  const { app, invoked } = await tilesApp({ inApp: true })
  clickTile(app, orMain, null, { metaKey: true })
  await settle()
  assert.deepEqual(invoked, [['open_window', { hash: prsHashOf(orMain) }]])
  assert.equal(app.context.location.hash, '#/')

  clickTile(app, orMain)
  assert.equal(app.context.location.hash, prsHashOf(orMain))
})

test('tile buttons do not navigate', async () => {
  const { app } = await tilesApp({ fresh: () => response(JSON.stringify(fooGithub)) })
  const [foo] = repoTiles(app)
  assert.match(foo.html, /data-action="refresh" title="Refresh"/)
  assert.match(foo.html, /data-action="new-worktree" title="Create a worktree"/)

  clickTile(app, fooMain, 'refresh')
  await settle()
  assert.deepEqual(repoGithubCalls(app), [`api/repos/github?path=${encodeURIComponent(fooMain)}`])
  assert.equal(app.context.location.hash, '#/')

  clickTile(app, fooMain, 'new-worktree')
  assert.equal(app.elements.get('modal').open, true)
  assert.equal(app.elements.get('modal-text').textContent, 'Name of the new worktree of acme/foo')
  assert.equal(app.context.location.hash, '#/')
})

test('an error tile has no buttons', async () => {
  const { app } = await tilesApp()
  const broken = repoTiles(app)[2]

  assert.equal(broken.text, 'broken x/broken not a git checkout')
  assert.match(broken.html, /<div class="config-error">not a git checkout<\/div>/)
  assert.doesNotMatch(broken.html, /<button|class="counts"|class="version"/)
  assert.ok(!app.calls.includes(`api/repos/github/cached?path=${encodeURIComponent(brokenPath)}`))
})

test('an error tile opens no page', async () => {
  const { app: browser } = await tilesApp()
  assert.match(browser.elements.get('dashboard').innerHTML, new RegExp(`<div class="repo-tile broken" data-path="${brokenPath}">`))
  assert.doesNotMatch(browser.elements.get('dashboard').innerHTML, new RegExp(`<div class="repo-tile broken" data-path="${fooMain}">`))

  clickTile(browser, brokenPath)
  clickTile(browser, brokenPath, null, { metaKey: true })
  assert.equal(browser.context.location.hash, '#/')

  const { app, invoked } = await tilesApp({ inApp: true })
  clickTile(app, brokenPath)
  clickTile(app, brokenPath, null, { metaKey: true })
  await settle()
  assert.deepEqual(invoked, [])
  assert.equal(app.context.location.hash, '#/')

  assert.match(html, /\.repo-tile\.broken \{ cursor: default; \}/)
  assert.match(html, /\.repo-tile\.broken:hover \{ border-color: var\(--line\); \}/)
})

// Returns the URL of the GitHub route of the repo at `path`.
const freshUrl = (path) => `api/repos/github?path=${encodeURIComponent(path)}`

// Returns a reply of the GitHub route fetched now.
const freshNow = () => response(JSON.stringify({ ...fooGithub, fetchedAt: new Date().toISOString() }))

// Sets the GitHub data of the repo at `path` as fetched at `ms`, and as refreshing when `refreshing` is set.
function setGithub(app, path, ms, refreshing = false) {
  const github = { ...fooGithub, fetchedAt: new Date(ms).toISOString(), refreshing }
  app.run(`repoGithub.set(${JSON.stringify(path)}, ${JSON.stringify(github)})`)
}

// Runs one poll of `app` and waits for its fetches.
async function pollOnce(app) {
  await app.run('poll()')
  await settle()
}

test('a repo is due without data or after five minutes', async () => {
  const { app } = await tilesApp({ cached: {} })
  const now = Date.now()
  const nextDue = () => app.run(`nextDueRepo(reposState.repos, ${now})`)
  assert.equal(nextDue(), fooMain)

  setGithub(app, fooMain, now - 299999)
  setGithub(app, orMain, now - 300000)
  assert.equal(nextDue(), orMain)

  setGithub(app, orMain, now - 299999)
  assert.equal(nextDue(), null)
})

test('the scheduler picks due repos in config order', async () => {
  const { app } = await tilesApp({ cached: {}, fresh: freshNow })
  assert.equal(app.run(`nextDueRepo([...reposState.repos].reverse(), ${Date.now()})`), orMain)

  for (let i = 0; i < 3; i += 1) {
    app.run('lastRefreshEnded -= REPO_REFRESH_GAP_MS')
    await pollOnce(app)
  }
  assert.deepEqual(repoGithubCalls(app), [freshUrl(fooMain), freshUrl(orMain)])
})

test('the scheduler waits for the cached data to load', async () => {
  const { app } = await tilesApp({ cached: { [fooMain]: { ...fooGithub, fetchedAt: new Date().toISOString() } }, fresh: freshNow })
  assert.deepEqual(repoGithubCalls(app), [])
  assert.equal(repoTiles(app)[0].text, 'acme-javafoo acme/foo v3.4.1 3 PRs 2 worktrees 0 sessions 0 terminals')

  await pollOnce(app)
  assert.deepEqual(repoGithubCalls(app), [freshUrl(orMain)])
})

test('the scheduler waits three seconds after a refresh ends', async () => {
  const { app } = await tilesApp({ cached: {}, fresh: freshNow })
  await pollOnce(app)
  await pollOnce(app)
  assert.deepEqual(repoGithubCalls(app), [freshUrl(fooMain)])

  const now = Date.now()
  app.run(`lastRefreshEnded = ${now - 2999}`)
  assert.equal(app.run(`nextDueRepo(reposState.repos, ${now})`), null)

  app.run(`lastRefreshEnded = ${now - 3000}`)
  assert.equal(app.run(`nextDueRepo(reposState.repos, ${now})`), orMain)
})

test('only one scheduled refresh runs at a time', async () => {
  const releases = []
  const { app } = await tilesApp({ cached: {}, fresh: () => new Promise((resolve) => releases.push(resolve)) })
  await pollOnce(app)
  assert.deepEqual(repoGithubCalls(app), [freshUrl(fooMain)])
  assert.equal(app.run('repoGithub.get(reposState.repos[0].path).refreshing'), true)

  assert.equal(app.run(`nextDueRepo(reposState.repos, ${Date.now()})`), null)
  app.run('tickRepoRefresh()')
  await settle()
  assert.deepEqual(repoGithubCalls(app), [freshUrl(fooMain)])

  releases[0](freshNow())
  await settle()
  app.run('lastRefreshEnded -= REPO_REFRESH_GAP_MS')
  app.run('tickRepoRefresh()')
  await settle()
  assert.deepEqual(repoGithubCalls(app), [freshUrl(fooMain), freshUrl(orMain)])
})

test('the scheduler skips repos with an error', async () => {
  const { app } = await tilesApp({ cached: {}, fresh: freshNow })
  const now = Date.now()
  assert.equal(app.run(`nextDueRepo(reposState.repos.slice(2), ${now})`), null)

  setGithub(app, fooMain, now)
  setGithub(app, orMain, now)
  assert.equal(app.run(`nextDueRepo(reposState.repos, ${now})`), null)

  app.run('tickRepoRefresh()')
  await settle()
  assert.deepEqual(repoGithubCalls(app), [])
})

test('the scheduler refreshes only on the visible dashboard', async () => {
  const { app } = await tilesApp({ cached: {}, fresh: freshNow })
  app.context.location.hash = prsHashOf(fooMain)
  app.run('tickRepoRefresh()')
  await settle()
  assert.deepEqual(repoGithubCalls(app), [], 'on the PRs page')

  app.context.location.hash = '#/'
  app.context.document.visibilityState = 'hidden'
  app.run('tickRepoRefresh()')
  await settle()
  assert.deepEqual(repoGithubCalls(app), [], 'while hidden')

  app.context.document.visibilityState = 'visible'
  app.run('tickRepoRefresh()')
  await settle()
  assert.deepEqual(repoGithubCalls(app), [freshUrl(fooMain)])
})

test('the refresh button does nothing while its repo refreshes', async () => {
  const releases = []
  const { app } = await tilesApp({ cached: {}, fresh: () => new Promise((resolve) => releases.push(resolve)) })
  await pollOnce(app)
  assert.deepEqual(repoGithubCalls(app), [freshUrl(fooMain)])

  clickTile(app, fooMain, 'refresh')
  await settle()
  assert.deepEqual(repoGithubCalls(app), [freshUrl(fooMain)])

  clickTile(app, orMain, 'refresh')
  await settle()
  assert.deepEqual(repoGithubCalls(app), [freshUrl(fooMain), freshUrl(orMain)], 'another repo refreshes at once')

  releases[0](freshNow())
  releases[1](freshNow())
  await settle()
  clickTile(app, fooMain, 'refresh')
  await settle()
  assert.deepEqual(repoGithubCalls(app), [freshUrl(fooMain), freshUrl(orMain), freshUrl(fooMain)], 'the button skips the gap')
})

test('the PR list shows checked-out PRs, then open PRs without reviews, then open PRs with reviews, then drafts', async () => {
  const pr = (number, fields) => ({ ...prList[1], number, branch: `pr-${number}`, draft: false, reviewers: [], reviewRequested: false, ...fields })
  const reviewed = [{ login: 'carol', state: 'approved' }]
  const prs = [
    pr(1, { draft: true }),
    pr(2, { reviewers: reviewed }),
    pr(3, {}),
    pr(4, { draft: true, branch: 'alice/fix-login' }),
    pr(5, { reviewRequested: true }),
    pr(6, { reviewers: reviewed, branch: 'docs' }),
    pr(7, { reviewers: reviewed }),
    pr(8, { draft: true, reviewers: reviewed }),
  ]
  const repos = plain(prPageRepos)
  repos.repos[0].worktrees.push(fixLogin, { path: '/s/acme/foo/docs', branch: 'docs', head: null })
  const app = await prsApp(repos, prsJson(prs))

  assert.deepEqual(prNumbers(app), [4, 6, 3, 5, 2, 7, 1, 8])

  assert.ok(press(app, 'ArrowDown'))
  assert.ok(press(app, 'ArrowDown'))
  assert.equal(app.run('selectedItem'), 6)
})

// Returns the text of the worktree card.
const worktreeCardText = (app) => textOf(app.elements.get('worktree-card').innerHTML)

// The repos of `selectRepos` with worktrees on the branches of both PRs of `prList`.
const prRepos = () => {
  const repos = plain(selectRepos)
  repos.repos[0].worktrees.push(fixLogin, { path: '/s/acme/foo/docs', branch: 'docs', head: null })
  return repos
}

test('the worktree card is the row of the open PR of its branch as the PRs page shows it', async () => {
  const app = await prsApp(prRepos(), prsJson(prList), worktreeHashOf(fixLogin.path))
  const card = app.elements.get('worktree-card').innerHTML

  assert.equal(worktreeCardText(app), '#12 Fix login alice · +10 −3 acme/foo/fix-login main ← alice/fix-login CI passing · approved')
  assert.match(card, /^\s*<div class="row pr">\s*<div class="body">/)
  assert.doesNotMatch(card, /session-card/)
  assert.deepEqual([...card.matchAll(/data-action="([^"]+)"/g)].map((match) => match[1]), ['review', 'refresh-branch', 'lazygit', 'iterm', 'zed', 'intellij', 'github'])
  assert.match(card, /<span class="ci passing">CI passing<\/span> · <span class="review approved" title="Reviewed by carol \(approved\), dan \(commented\)">approved<\/span>/)
  assert.doesNotMatch(card, /data-number=/)
  assert.deepEqual(prsCalls(app), ['api/prs?path=%2Fs%2Facme%2Ffoo%2Fmain'])
  assert.deepEqual(cachedCalls(app), ['api/prs/cached?path=%2Fs%2Facme%2Ffoo%2Fmain'])

  await app.run('poll()')
  await settle()
  assert.equal(prsCalls(app).length, 1)

  navigate(app, worktreeHashOf('/s/acme/foo/docs'))
  await settle()
  assert.equal(worktreeCardText(app), '#7 Add <b>docs</b> bob · +5 −0 acme/foo/docs main ← docs no CI · no reviews to review draft')
  assert.doesNotMatch(app.elements.get('worktree-card').innerHTML, /<b>/)
  assert.equal(prsCalls(app).length, 1)

  navigate(app, '#/')
  navigate(app, worktreeHashOf(fixLogin.path))
  await settle()
  assert.equal(prsCalls(app).length, 2)
})

test('the worktree card shows no PR without an open PR on its branch', async () => {
  const app = await prsApp(prRepos(), prsJson(prList), worktreeHashOf(pathA))
  assert.equal(worktreeCardText(app), 'acme/foo acme/foo/alpha alpha')
  assert.doesNotMatch(app.elements.get('worktree-card').innerHTML, /row pr/)

  const failed = await prsApp(prRepos(), prsJson([], 'not logged in'), worktreeHashOf(fixLogin.path))
  assert.equal(worktreeCardText(failed), 'acme/foo acme/foo/fix-login alice/fix-login')

  const main = await prsApp(prRepos(), prsJson(prList), worktreeHashOf(fooMain))
  assert.deepEqual(prsCalls(main), [])
  assert.deepEqual(cachedCalls(main), [])
})

test('the worktree card shows the cached PR until the fresh list lands', async () => {
  let release
  const pending = new Promise((resolve) => { release = resolve })
  const stale = [{ ...prList[0], ci: 'pending' }]
  const app = await prsApp(prRepos(), () => pending, worktreeHashOf(fixLogin.path), prsJson(stale))

  assert.match(worktreeCardText(app), /CI running · approved/)
  release(response(JSON.stringify({ error: null, prs: prList })))
  await settle()
  assert.match(worktreeCardText(app), /CI passing · approved/)

  const failed = await prsApp(prRepos(), prsJson([], 'offline'), worktreeHashOf(fixLogin.path), prsJson(stale))
  assert.match(worktreeCardText(failed), /CI running · approved/)
})

test('the row icons show their keys', async () => {
  const repos = plain(prPageRepos)
  repos.repos[0].worktrees.push(fixLogin, selectRepos.repos[0].worktrees[0])
  const app = await prsApp(repos, prsJson(prList))

  // Returns the action, title and PR number of each icon of `row`.
  const icons = (row) => [...row.actions.matchAll(/data-action="([^"]*)" title="([^"]*)" data-number="(\d+)"/g)]
    .map((match) => `${match[1]}: ${match[2]} #${match[3]}`)

  const [checkedOut, fresh] = prRows(app)
  assert.deepEqual(icons(checkedOut), [
    'zed: Open in Zed (e) #12',
    'intellij: Open in IntelliJ (i) #12',
    'github: Open on GitHub (o) #12',
    'refresh: Refresh PR (u) #12',
  ])
  assert.deepEqual(icons(fresh), [
    'zed: Open in Zed (e) #7',
    'intellij: Open in IntelliJ (i) #7',
    'github: Open on GitHub (o) #7',
    'refresh: Refresh PR (u) #7',
  ])

  const [wip] = wipRows(app)
  assert.match(wip.actions, /^\s*<button type="button" class="icon" data-action="zed"/)
  assert.doesNotMatch(app.elements.get('pr-list').innerHTML, /data-action="worktree"/)

  const panel = '<rect x="2" y="2.5" width="12" height="11" rx="1.5"/><path d="M6.5 2.5v11"/>'
  assert.equal(app.run('ACTION_ICONS.worktree'), panel)
  assert.ok(!checkedOut.actions.includes(panel))
})

test('the PRs page states', async () => {
  let release
  const pending = new Promise((resolve) => { release = resolve })
  const app = await prsApp(prPageRepos, () => pending)

  assert.equal(prListText(app), 'loading…')
  assert.equal(prCardText(app), 'acme/foo acme/foo/main')
  release(response(JSON.stringify({ error: null, prs: [] })))
  await settle()
  assert.equal(prListText(app), 'No open PRs.')
  assert.equal(prCardText(app), 'acme/foo acme/foo/main 0 PRs')

  const failed = await prsApp(prPageRepos, () => response(JSON.stringify({ error: 'not logged in' })))
  assert.equal(prListText(failed), 'not logged in')
  assert.equal(prCardText(failed), 'acme/foo acme/foo/main')

  const broken = await prsApp(prPageRepos, () => response('', false, { status: 500 }))
  assert.equal(prListText(broken), '500 api/prs?path=%2Fs%2Facme%2Ffoo%2Fmain')

  const offline = await prsApp(prPageRepos, () => { throw new Error('disconnected') })
  assert.equal(prListText(offline), 'disconnected')

  const unknown = await prsApp(prPageRepos, prsJson(prList), prsHashOf('/s/acme/foo'))
  assert.equal(pageText(unknown), 'not a configured repo')
  assert.deepEqual(prsCalls(unknown), [])
})

test('the PRs page shows the cached list while the fresh list loads', async () => {
  const releases = []
  const fresh = () => new Promise((resolve) => releases.push(resolve))
  const app = await prsApp(prPageRepos, fresh, prsHashOf(fooMain), prsJson(prList))

  assert.deepEqual(prNumbers(app), [12, 7])
  assert.equal(prCardText(app), 'acme/foo acme/foo/main 2 PRs refreshing…')

  press(app, 'ArrowDown')
  releases[0](prsJson([prList[1]])())
  await settle()
  assert.deepEqual(prNumbers(app), [7])
  assert.equal(prCardText(app), 'acme/foo acme/foo/main 1 PR')
  assert.equal(app.run('selectedItem'), null, 'a PR the fresh list drops loses the selection')

  const empty = await prsApp(prPageRepos, fresh, prsHashOf(fooMain), prsJson(null))
  assert.equal(prListText(empty), 'loading…')
  assert.equal(prCardText(empty), 'acme/foo acme/foo/main')
  releases[1](prsJson(prList)())
  await settle()
  assert.deepEqual(prNumbers(empty), [12, 7])
})

test('a cached list that lands after the fresh list is dropped', async () => {
  let release
  const late = () => new Promise((resolve) => { release = resolve })
  const app = await prsApp(prPageRepos, prsJson([prList[1]]), prsHashOf(fooMain), late)

  assert.deepEqual(prNumbers(app), [7])
  release(prsJson(prList)())
  await settle()
  assert.deepEqual(prNumbers(app), [7])
})

test('a failed refresh keeps the cached list below its error', async () => {
  const app = await prsApp(prPageRepos, prsJson([], 'not logged in'), prsHashOf(fooMain), prsJson(prList))

  assert.match(prListText(app), /^not logged in/)
  assert.deepEqual(prNumbers(app), [12, 7])
  assert.equal(prCardText(app), 'acme/foo acme/foo/main 2 PRs')

  typePrFilter(app, 'zzz')
  assert.equal(prListText(app), 'not logged in No branch matches.')
})

test('leaving and reopening the PRs page fetches again', async () => {
  const app = await prsApp(prPageRepos, prsJson(prList))
  press(app, 'ArrowDown')
  typePrFilter(app, 'fix')

  navigate(app, '#/')
  assert.equal(app.run('prsState'), null)
  assert.equal(app.run('selectedItem'), null)
  assert.equal(app.run('prFilter'), '')

  navigate(app, prsHashOf(fooMain))
  await settle()
  assert.equal(prsCalls(app).length, 2)
  assert.equal(app.elements.get('pr-filter').value, '')
  assert.deepEqual(prClasses(app), ['row pr', 'row pr'])

  const releases = []
  const late = await prsApp(prPageRepos, () => new Promise((resolve) => releases.push(resolve)))
  navigate(late, '#/')
  navigate(late, prsHashOf(fooMain))
  releases[1](prsJson([prList[1]])())
  await settle()
  releases[0](prsJson(prList)())
  await settle()
  assert.deepEqual(prNumbers(late), [7], 'a reply for a page left meanwhile is dropped')

  const another = await prsApp(prPageRepos, () => new Promise((resolve) => releases.push(resolve)))
  navigate(another, '#/')
  releases[2](prsJson(prList)())
  await settle()
  assert.equal(another.run('prsState'), null)
  assert.match(another.elements.get('dashboard').innerHTML, /class="repo-tiles"/)
})

test('arrow keys select PRs and stop at the ends', async () => {
  const app = await prsApp(prPageRepos, prsJson(prList))
  const steps = [
    ['ArrowDown', 12, ['row pr selected', 'row pr']],
    ['ArrowDown', 7, ['row pr', 'row pr selected']],
    ['ArrowDown', 7, ['row pr', 'row pr selected']],
    ['ArrowUp', 12, ['row pr selected', 'row pr']],
    ['ArrowUp', 12, ['row pr selected', 'row pr']],
  ]

  for (const [key, number, classes] of steps) {
    assert.ok(press(app, key), `${key} is taken`)
    assert.equal(app.run('selectedItem'), number)
    assert.deepEqual(prClasses(app), classes)
  }

  await app.run('poll()')
  assert.equal(app.run('selectedItem'), 12)

  const fresh = await prsApp(prPageRepos, prsJson(prList))
  assert.ok(press(fresh, 'ArrowUp'))
  assert.equal(fresh.run('selectedItem'), 7)
})

test('slash focuses the PR filter and the filter narrows the rows', async () => {
  const bump = {
    number: 3, title: 'Bump deps', author: 'alice', branch: 'deps', draft: false, additions: 1, deletions: 1, url: 'https://github.com/acme/foo/pull/3',
    ci: 'passing', review: 'commented', reviewers: [{ login: 'carol', state: 'commented' }], reviewRequested: false,
  }
  const app = await prsApp(prPageRepos, prsJson([...prList, bump]))
  const field = app.elements.get('pr-filter')
  const hash = prsHashOf(fooMain)

  assert.ok(press(app, '/'))
  assert.equal(field.focused, true)

  typePrFilter(app, 'alice fix')
  assert.deepEqual(prNumbers(app), [12])
  typePrFilter(app, 'ALICE')
  assert.deepEqual(prNumbers(app), [12, 3])
  typePrFilter(app, '#7')
  assert.deepEqual(prNumbers(app), [7])
  typePrFilter(app, 'deps')
  assert.deepEqual(prNumbers(app), [3])
  typePrFilter(app, 'zzz')
  assert.equal(prListText(app), 'No branch matches.')
  assert.equal(prCardText(app), 'acme/foo acme/foo/main 3 PRs')

  typePrFilter(app, 'alice')
  assert.ok(press(app, 'ArrowDown', {}, field))
  assert.equal(field.focused, false)
  assert.equal(app.run('selectedItem'), 12)

  field.focus()
  assert.ok(press(app, 'ArrowDown', {}, field))
  assert.equal(field.focused, false)
  assert.equal(app.run('selectedItem'), 3)

  field.focus()
  for (const key of ['l', 'c']) assert.equal(press(app, key, {}, field), false, `${key} is text`)
  assert.equal(field.focused, true)
  assert.ok(press(app, 'Escape', {}, field))
  assert.equal(field.focused, false)
  assert.equal(app.context.location.hash, hash)

  await app.run('poll()')
  await settle()
  assert.equal(app.elements.get('pr-filter'), field)
  assert.equal(field.value, 'alice')
  assert.deepEqual(prNumbers(app), [12, 3])
  assert.equal(prsCalls(app).length, 1)

  typePrFilter(app, 'fix')
  assert.equal(app.run('selectedItem'), null, 'a PR the filter hides loses the selection')

  field.focus()
  assert.ok(press(app, 'Enter', {}, field))
  assert.equal(field.focused, false)
  assert.equal(app.run('selectedItem'), 12)
  assert.equal(app.context.location.hash, prHash(fooMain, 12))
})

test('a click on a PR row selects it and opens its PR page', async () => {
  const app = await prsApp(prPageRepos, prsJson(prList))

  clickPr(app, 7)
  assert.equal(app.run('selectedItem'), 7)
  assert.equal(app.context.location.hash, prHash(fooMain, 7))

  clickPr(app, null)
  assert.equal(app.run('selectedItem'), 7)
})

test('a click on a PR row opens its PR page and posts nothing', async () => {
  const { app, posts } = await checkoutApp()

  clickPr(app, 12)
  await settle()
  assert.deepEqual(posts, [])
  assert.equal(app.run('selectedItem'), 12)
  assert.equal(app.context.location.hash, prHash(fooMain, 12))
})

test('a click on a checked-out PR row opens its worktree page', async () => {
  const repos = plain(prPageRepos)
  repos.repos[0].worktrees.push(fixLogin)
  const { app, posts } = await checkoutApp(repos)

  clickPr(app, 12)
  await settle()
  assert.deepEqual(posts, [])
  assert.equal(app.run('selectedItem'), 12)
  assert.equal(app.context.location.hash, worktreeHashOf(fixLogin.path))
})

test('a click on a checked-out PR row whose refresh runs posts nothing', async () => {
  const repos = plain(prPageRepos)
  repos.repos[0].worktrees.push(fixLogin)
  const { app, posts } = await checkoutApp(repos)

  app.run('prRefreshing.add(prBusyKey(reposState.repos[0].path, prsState.prs.find((pr) => pr.number === 12)))')
  clickPr(app, 12)
  await settle()
  assert.deepEqual(posts, [])
})

// Returns the worktree rows of the PRs page, each with its class, its path, its body text, its chips text and its icons HTML.
const wipRows = (app) => [...app.elements.get('pr-list').innerHTML.matchAll(/<div class="(row wip[^"]*)" data-path="([^"]*)">\s*<div class="body">([\s\S]*?)<\/div>\s*<div class="foot">\s*<div class="pr-chips">([\s\S]*?)<\/div>\s*<div class="actions">([\s\S]*?)<\/div>/g)]
  .map((match) => ({ class: match[1], path: match[2], text: textOf(match[3]), chips: textOf(match[4]), actions: match[5] }))

// Returns the `api/worktrees/stats?path=…` URLs the dashboard fetched.
const statsCalls = (app) => app.calls.filter((url) => url.startsWith('api/worktrees/stats?path='))

// Returns a reply function that answers `api/worktrees/stats` with `worktrees`.
const statsJson = (worktrees) => () => response(JSON.stringify({ worktrees }))

// The stats of `pathA` with a commit and of `pathB` without one.
const fooStats = [
  { path: pathA, title: 'feat: <b>alpha</b> work', additions: 4, deletions: 1 },
  { path: pathB, title: null, additions: 0, deletions: 0 },
  { path: fixLogin.path, title: 'fix: login', additions: 9, deletions: 9 },
]

test('worktrees without a PR show above the PRs with their first commit, branch, line counts and path', async () => {
  const repos = plain(selectRepos)
  repos.repos[0].worktrees.push(fixLogin)
  const app = await prsApp(repos, prsJson(prList), prsHashOf(fooMain), undefined, statsJson(fooStats))
  const html = app.elements.get('pr-list').innerHTML

  assert.deepEqual(wipRows(app).map((row) => [row.path, row.text, row.chips]), [
    [pathA, 'feat: <b>alpha</b> work +4 −1 acme/foo/alpha alpha', 'in progress'],
    [pathB, '--- +0 −0 acme/foo/beta beta', 'in progress'],
  ])
  assert.doesNotMatch(html, /<b>/)
  assert.ok(html.indexOf('row wip') < html.indexOf('row pr'), 'the worktrees come before the PRs')
  assert.deepEqual(prNumbers(app), [12, 7])
  assert.deepEqual(statsCalls(app), ['api/worktrees/stats?path=%2Fs%2Facme%2Ffoo%2Fmain'])

  const icons = [...wipRows(app)[0].actions.matchAll(/data-action="([^"]*)" title="([^"]*)" data-path="([^"]*)"/g)]
    .map((match) => `${match[1]}: ${match[2]} ${match[3]}`)
  assert.deepEqual(icons, [
    `zed: Open in Zed (e) ${pathA}`,
    `intellij: Open in IntelliJ (i) ${pathA}`,
    `refresh: Refresh line counts (u) ${pathA}`,
  ])

  await app.run('poll()')
  await settle()
  assert.equal(statsCalls(app).length, 1)

  repos.repos[0].worktrees.push({ path: '/s/acme/foo/gamma', branch: 'gamma', head: null })
  await app.run('poll()')
  await settle()
  assert.equal(statsCalls(app).length, 2, 'a new worktree fetches the stats again')
  assert.equal(wipRows(app)[2].text, '--- acme/foo/gamma gamma')
  assert.equal(wipRows(app)[0].text, 'feat: <b>alpha</b> work +4 −1 acme/foo/alpha alpha')
})

test('worktrees without stats show --- and no line counts, and show above No open PRs.', async () => {
  const app = await prsApp(selectRepos, prsJson([]))

  assert.deepEqual(wipRows(app).map((row) => row.text), ['--- acme/foo/alpha alpha', '--- acme/foo/beta beta'])
  assert.match(prListText(app), /No open PRs\.$/)

  const failed = await prsApp(selectRepos, prsJson([], 'not logged in'))
  assert.match(prListText(failed), /^not logged in --- acme\/foo\/alpha alpha/)
  assert.doesNotMatch(prListText(failed), /No open PRs/)
})

// A worktree without a PR on the branch `bell`.
const bell = { path: '/s/acme/foo/bell', branch: 'bell', head: null }

// The repos of `prPageRepos` with the worktree `bell`.
const bellRepos = () => {
  const repos = plain(prPageRepos)
  repos.repos[0].worktrees.push(bell)
  return repos
}

test('a worktree row shows its title and line counts, then its path line, then its branch', async () => {
  const stats = statsJson([{ path: bell.path, title: 'Add the bell icon', additions: 3, deletions: 1 }])
  const app = await prsApp(bellRepos(), prsJson(prList), prsHashOf(fooMain), undefined, stats)

  assert.deepEqual(wipRows(app).map((row) => row.text), ['Add the bell icon +3 −1 acme/foo/bell bell'])
  assert.match(app.elements.get('pr-list').innerHTML, new RegExp([
    '<div class="body">',
    '<span class="name">Add the bell icon</span>',
    '<span class="label end"><span class="added">\\+3</span> <span class="deleted">−1</span></span>',
    '<span class="label path"><span class="marker">acme/foo/bell</span></span>',
    '<span class="label">bell</span>',
    '</div>',
  ].join('\\s*')))
})

test('a worktree row without line counts keeps an empty right cell on its title line', async () => {
  const app = await prsApp(bellRepos(), prsJson(prList))

  assert.deepEqual(wipRows(app).map((row) => row.text), ['--- acme/foo/bell bell'])
  assert.match(app.elements.get('pr-list').innerHTML, /<div class="body">\s*<span class="name">---<\/span>\s*<span class="label end"><\/span>\s*<span class="label path">/)
})

test('the filter matches the title, branch and path of a worktree without a PR', async () => {
  const app = await prsApp(selectRepos, prsJson(prList), prsHashOf(fooMain), undefined, statsJson(fooStats))

  typePrFilter(app, 'alpha work')
  assert.deepEqual(wipRows(app).map((row) => row.path), [pathA])
  assert.deepEqual(prNumbers(app), [])

  typePrFilter(app, 'beta')
  assert.deepEqual(wipRows(app).map((row) => row.path), [pathB])

  typePrFilter(app, 'login')
  assert.deepEqual(wipRows(app), [])
  assert.deepEqual(prNumbers(app), [12])

  typePrFilter(app, 'zzz')
  assert.equal(prListText(app), 'No branch matches.')
})

test('arrow keys move from the worktrees without a PR to the PRs', async () => {
  const app = await prsApp(selectRepos, prsJson(prList))

  for (const expected of [pathA, pathB, 12, 7, 7]) {
    assert.ok(press(app, 'ArrowDown'))
    assert.equal(app.run('selectedItem'), expected)
  }
  assert.deepEqual(wipRows(app).map((row) => row.class), ['row wip', 'row wip'])

  for (const expected of [12, pathB, pathA, pathA]) {
    assert.ok(press(app, 'ArrowUp'))
    assert.equal(app.run('selectedItem'), expected)
  }
  assert.deepEqual(wipRows(app).map((row) => row.class), ['row wip selected', 'row wip'])

  typePrFilter(app, 'beta')
  assert.equal(app.run('selectedItem'), null, 'a worktree the filter hides loses the selection')
})

// Clicks the row of the worktree at `path` with `modifiers`.
function clickWip(app, path, modifiers = {}) {
  const row = { dataset: { path } }
  const target = { closest: (selector) => (selector === '.row.wip' ? row : null) }
  app.elements.get('pr-list').dispatch('click', { target, ...modifiers })
}

// Clicks the icon of `action` on the row of the worktree at `path`.
function clickWipIcon(app, path, action) {
  const button = { dataset: { action, path } }
  const target = { closest: (selector) => (selector === 'button[data-action]' ? button : null) }
  app.elements.get('pr-list').dispatch('click', { target })
}

test('the keys and icons of a worktree without a PR open it', async () => {
  const { app, posts } = await checkoutApp(plain(selectRepos))

  press(app, 'ArrowDown')
  press(app, 'ArrowDown')
  assert.equal(app.run('selectedItem'), pathB)
  assert.deepEqual(wipRows(app).map((row) => row.class), ['row wip', 'row wip selected'])

  assert.equal(press(app, 'o'), false, 'o has no worktree action')
  for (const key of ['e', 'i']) assert.ok(press(app, key), `${key} is taken`)
  clickWipIcon(app, pathA, 'zed')
  await settle()
  assert.deepEqual(posts, [
    `api/open/zed?path=${encodeURIComponent(pathB)}`,
    `api/open/intellij?path=${encodeURIComponent(pathB)}`,
    `api/open/zed?path=${encodeURIComponent(pathA)}`,
  ])
  assert.equal(app.context.location.hash, prsHashOf(fooMain))

  assert.ok(press(app, 'c'))
  assert.equal(app.context.location.hash, worktreeHashOf(pathB))

  navigate(app, prsHashOf(fooMain))
  await settle()
  clickWip(app, pathA)
  assert.equal(app.context.location.hash, worktreeHashOf(pathA))
  assert.equal(app.run('selectedItem'), pathA)
  assert.ok(!posts.some((url) => url.startsWith('api/prs/checkout')))
})

test('u refetches the line counts of a worktree without a PR', async () => {
  let title = 'first'
  const stats = () => statsJson([{ path: pathA, title, additions: 1, deletions: 0 }])()
  const app = await prsApp(selectRepos, prsJson(prList), prsHashOf(fooMain), undefined, stats)

  press(app, 'ArrowDown')
  title = 'second'
  assert.ok(press(app, 'u'))
  assert.equal(wipRows(app)[0].text, 'first +1 −0 acme/foo/alpha alpha', 'the shown stats stay while the fetch runs')
  await settle()
  assert.equal(statsCalls(app).length, 2)
  assert.equal(wipRows(app)[0].text, 'second +1 −0 acme/foo/alpha alpha')
})

test('Cmd+click on a worktree without a PR opens its worktree page in a new app window', async () => {
  const { app, posts } = await checkoutApp(plain(selectRepos))
  const opened = appOpener(app)

  clickWip(app, pathA, { metaKey: true })
  await settle()
  assert.equal(app.run('selectedItem'), pathA)
  assert.deepEqual(opened, [worktreeHashOf(pathA)])
  assert.deepEqual(posts, [])
})

test('a click on a worktree row without a PR opens its worktree page', async () => {
  const { app } = await checkoutApp(plain(selectRepos))

  clickWip(app, pathA)
  await settle()
  assert.equal(app.run('selectedItem'), pathA)
  assert.equal(app.context.location.hash, worktreeHashOf(pathA))
})

test('back keys on the PRs page go to the home page', async () => {
  for (const [key, modifiers] of [['l'], ['Escape'], ['[', { metaKey: true }]]) {
    const app = await prsApp(prPageRepos, prsJson(prList))

    assert.ok(press(app, key, modifiers), `${key} is taken`)
    assert.equal(app.context.location.hash, '#/')
  }

  const app = await prsApp(prPageRepos, prsJson(prList))
  press(app, '?', { shiftKey: true })
  assert.match(shortcutsText(app), /PRs page l Esc ⌘\[ Go back ↑ ↓ Move the selection/)
})

const encodedFixLogin = '%2Fs%2Facme%2Ffoo%2Ffix-login'

// Returns the checkout URL of PR `number` of `fooMain`.
const checkoutUrl = (number) => `api/prs/checkout?path=%2Fs%2Facme%2Ffoo%2Fmain&number=${number}`

// Returns a dashboard on the PRs page of `fooMain` after one poll, with fake terminal classes, the POST URLs, and the hash at each `api/repos` fetch.
// It answers `api/repos` with `repos`, `api/sessions` with `sessions`, `POST api/prs/open` with `openReply()`,
// and each checkout and PR view with the reply a test passes to the next of `checkouts` and `views`.
async function checkoutApp(repos = plain(prPageRepos), openReply = () => response('', true, { status: 204 }), sessions = []) {
  const posts = []
  const checkouts = []
  const views = []
  const reposHashes = []
  const app = dashboard({
    fetcher: (url, options) => {
      if (options?.method === 'POST') {
        posts.push(url)
        if (url.startsWith('api/prs/checkout?')) return new Promise((resolve) => checkouts.push(resolve))
        if (url.startsWith('api/prs/open?')) return openReply()
        return response('', true, { status: 204 })
      }
      if (url === 'api/repos') {
        reposHashes.push(app.context.location.hash)
        return response(JSON.stringify(repos))
      }
      if (url === 'api/sessions') return sessionsReply(sessions.map(sessionEntry))
      if (url.startsWith('api/prs?path=')) return prsJson(prList)()
      if (url.startsWith('api/prs/view?')) return new Promise((resolve) => views.push(resolve))
      return response('', false, { status: 404 })
    },
  })
  const stubs = terminalStubs(app)
  app.context.location.hash = prsHashOf(fooMain)
  await app.run('poll()')
  await settle()
  return { app, posts, checkouts, views, repos, reposHashes, ...stubs }
}

// Answers the first pending checkout with the path of `worktree`, which `api/repos` lists from then on, and waits for the board.
async function finishCheckout({ checkouts, repos }, worktree = fixLogin) {
  repos.repos[0].worktrees.push(worktree)
  checkouts.shift()(response(JSON.stringify({ path: worktree.path })))
  await settle()
}

// Clicks the icon of `action` on the row of PR `number`.
function clickPrIcon(app, number, action) {
  const button = { dataset: { action, number: String(number) } }
  const target = { closest: (selector) => (selector === 'button[data-action]' ? button : null) }
  app.elements.get('pr-list').dispatch('click', { target })
}

test('c on a checked-out PR goes to its worktree page', async () => {
  const repos = plain(prPageRepos)
  repos.repos[0].worktrees.push(fixLogin)

  for (const key of ['c', 'Enter']) {
    const { app, posts } = await checkoutApp(repos)
    press(app, 'ArrowDown')

    assert.ok(press(app, key), `${key} is taken`)
    await settle()
    assert.equal(app.context.location.hash, worktreeHashOf(fixLogin.path))
    assert.deepEqual(posts, [])
  }
})

test('Enter on a new PR opens its PR page and posts nothing', async () => {
  const { app, posts } = await checkoutApp()
  press(app, 'ArrowDown')

  assert.ok(press(app, 'Enter'))
  await settle()
  assert.equal(app.context.location.hash, prHash(fooMain, 12))
  assert.equal(app.run('selectedItem'), 12)
  assert.deepEqual(posts, [])
})

test('c on a new PR checks it out, reloads the repos, then goes to the worktree page', async () => {
  const stubs = await checkoutApp()
  const { app, posts, reposHashes } = stubs
  const hash = prsHashOf(fooMain)
  press(app, 'ArrowDown')

  assert.ok(press(app, 'c'))
  await settle()
  assert.deepEqual(posts, [checkoutUrl(12)])
  assert.deepEqual(prClasses(app), ['row pr selected busy', 'row pr'])
  assert.match(prRows(app)[0].text, /checking out…/)
  assert.equal(app.context.location.hash, hash)
  assert.deepEqual(reposHashes, [hash])

  await finishCheckout(stubs)
  assert.deepEqual(reposHashes, [hash, hash])
  assert.equal(app.context.location.hash, worktreeHashOf(fixLogin.path))
  assert.equal(app.run('prBusy.size'), 0)
  assert.deepEqual(prClasses(app), ['row pr selected', 'row pr'])
  assert.match(prRows(app)[0].text, /−3 acme\/foo\/fix-login main ← alice\/fix-login/)
})

test('a second key during a checkout sends nothing', async () => {
  const stubs = await checkoutApp()
  const { app, posts } = stubs
  press(app, 'ArrowDown')

  assert.ok(press(app, 'c'))
  press(app, 'c')
  press(app, 'e')
  clickPrIcon(app, 12, 'zed')
  await settle()
  assert.deepEqual(posts, [checkoutUrl(12)])

  await finishCheckout(stubs)
  assert.deepEqual(posts, [checkoutUrl(12)])
  assert.equal(app.context.location.hash, worktreeHashOf(fixLogin.path))
})

test('r opens a claude tab on the worktree page', async () => {
  const stubs = await checkoutApp()
  const { app, posts, sockets } = stubs
  press(app, 'ArrowDown')

  assert.ok(press(app, 'r'))
  await finishCheckout(stubs)
  assert.equal(app.context.location.hash, worktreeHashOf(fixLogin.path))
  assert.equal(sockets.length, 1)
  assert.equal(sockets[0].url, `ws://127.0.0.1:8731/api/terminal?path=${encodedFixLogin}&program=claude&name=claude&cols=100&rows=30`)
  assert.deepEqual(tabNames(app), ['claude*'])

  clickTab(app, 'add')
  assert.deepEqual(tabNames(app), ['claude', 'shell 1*'])

  navigate(app, prsHashOf(fooMain))
  await settle()
  press(app, 'ArrowDown')
  assert.ok(press(app, 'r'))
  await settle()
  assert.equal(app.context.location.hash, worktreeHashOf(fixLogin.path))
  assert.equal(sockets.length, 2)
  assert.deepEqual(tabNames(app), ['claude*', 'shell 1'])
  assert.deepEqual(posts, [checkoutUrl(12)])
})

test('e and i check out, then open the editor and stay on the PRs page', async () => {
  for (const [key, tool] of [['e', 'zed'], ['i', 'intellij']]) {
    const stubs = await checkoutApp()
    const { app, posts, sockets } = stubs
    const open = `api/open/${tool}?path=${encodedFixLogin}`
    press(app, 'ArrowDown')

    assert.ok(press(app, key), `${key} is taken`)
    await finishCheckout(stubs)
    assert.deepEqual(posts, [checkoutUrl(12), open])
    assert.equal(app.context.location.hash, prsHashOf(fooMain))
    assert.equal(sockets.length, 0)

    assert.ok(press(app, key))
    await settle()
    assert.deepEqual(posts, [checkoutUrl(12), open, open])
  }
})

// The agent worktree in a temp folder on the branch of PR 12.
const agentWorktree = { path: '/private/tmp/claude-502/agent', branch: 'alice/fix-login', head: null }
const agentMessage = 'PR #12 is checked out in an agent worktree at /private/tmp/claude-502/agent.'

// Makes the `tell` of `app` collect the messages in `app.context.messages`.
function collectMessages(app) {
  app.context.messages = []
  app.run('tell = async (message) => { messages.push(message) }')
}

test('c and e on a PR that an agent worktree holds tell its path and open nothing', async () => {
  for (const key of ['c', 'e']) {
    const stubs = await checkoutApp()
    const { app, posts, sockets } = stubs
    collectMessages(app)
    press(app, 'ArrowDown')

    assert.ok(press(app, key), `${key} is taken`)
    await finishCheckout(stubs, agentWorktree)
    assert.equal(app.context.location.hash, prsHashOf(fooMain), key)
    assert.deepEqual(app.context.messages, [agentMessage], key)
    assert.deepEqual(posts, [checkoutUrl(12)], key)
    assert.equal(sockets.length, 0, key)
    assert.equal(app.run('prBusy.size'), 0, key)
  }
})

test('o posts to the PR open route', async () => {
  const { app, posts, checkouts } = await checkoutApp()
  press(app, 'ArrowDown')

  assert.ok(press(app, 'o'))
  await settle()
  assert.deepEqual(posts, ['api/prs/open?path=%2Fs%2Facme%2Ffoo%2Fmain&number=12'])
  assert.equal(checkouts.length, 0)
  assert.equal(app.context.location.hash, prsHashOf(fooMain))
  assert.notEqual(app.elements.get('modal').open, true)

  const failing = await checkoutApp(plain(prPageRepos), () => response('not logged in\n', false))
  press(failing.app, 'ArrowDown')
  assert.ok(press(failing.app, 'o'))
  await settle()
  assert.equal(failing.app.elements.get('modal').open, true)
  assert.equal(failing.app.elements.get('modal-text').textContent, 'Could not open PR #12 in GitHub: not logged in')
})

test('the row icons run the same actions', async () => {
  const repos = plain(prPageRepos)
  repos.repos[0].worktrees.push(fixLogin)
  const stubs = await checkoutApp(repos)
  const { app, posts } = stubs

  for (const row of prRows(app)) assert.match(row.actions, /^\s*<button type="button" class="icon" data-action="zed"/)
  assert.doesNotMatch(app.elements.get('pr-list').innerHTML, /data-action="worktree"/)

  for (const action of ['zed', 'intellij', 'github']) {
    clickPrIcon(app, 12, action)
    await settle()
  }
  assert.deepEqual(posts, [
    `api/open/zed?path=${encodedFixLogin}`,
    `api/open/intellij?path=${encodedFixLogin}`,
    'api/prs/open?path=%2Fs%2Facme%2Ffoo%2Fmain&number=12',
  ])
  assert.equal(app.context.location.hash, prsHashOf(fooMain))

  const docs = { path: '/s/acme/foo/docs', branch: 'docs', head: null }
  clickPrIcon(app, 7, 'zed')
  await settle()
  assert.deepEqual(posts.slice(3), [checkoutUrl(7)])
  assert.deepEqual(prClasses(app), ['row pr', 'row pr busy'])

  await finishCheckout(stubs, docs)
  assert.deepEqual(posts.slice(4), [`api/open/zed?path=${encodeURIComponent(docs.path)}`])
  assert.equal(app.context.location.hash, prsHashOf(fooMain))
})

test('Cmd+click on a checked-out PR opens its worktree page in a new app window', async () => {
  const repos = plain(prPageRepos)
  repos.repos[0].worktrees.push(fixLogin)
  const { app, posts } = await checkoutApp(repos)
  const opened = appOpener(app)

  clickPr(app, 12, { metaKey: true })
  await settle()
  assert.deepEqual(opened, [worktreeHashOf(fixLogin.path)])
  assert.deepEqual(posts, [])
  assert.equal(app.context.location.hash, prsHashOf(fooMain))
  assert.equal(app.run('selectedItem'), 12)
})

test('Cmd+click on a new PR opens its PR page in a new app window', async () => {
  const { app, posts } = await checkoutApp()
  const opened = appOpener(app)

  clickPr(app, 12, { metaKey: true })
  await settle()
  assert.deepEqual(opened, [prHash(fooMain, 12)])
  assert.deepEqual(posts, [])
  assert.equal(app.context.location.hash, prsHashOf(fooMain))
  assert.equal(app.run('selectedItem'), 12)
})

test('Cmd+click on a PR in a browser only selects it', async () => {
  const { app, posts } = await checkoutApp()

  clickPr(app, 12, { metaKey: true })
  await settle()
  assert.deepEqual(posts, [])
  assert.equal(app.run('selectedItem'), 12)
  assert.equal(app.context.location.hash, prsHashOf(fooMain))
})

test('a failed checkout tells the error and clears the busy state', async () => {
  const { app, posts, checkouts, reposHashes } = await checkoutApp()
  const hash = prsHashOf(fooMain)
  const modal = app.elements.get('modal')
  press(app, 'ArrowDown')

  assert.ok(press(app, 'c'))
  checkouts.shift()(response('Branch x exists locally without a worktree', false, { status: 409 }))
  await settle()
  assert.equal(modal.open, true)
  assert.equal(app.elements.get('modal-text').textContent, 'Could not check out PR #12: Branch x exists locally without a worktree')
  assert.deepEqual(prClasses(app), ['row pr selected', 'row pr'])
  assert.equal(app.run('prBusy.size'), 0)
  assert.equal(app.context.location.hash, hash)
  assert.deepEqual(reposHashes, [hash])

  closeModal(app, '')
  assert.ok(press(app, 'c'))
  checkouts.shift()({ ...response('', false, { status: 500 }), statusText: 'Internal Server Error' })
  await settle()
  assert.equal(app.elements.get('modal-text').textContent, 'Could not check out PR #12: 500 Internal Server Error')
  assert.deepEqual(posts, [checkoutUrl(12), checkoutUrl(12)])
  assert.equal(app.context.location.hash, hash)
})

test('leaving the PRs page during a checkout stays where the user went', async () => {
  for (const key of ['c', 'r']) {
    const stubs = await checkoutApp()
    const { app, sockets, reposHashes } = stubs
    press(app, 'ArrowDown')

    assert.ok(press(app, key), `${key} is taken`)
    navigate(app, '#/')
    await finishCheckout(stubs)
    assert.deepEqual(reposHashes, [prsHashOf(fooMain), '#/'])
    assert.equal(app.context.location.hash, '#/')
    assert.equal(sockets.length, 0)
  }

  const stubs = await checkoutApp()
  const { app, posts } = stubs
  press(app, 'ArrowDown')

  assert.ok(press(app, 'e'))
  navigate(app, '#/')
  await finishCheckout(stubs)
  assert.deepEqual(posts, [checkoutUrl(12), `api/open/zed?path=${encodedFixLogin}`])
  assert.equal(app.context.location.hash, '#/')
})

// Returns the view URL of PR `number` of `fooMain`.
const viewUrl = (number) => `api/prs/view?path=%2Fs%2Facme%2Ffoo%2Fmain&number=${number}`

// Returns the `api/prs/view` URLs the dashboard fetched.
const viewCalls = (app) => app.calls.filter((url) => url.startsWith('api/prs/view?'))

test('u refreshes the selected PR and replaces its row', async () => {
  const { app, views } = await checkoutApp()
  press(app, 'ArrowDown')

  assert.ok(press(app, 'u'))
  press(app, 'u')
  assert.deepEqual(viewCalls(app), [viewUrl(12)], 'a second key during a refresh sends nothing')
  assert.deepEqual(prClasses(app), ['row pr selected busy', 'row pr'])
  assert.match(prRows(app)[0].text, /refreshing…/)

  views.shift()(response(JSON.stringify({ error: null, pr: { ...prList[0], title: 'Fix login v2', ci: 'failing' } })))
  await settle()
  assert.deepEqual(prClasses(app), ['row pr selected', 'row pr'])
  assert.equal(prRows(app)[0].text, '#12 Fix login v2 alice · +10 −3 main ← alice/fix-login CI failing · approved')
  assert.equal(app.run('prRefreshing.size'), 0)
  assert.equal(prsCalls(app).length, 1)
})

test('the refresh icon drops a PR that is no longer open', async () => {
  const { app, views } = await checkoutApp()

  clickPrIcon(app, 7, 'refresh')
  assert.deepEqual(viewCalls(app), [viewUrl(7)])
  views.shift()(response(JSON.stringify({ error: null, pr: null })))
  await settle()
  assert.deepEqual(prNumbers(app), [12])
  assert.equal(prCardText(app), 'acme/foo acme/foo/main 1 PR')
})

test('a failed refresh tells the error and keeps the row', async () => {
  const { app, views } = await checkoutApp()
  press(app, 'ArrowDown')

  assert.ok(press(app, 'u'))
  views.shift()(response(JSON.stringify({ error: 'not logged in', pr: null })))
  await settle()
  assert.equal(app.elements.get('modal').open, true)
  assert.equal(app.elements.get('modal-text').textContent, 'Could not refresh PR #12: not logged in')
  assert.deepEqual(prNumbers(app), [12, 7])
  assert.deepEqual(prClasses(app), ['row pr selected', 'row pr'])

  closeModal(app, '')
  assert.ok(press(app, 'u'))
  views.shift()(response('', false, { status: 500 }))
  await settle()
  assert.equal(app.elements.get('modal-text').textContent, `Could not refresh PR #12: 500 ${viewUrl(12)}`)
  assert.deepEqual(prNumbers(app), [12, 7])
})

test('back from a page entered from a PRs page restores its selection and filter', async () => {
  const repos = plain(prPageRepos)
  repos.repos[0].worktrees.push(fixLogin)
  const fixSession = { ...session, org: 'acme', repo: 'foo', branch: 'fix-login', id: 's2', dir: 'api/file/acme/foo/fix-login/s2/', worktree: fixLogin.path }

  for (const [key, modifiers] of [['l'], ['Escape'], ['[', { metaKey: true }]]) {
    const { app } = await checkoutApp(repos, undefined, [fixSession])
    typePrFilter(app, 'fix')
    press(app, 'ArrowDown')

    assert.ok(press(app, 'c'))
    await settle()
    app.window.dispatch('hashchange')
    assert.equal(app.context.location.hash, '#/acme/foo/fix-login/s2')
    assert.equal(app.run('prFilter'), '')

    await settle()
    navigate(app, worktreeHashOf(fixLogin.path))

    assert.ok(press(app, key, modifiers), `${key} is taken`)
    assert.equal(app.context.location.hash, prsHashOf(fooMain))
    app.window.dispatch('hashchange')
    await settle()
    assert.equal(app.elements.get('pr-filter').value, 'fix')
    assert.deepEqual(prClasses(app), ['row pr selected'])
    assert.equal(app.run('selectedItem'), 12)
  }
})

test('a worktree page opened another way returns to the home page', async () => {
  const repos = plain(prPageRepos)
  repos.repos[0].worktrees.push(fixLogin)
  const { app } = await checkoutApp(repos)
  press(app, 'ArrowDown')

  assert.ok(press(app, 'c'))
  await settle()
  app.window.dispatch('hashchange')

  navigate(app, '#/')
  navigate(app, worktreeHashOf(fixLogin.path))
  assert.ok(press(app, 'Escape'))
  assert.equal(app.context.location.hash, '#/')
})

// Returns a dashboard on the worktree page of `path` after one poll, with fake terminal classes, the instances they create and the URLs it posts.
// It answers `api/repos` with `prRepos()`, `api/sessions` with `sessions`, `api/prs?path=…` with `prsReply()`, `api/prs/cached?path=…` with 404, `api/terminals` with `terminalsReply()`,
// `api/notifications` with `notifications` and `reviewed`, and each post with `postReply()`.
// Its `tell` collects the messages in `app.context.messages`.
async function reviewApp(
  path = fixLogin.path,
  sessions = [],
  prsReply = prsJson(prList),
  terminalsReply = () => response('', false, { status: 404 }),
  postReply = () => response('', true, { status: 204 }),
  notifications = [],
  reviewed = [],
) {
  const posts = []
  const app = dashboard({
    fetcher: (url, options) => {
      if (options?.method === 'POST') {
        posts.push(url)
        return postReply()
      }
      if (url === 'api/repos') return response(JSON.stringify(prRepos()))
      if (url === 'api/sessions') return sessionsReply(sessions.map(sessionEntry))
      if (url === 'api/terminals') return terminalsReply()
      if (url === 'api/notifications') return response(JSON.stringify({ notifications, reviewed }))
      if (url.startsWith('api/prs?path=')) return prsReply()
      return response('', false, { status: 404 })
    },
  })
  const stubs = terminalStubs(app)
  app.context.messages = []
  app.run('tell = async (message) => { messages.push(message) }')
  app.context.location.hash = worktreeHashOf(path)
  await app.run('poll()')
  await settle()
  return { app, posts, ...stubs }
}

// Returns the socket URL of a new review tab on `fixLogin` with the encoded tab name `name`.
const reviewUrl = (name) => `ws://127.0.0.1:8731/api/terminal?path=${encodedFixLogin}&program=review&name=${name}&cols=100&rows=30`

test('r opens a review tab on a worktree with an open PR', async () => {
  const { app, sockets } = await reviewApp()

  assert.ok(press(app, 'r'))
  assert.equal(sockets[0].url, reviewUrl('review'))
  assert.deepEqual(tabNames(app), ['review*'])

  assert.ok(press(app, 'r'))
  assert.equal(sockets[1].url, reviewUrl('review%202'))
  assert.deepEqual(tabNames(app), ['review', 'review 2*'])

  const [first] = tabsOf(app, fixLogin.path)
  clickTab(app, 'close', first.id)
  assert.ok(press(app, 'r'))
  assert.equal(sockets[2].url, reviewUrl('review'))
  assert.deepEqual(tabNames(app), ['review 2', 'review*'])
})

test('r opens a review tab from the GitHub item and from a session item', async () => {
  const github = await reviewApp()
  navigate(github.app, githubHashOf(fixLogin.path))

  assert.ok(press(github.app, 'r'))
  assert.equal(github.app.context.location.hash, worktreeHashOf(fixLogin.path))
  assert.equal(github.sockets[0].url, reviewUrl('review'))
  assert.deepEqual(tabNames(github.app), ['review*'])

  const { app, sockets } = await reviewApp(fixLogin.path, [sessionAt('s1', fixLogin.path)])
  navigate(app, '#/o/r/main/s1')
  await settle()

  assert.ok(press(app, 'r'))
  assert.equal(app.context.location.hash, worktreeHashOf(fixLogin.path))
  assert.equal(sockets[0].url, reviewUrl('review'))
  assert.deepEqual(tabNames(app), ['review*'])
})

test('r does nothing without an open PR', async () => {
  const pending = () => new Promise(() => {})

  for (const [path, prsReply] of [[pathA, undefined], [fooMain, undefined], [fixLogin.path, pending]]) {
    const { app, sockets } = await reviewApp(path, [], prsReply)

    assert.equal(press(app, 'r'), false, path)
    assert.equal(sockets.length, 0, path)
  }

  for (const [path, prsReply] of [[pathA, undefined], [fixLogin.path, pending]]) {
    const { app, sockets } = await reviewApp(path, [sessionAt('s1', path)], prsReply)
    navigate(app, '#/o/r/main/s1')
    await settle()

    assert.equal(press(app, 'r'), false, path)
    assert.equal(sockets.length, 0, path)
  }
})

test('a review tab of another window takes its name', async () => {
  const reviewOnServer = { id: 8, path: fixLogin.path, program: 'review', name: 'review', renamed: false, state: 'idle', command: null }
  const { app, sockets } = await reviewApp(fixLogin.path, [], undefined, () => terminalsReply([reviewOnServer]))

  assert.ok(press(app, 'r'))
  assert.equal(sockets.at(-1).url, reviewUrl('review%202'))
  assert.deepEqual(tabsOf(app, fixLogin.path).map((tab) => tab.name), ['review', 'review 2'])
})

test('r in a terminal or with Cmd starts no review', async () => {
  const { app, sockets } = await reviewApp()

  assert.equal(press(app, 'r', {}, { closest: (selector) => (selector === '#term-view' ? {} : null) }), false)
  assert.equal(press(app, 'r', { metaKey: true }), false)
  assert.equal(sockets.length, 0)
})

test('r on a session item with unsaved changes asks first', async () => {
  const api = fileApi({ 'spec.md': '# Spec\n' })
  const app = dashboard({ fetcher: (url, options) => (url.startsWith('api/prs?path=') ? prsJson(prList)() : api.fetcher(url, options)) })
  const { sockets } = terminalStubs(app)
  app.context.session = { ...editSession, worktree: fixLogin.path }
  app.context.repos = prRepos()
  app.run('state.sessions = [session]')
  app.run('reposState = repos')
  const href = app.run('fileHref(session, "spec.md")')
  navigate(app, href)
  await settle()

  press(app, 'w')
  editor(app).value = '# Typed\n'
  assert.ok(press(app, 'r'))
  assert.equal(app.elements.get('modal').open, true)
  assert.equal(app.elements.get('modal-text').textContent, 'Discard your changes?')

  closeModal(app, 'cancel')
  await settle()
  assert.equal(app.context.location.hash, href)
  assert.equal(app.run('editing.editor.value()'), '# Typed\n')
  assert.equal(sockets.length, 0)

  press(app, 'r')
  closeModal(app, 'ok')
  await settle()
  assert.equal(app.run('editing'), null)
  assert.equal(app.context.location.hash, worktreeHashOf(fixLogin.path))
  assert.deepEqual(tabNames(app), ['review*'])
})

test('the Review button opens a review tab', async () => {
  const { app, sockets } = await reviewApp()
  assert.match(app.elements.get('worktree-card').innerHTML, /data-action="review" title="Start a review \(r\)"/)

  clickCard(app, 'review')
  assert.equal(sockets[0].url, reviewUrl('review'))
  assert.deepEqual(tabNames(app), ['review*'])

  clickCard(app, 'review')
  assert.equal(sockets[1].url, reviewUrl('review%202'))
  assert.deepEqual(tabNames(app), ['review', 'review 2*'])
})

test('the Review button opens a review tab from a session item', async () => {
  const { app, sockets } = await reviewApp(fixLogin.path, [sessionAt('s1', fixLogin.path)])
  navigate(app, '#/o/r/main/s1')
  await settle()

  clickCard(app, 'review')
  assert.equal(app.context.location.hash, worktreeHashOf(fixLogin.path))
  assert.equal(sockets[0].url, reviewUrl('review'))
  assert.deepEqual(tabNames(app), ['review*'])
})

test('the worktree card has no Review button without an open PR', async () => {
  const pending = () => new Promise(() => {})

  for (const [path, prsReply] of [[pathA, undefined], [fixLogin.path, pending]]) {
    const { app } = await reviewApp(path, [], prsReply)
    const card = app.elements.get('worktree-card').innerHTML

    assert.match(card, /data-action="lazygit"/, path)
    assert.doesNotMatch(card, /data-action="review"/, path)
  }

  const main = await reviewApp(fooMain)
  assert.doesNotMatch(main.app.elements.get('page').innerHTML, /data-action="review"/)
})

// The URL of the branch refresh of `fixLogin` to the head of PR 12.
const refreshUrl = `api/worktrees/refresh?path=${encodedFixLogin}&number=12`

// Returns the HTML of the worktree card.
const worktreeCard = (app) => app.elements.get('worktree-card').innerHTML

test('the worktree card offers Refresh branch after Review with an open PR', async () => {
  const { app } = await reviewApp()
  assert.match(worktreeCard(app), /data-action="review"[^]*data-action="refresh-branch" title="Refresh the branch to the PR head \(u\)"/)

  const pending = () => new Promise(() => {})
  for (const [path, prsReply] of [[pathA, undefined], [fixLogin.path, pending]]) {
    const other = await reviewApp(path, [], prsReply)

    assert.match(worktreeCard(other.app), /data-action="lazygit"/, path)
    assert.doesNotMatch(worktreeCard(other.app), /data-action="refresh-branch"/, path)
  }

  const main = await reviewApp(fooMain)
  assert.doesNotMatch(main.app.elements.get('page').innerHTML, /data-action="refresh-branch"/)
})

test('the Refresh branch button posts the refresh', async () => {
  const { app, posts } = await reviewApp()

  clickCard(app, 'refresh-branch')
  await settle()
  assert.deepEqual(posts, [refreshUrl])
  assert.deepEqual(app.context.messages, [])
})

test('u refreshes the branch from the worktree page, the GitHub item and a session item', async () => {
  const worktree = await reviewApp()

  assert.ok(press(worktree.app, 'u'))
  await settle()
  assert.deepEqual(worktree.posts, [refreshUrl])
  assert.equal(worktree.app.context.location.hash, worktreeHashOf(fixLogin.path))

  const github = await reviewApp()
  navigate(github.app, githubHashOf(fixLogin.path))

  assert.ok(press(github.app, 'u'))
  await settle()
  assert.deepEqual(github.posts, [refreshUrl])
  assert.equal(github.app.context.location.hash, githubHashOf(fixLogin.path))

  const { app, posts } = await reviewApp(fixLogin.path, [sessionAt('s1', fixLogin.path)])
  navigate(app, '#/o/r/main/s1')
  await settle()

  assert.ok(press(app, 'u'))
  await settle()
  assert.deepEqual(posts, [refreshUrl])
  assert.equal(app.context.location.hash, '#/o/r/main/s1')
})

test('u does nothing without an open PR', async () => {
  const pending = () => new Promise(() => {})

  for (const [path, prsReply] of [[pathA, undefined], [fooMain, undefined], [fixLogin.path, pending]]) {
    const { app, posts } = await reviewApp(path, [], prsReply)

    assert.equal(press(app, 'u'), false, path)
    await settle()
    assert.deepEqual(posts, [], path)
  }

  for (const [path, prsReply] of [[pathA, undefined], [fixLogin.path, pending]]) {
    const { app, posts } = await reviewApp(path, [sessionAt('s1', path)], prsReply)
    navigate(app, '#/o/r/main/s1')
    await settle()

    assert.equal(press(app, 'u'), false, path)
    await settle()
    assert.deepEqual(posts, [], path)
  }
})

test('u in a terminal or with Cmd refreshes nothing', async () => {
  const { app, posts } = await reviewApp()

  assert.equal(press(app, 'u', {}, { closest: (selector) => (selector === '#term-view' ? {} : null) }), false)
  assert.equal(press(app, 'u', { metaKey: true }), false)
  await settle()
  assert.deepEqual(posts, [])
})

test('a running refresh shows a spinner and takes no second press', async () => {
  let reply
  const { app, posts } = await reviewApp(fixLogin.path, [], undefined, undefined, () => new Promise((resolve) => { reply = resolve }))

  assert.ok(press(app, 'u'))
  await settle()
  assert.match(worktreeCard(app), /<span class="icon spinner" title="Refreshing the branch">/)
  assert.doesNotMatch(worktreeCard(app), /data-action="refresh-branch"/)

  press(app, 'u')
  clickCard(app, 'refresh-branch')
  await settle()
  assert.deepEqual(posts, [refreshUrl])

  reply(response('{"outcome":"current","head":"aaa"}'))
  await settle()
  assert.match(worktreeCard(app), /data-action="refresh-branch"/)
  assert.doesNotMatch(worktreeCard(app), /Refreshing the branch/)
  assert.deepEqual(app.context.messages, [])
})

test('a running refresh leaves another worktree alone', async () => {
  const docsPath = '/s/acme/foo/docs'
  const { app, posts } = await reviewApp(fixLogin.path, [], undefined, undefined, () => new Promise(() => {}))

  assert.ok(press(app, 'u'))
  await settle()
  assert.match(worktreeCard(app), /title="Refreshing the branch"/)

  navigate(app, worktreeHashOf(docsPath))
  await settle()
  assert.match(worktreeCard(app), /data-action="refresh-branch"/)
  assert.doesNotMatch(worktreeCard(app), /Refreshing the branch/)

  assert.ok(press(app, 'u'))
  await settle()
  assert.deepEqual(posts, [refreshUrl, `api/worktrees/refresh?path=${encodeURIComponent(docsPath)}&number=7`])
})

test('a refused refresh shows the reason', async () => {
  const { app, posts } = await reviewApp(fixLogin.path, [], undefined, undefined, () => response('PR #12 is MERGED\n', false, { status: 409 }))

  assert.ok(press(app, 'u'))
  await settle()
  assert.deepEqual(posts, [refreshUrl])
  assert.deepEqual(app.context.messages, ['Could not refresh alice/fix-login: PR #12 is MERGED'])
  assert.match(worktreeCard(app), /data-action="refresh-branch"/)
})

test('a failed post shows the error', async () => {
  const { app, posts } = await reviewApp(fixLogin.path, [], undefined, undefined, () => Promise.reject(new Error('offline')))

  assert.ok(press(app, 'u'))
  await settle()
  assert.deepEqual(posts, [refreshUrl])
  assert.deepEqual(app.context.messages, ['Could not refresh alice/fix-login: offline'])
  assert.match(worktreeCard(app), /data-action="refresh-branch"/)
})

// The notification of new commits on PR 12 in `fixLogin`.
const fixLoginNotification = { repo: fooMain, number: 12, worktree: fixLogin.path, head: 'bbb' }

// The submitted review of PR 12 in `fixLogin`, as reported even after its session is archived.
const fixLoginReview = { repo: fooMain, number: 12, worktree: fixLogin.path }

// The URL of the dismiss of the notification of `fixLogin`.
const dismissUrl = `api/notifications/dismiss?path=${encodedFixLogin}&number=12`

// Matches the green reviewed chip.
const greenChip = /<span class="pr-chip reviewed" title="Review submitted\. No new commits or comments\.">reviewed<\/span>/

// Matches the orange reviewed chip with its bell.
const orangeChip = /<span class="pr-chip reviewed notified" title="New commits or comments since your review">reviewed<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 7a4 4 0 0 1 8 0/

// Matches the standalone bell mark of a PR row.
const bellMark = /<span class="pr-mark notify" title="New commits or comments since your review"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 7a4 4 0 0 1 8 0/

test('a notification shows the bell on the worktree card', async () => {
  const { app } = await reviewApp(fixLogin.path, [], undefined, undefined, undefined, [fixLoginNotification], [fixLoginReview])
  assert.match(worktreeCard(app), /data-action="dismiss" title="New commits or comments on PR #12\. Dismiss \(x\)">\s*<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 7a4 4 0 0 1 8 0[^]*data-action="review"/)
  assert.match(worktreeCard(app), orangeChip)

  assert.ok(press(app, 'x'))
  await settle()
  assert.match(worktreeCard(app), greenChip)
  assert.doesNotMatch(worktreeCard(app), /data-action="dismiss"|icon reviewed|notified/)

  const quiet = await reviewApp()
  assert.doesNotMatch(worktreeCard(quiet.app), /data-action="dismiss"/)
})

test('the bell title names the PR of the notification', async () => {
  const other = { ...fixLoginNotification, number: 13 }
  const { app, posts } = await reviewApp(fixLogin.path, [], undefined, undefined, undefined, [other])
  assert.match(worktreeCard(app), /data-action="dismiss" title="New commits or comments on PR #13\. Dismiss \(x\)"/)

  assert.ok(press(app, 'x'))
  await settle()
  assert.deepEqual(posts, [`api/notifications/dismiss?path=${encodedFixLogin}&number=13`])
})

test('the dismiss button and x post the dismiss', async () => {
  const button = await reviewApp(fixLogin.path, [], undefined, undefined, undefined, [fixLoginNotification], [fixLoginReview])

  clickCard(button.app, 'dismiss')
  await settle()
  assert.deepEqual(button.posts, [dismissUrl])
  assert.doesNotMatch(worktreeCard(button.app), /data-action="dismiss"/)
  assert.match(worktreeCard(button.app), greenChip)
  assert.deepEqual(button.app.context.messages, [])

  const worktree = await reviewApp(fixLogin.path, [], undefined, undefined, undefined, [fixLoginNotification], [fixLoginReview])

  assert.ok(press(worktree.app, 'x'))
  await settle()
  assert.deepEqual(worktree.posts, [dismissUrl])
  assert.match(worktreeCard(worktree.app), greenChip)

  const github = await reviewApp(fixLogin.path, [], undefined, undefined, undefined, [fixLoginNotification])
  navigate(github.app, githubHashOf(fixLogin.path))

  assert.ok(press(github.app, 'x'))
  await settle()
  assert.deepEqual(github.posts, [dismissUrl])

  const { app, posts } = await reviewApp(fixLogin.path, [sessionAt('s1', fixLogin.path)], undefined, undefined, undefined, [fixLoginNotification])
  navigate(app, '#/o/r/main/s1')
  await settle()

  assert.ok(press(app, 'x'))
  await settle()
  assert.deepEqual(posts, [dismissUrl])
  assert.equal(app.context.location.hash, '#/o/r/main/s1')
})

test('submitted reviews show green on the card and PR row without a live session', async () => {
  const { app, posts } = await reviewApp(fixLogin.path, [], undefined, undefined, undefined, [], [fixLoginReview])
  assert.match(worktreeCard(app), greenChip)
  assert.doesNotMatch(worktreeCard(app), /data-action="dismiss"|notify-dot|icon reviewed/)
  assert.equal(press(app, 'x'), false)
  assert.deepEqual(posts, [])
  assert.equal(app.run('state.sessions.length'), 0)

  navigate(app, prsHashOf(fooMain))
  await settle()
  const row = (number) => app.run(`prRowHtml(reposState.repos[0], prsState.prs.find((pr) => pr.number === ${number}), false)`)
  assert.match(row(12), greenChip)
  assert.doesNotMatch(row(12), /notify-dot|icon reviewed/)
  assert.doesNotMatch(row(7), /pr-chip reviewed/)
  assert.equal(app.elements.get('pr-list').innerHTML.match(/class="pr-chip reviewed"/g).length, 1)
})

test('archiving a session leaves its reviewed API status green', async () => {
  const sessions = [{ ...sessionAt('s1', fixLogin.path), flow: 'review', stage: 'done' }]
  const { app } = await reviewApp(fixLogin.path, sessions, undefined, undefined, undefined, [], [fixLoginReview])
  assert.match(worktreeCard(app), greenChip)

  sessions.length = 0
  await app.run('poll()')
  await settle()

  assert.equal(app.run('state.sessions.length'), 0)
  assert.match(worktreeCard(app), greenChip)
})

test('a live review and GitHub reviewers do not imply a submitted review', async () => {
  const { app } = await reviewApp(fixLogin.path, [{ ...sessionAt('s1', fixLogin.path), flow: 'review', stage: 'done' }])
  assert.doesNotMatch(worktreeCard(app), /pr-chip reviewed/)

  navigate(app, prsHashOf(fooMain))
  await settle()
  assert.doesNotMatch(app.elements.get('pr-list').innerHTML, /pr-chip reviewed/)
})

test('green status matches the repo, worktree and PR number', async () => {
  for (const fields of [{ number: 13 }, { repo: '/another/repo' }, { worktree: '/another/worktree' }]) {
    const { app } = await reviewApp(fixLogin.path, [], undefined, undefined, undefined, [], [{ ...fixLoginReview, ...fields }])
    assert.doesNotMatch(worktreeCard(app), /pr-chip reviewed/, JSON.stringify(fields))
  }
})

test('new activity takes precedence over a submitted review on both pages', async () => {
  const { app } = await reviewApp(fixLogin.path, [], undefined, undefined, undefined, [fixLoginNotification], [fixLoginReview])
  assert.match(worktreeCard(app), /data-action="dismiss"/)
  assert.match(worktreeCard(app), orangeChip)
  assert.doesNotMatch(worktreeCard(app), greenChip)

  navigate(app, prsHashOf(fooMain))
  await settle()
  assert.match(app.elements.get('pr-list').innerHTML, orangeChip)
  assert.doesNotMatch(app.elements.get('pr-list').innerHTML, greenChip)

  await app.run(`dismissNotification(${JSON.stringify(fixLogin.path)})`)
  assert.match(app.elements.get('pr-list').innerHTML, greenChip)
})

test('new activity on a reviewed PR turns its chip orange with a bell', async () => {
  const notifications = [fixLoginNotification]
  const { app, posts } = await reviewApp(fixLogin.path, [], undefined, undefined, undefined, notifications, [fixLoginReview])
  const shownRow = async () => {
    navigate(app, prsHashOf(fooMain))
    await settle()
    return prRowOf(app, 12)
  }

  const orange = await shownRow()
  assert.match(orange, /class="pr-chip reviewed notified" title="New commits or comments since your review">reviewed<svg/)
  assert.match(orange, /M4 7a4 4 0 0 1 8 0/)

  navigate(app, worktreeHashOf(fixLogin.path))
  await settle()
  assert.ok(press(app, 'x'))
  await settle()
  assert.deepEqual(posts, [dismissUrl])

  notifications.length = 0
  await app.run('poll()')
  await settle()

  const green = await shownRow()
  assert.match(green, greenChip)
  assert.doesNotMatch(green, /notified|M4 7a4 4 0 0 1 8 0/)
})

test('a notification without a submitted review shows a bell mark on the PR row', async () => {
  const { app } = await reviewApp(fixLogin.path, [], undefined, undefined, undefined, [fixLoginNotification], [])
  navigate(app, prsHashOf(fooMain))
  await settle()

  assert.match(prRowOf(app, 12), bellMark)
  assert.doesNotMatch(prRowOf(app, 12), /pr-chip reviewed/)
})

test('a successful submission refreshes the API status and replaces the bell with the green chip', async () => {
  const notifications = [fixLoginNotification]
  const reviewed = []
  const postReply = () => {
    notifications.length = 0
    reviewed.push(fixLoginReview)
    return submitReply()
  }
  const { app, posts } = await reviewApp(fixLogin.path, [], undefined, undefined, postReply, notifications, reviewed)
  const loads = app.calls.filter((url) => url === 'api/notifications').length
  app.context.review = { ...reviewSession, pr: 12 }
  assert.match(worktreeCard(app), bellMark)

  const submitted = app.run('submitRound(review, 1)')
  closeModal(app, 'ok')
  await submitted
  await settle()

  assert.deepEqual(posts, [submitUrl])
  assert.equal(app.calls.filter((url) => url === 'api/notifications').length, loads + 1)
  assert.match(worktreeCard(app), greenChip)
  assert.doesNotMatch(worktreeCard(app), /data-action="dismiss"|pr-mark notify/)
})

test('a failed submission preserves outstanding activity', async () => {
  const { app } = await reviewApp(fixLogin.path, [], undefined, undefined, () => response('offline', false), [fixLoginNotification], [fixLoginReview])
  app.context.review = { ...reviewSession, pr: 12 }
  const submitted = app.run('submitRound(review, 1)')
  closeModal(app, 'ok')
  await submitted
  await settle()

  assert.match(worktreeCard(app), /data-action="dismiss"/)
  assert.match(worktreeCard(app), orangeChip)
  assert.doesNotMatch(worktreeCard(app), greenChip)
  assert.deepEqual(app.context.messages, ["Could not post round 1's comment: offline"])
})

test('x does nothing without a notification', async () => {
  const worktree = await reviewApp()

  assert.equal(press(worktree.app, 'x'), false)
  await settle()
  assert.deepEqual(worktree.posts, [])

  const { app, posts } = await reviewApp(fixLogin.path, [sessionAt('s1', fixLogin.path)])
  navigate(app, '#/o/r/main/s1')
  await settle()

  assert.equal(press(app, 'x'), false)
  await settle()
  assert.deepEqual(posts, [])
})

test('a failed dismiss tells why', async () => {
  const { app, posts } = await reviewApp(fixLogin.path, [], undefined, undefined, () => response('gone', false, { status: 404 }), [fixLoginNotification])

  assert.ok(press(app, 'x'))
  await settle()
  assert.deepEqual(posts, [dismissUrl])
  assert.deepEqual(app.context.messages, ['Could not dismiss: gone'])
  assert.match(worktreeCard(app), /data-action="dismiss"/)
})

test('the PR row shows the bell', async () => {
  const { app } = await reviewApp(fixLogin.path, [], undefined, undefined, undefined, [fixLoginNotification], [fixLoginReview])
  navigate(app, prsHashOf(fooMain))
  await settle()
  const row = (number) => app.run(`prRowHtml(reposState.repos[0], prsState.prs.find((pr) => pr.number === ${number}), false)`)

  assert.match(row(12), orangeChip)
  assert.doesNotMatch(row(7), /notified|pr-mark notify/)
  assert.equal(app.elements.get('pr-list').innerHTML.match(/M4 7a4 4 0 0 1 8 0/g).length, 1)
})

test('the repo tile counts the notifying PRs', async () => {
  const notification = (number, worktree) => ({ repo: fooMain, number, worktree, head: 'bbb' })
  const tiles = async (notifications) => repoTiles((await tilesApp({ notifications, reviewed: [fixLoginReview] })).app)

  const [one, other] = await tiles([notification(12, pathA)])
  assert.match(one.html, /<div class="title">acme-javafoo<span class="pr-mark notify" title="New commits or comments on 1 PR you review"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 7a4 4 0 0 1 8 0[^"]*"\/><path d="M6\.5 14\.25a1\.5 1\.5 0 0 0 3 0"\/><\/svg><\/span><\/div>/)
  assert.doesNotMatch(one.html, /notify-dot/)
  assert.doesNotMatch(other.html, /pr-mark notify/)

  const [two] = await tiles([notification(12, pathA), notification(7, pathB)])
  assert.match(two.html, /<span class="pr-mark notify" title="New commits or comments on 2 PRs you review">/)

  const [none] = await tiles([])
  assert.doesNotMatch(none.html, /pr-mark notify/)
})

test('a failed notifications load keeps the last list', async () => {
  const { app } = await reviewApp(fixLogin.path, [], undefined, undefined, undefined, [fixLoginNotification], [fixLoginReview])
  assert.match(worktreeCard(app), /data-action="dismiss"/)

  const fetch = app.context.fetch
  const failed = []
  app.context.fetch = (url, options) => {
    if (url !== 'api/notifications') return fetch(url, options)

    failed.push(url)
    return response('', false, { status: 500 })
  }
  await app.run('poll()')
  await settle()

  assert.deepEqual(failed, ['api/notifications'])
  assert.match(worktreeCard(app), /data-action="dismiss"/)
  await app.run(`dismissNotification(${JSON.stringify(fixLogin.path)})`)
  assert.match(worktreeCard(app), greenChip)
})

test('malformed notification replies retain both lists until a valid reply arrives', async () => {
  const invalid = [
    null,
    {},
    { notifications: [] },
    { notifications: [], reviewed: null },
    { notifications: null, reviewed: [] },
    { notifications: [], reviewed: [null] },
    { notifications: [null], reviewed: [] },
    { notifications: [], reviewed: [{ ...fixLoginReview, repo: 1 }] },
    { notifications: [], reviewed: [{ ...fixLoginReview, worktree: '' }] },
    { notifications: [], reviewed: [{ ...fixLoginReview, number: '12' }] },
    { notifications: [], reviewed: [{ ...fixLoginReview, number: 0 }] },
    { notifications: [{ ...fixLoginNotification, head: null }], reviewed: [] },
  ]
  const failures = [
    () => response('{bad json'),
    () => Promise.reject(new Error('offline')),
    ...invalid.map((reply) => () => response(JSON.stringify(reply))),
  ]
  const { app } = await reviewApp(fixLogin.path, [], undefined, undefined, undefined, [fixLoginNotification], [fixLoginReview])
  const fetch = app.context.fetch
  for (const fail of failures) {
    app.context.fetch = (url, options) => url === 'api/notifications' ? fail() : fetch(url, options)
    await app.run('poll()')
    await settle()
    assert.match(worktreeCard(app), /data-action="dismiss"/)
    assert.deepEqual(plain(app.run('notifications')), [fixLoginNotification])
    assert.deepEqual(plain(app.run('reviewedPrs')), [fixLoginReview])
  }

  app.context.fetch = (url, options) => url === 'api/notifications'
    ? response(JSON.stringify({ notifications: [], reviewed: [] }))
    : fetch(url, options)
  await app.run('poll()')
  await settle()
  assert.doesNotMatch(worktreeCard(app), /data-action="dismiss"|pr-chip reviewed/)
})

test('an invalid poll cannot remove a green chip', async () => {
  const { app } = await reviewApp(fixLogin.path, [], undefined, undefined, undefined, [], [fixLoginReview])
  const fetch = app.context.fetch
  app.context.fetch = (url, options) => url === 'api/notifications'
    ? response(JSON.stringify({ notifications: [], reviewed: [{}] }))
    : fetch(url, options)
  await app.run('poll()')
  await settle()
  assert.match(worktreeCard(app), greenChip)
})

test('the bell is orange', () => {
  assert.match(html, /\.pr-chip\.notified \{ --chip: var\(--warning\); \}/)
  assert.match(html, /\.pr-mark\.notify \{ color: var\(--warning\); \}/)
  assert.match(html, /\.icon\[data-action="dismiss"\], \.icon\[data-action="dismiss"\]:hover \{ color: var\(--warning\); \}/)
  assert.doesNotMatch(html, /notify-dot|\.icon\.reviewed/)
})

test('the shortcuts list x', () => {
  const app = dashboard()
  app.context.location.hash = '#/'
  assert.ok(press(app, '?', { shiftKey: true }))

  const text = shortcutsText(app)
  assert.match(text, /Worktree page .*? u Refresh the branch to the PR head x Dismiss the new commits or comments notification ⌘N /)
  assert.match(text, /Session item .*? u Refresh the branch to the PR head x Dismiss the new commits or comments notification PRs page /)
})

// Returns a dashboard on `hash` with the URL query `search` after one poll, with fake terminal classes, the POST URLs, the `[command, args]` of each invoke, and the answers of the pending checkouts and PR views.
// It answers `api/repos` with `repos`, `api/prs/cached` with 404, `api/prs?path=…` with `prsReply()`, and, in the app when `tauri` is set, each invoke as `tauri(command)` does.
async function prPageApp(repos = plain(prPageRepos), hash = prHash(fooMain, 12), tauri = undefined, prsReply = prsJson(prList), search = '') {
  const posts = []
  const invoked = []
  const checkouts = []
  const views = []
  const invoke = (command, args) => {
    invoked.push(args === undefined ? [command] : [command, plain(args)])
    return tauri(command)
  }

  const app = dashboard({
    search,
    hash,
    tauri: tauri === undefined ? undefined : { core: { invoke } },
    fetcher: (url, options) => {
      if (options?.method === 'POST') {
        posts.push(url)
        if (url.startsWith('api/prs/checkout?')) return new Promise((resolve) => checkouts.push(resolve))
        return response('', true, { status: 204 })
      }
      if (url === 'api/repos') return response(JSON.stringify(repos))
      if (url === 'api/sessions') return sessionsReply([])
      if (url.startsWith('api/prs/cached?')) return response('', false, { status: 404 })
      if (url.startsWith('api/prs?path=')) return prsReply()
      if (url.startsWith('api/prs/view?')) return new Promise((resolve) => views.push(resolve))
      return response('', false, { status: 404 })
    },
  })
  const stubs = terminalStubs(app)
  await app.run('poll()')
  await settle()
  return { app, posts, invoked, checkouts, views, repos, ...stubs }
}

// Returns the text of the card of the PR page.
const prPageCardText = (app) => textOf(app.elements.get('pr-page-card').innerHTML)

// Returns the `data-action` of each icon of the card of the PR page.
const prPageActions = (app) => [...app.elements.get('pr-page-card').innerHTML.matchAll(/data-action="([^"]*)"/g)].map((match) => match[1])

// Clicks the icon of `action` on the card of the PR page.
function clickPrPageCard(app, action) {
  const button = { dataset: { action } }
  const target = { closest: (selector) => (selector === 'button[data-action]' ? button : null) }
  app.elements.get('pr-page-card').dispatch('click', { target })
}

// Returns the `github_view_show` call of PR `number` of `fooMain` at `zoom` over the page of a dashboard of the default size.
const prShow = (number, zoom = 1) => [
  'github_view_show',
  { view: 'worktree', path: `pr:${fooMain}#${number}`, url: prList.find((pr) => pr.number === number).url, x: 0, y: 0, width: 1200, height: 800, viewportHeight: 800, zoom },
]

test('parseRoute reads a PR page route', () => {
  const app = dashboard()

  assert.equal(app.run("prHash('/a b', 12)"), prHash('/a b', 12))
  assert.deepEqual(plain(app.run(`parseRoute(${JSON.stringify(prHash('/a b', 12))})`)), { kind: 'pr', path: '/a b', number: 12 })

  for (const hash of ['#/pr/%2Fa/0', '#/pr/%2Fa/012', '#/pr/%2Fa/1.5', '#/pr/%2Fa/x', '#/pr/%2Fa']) {
    assert.equal(app.run(`parseRoute(${JSON.stringify(hash)}).kind`), 'session', hash)
  }
})

test('a PR page shows the PR card and only the GitHub item', async () => {
  const { app, posts } = await prPageApp()

  assert.deepEqual(pageIds(app), ['pr-page-card', 'pr-page-bar', 'github-view'])
  assert.match(app.elements.get('page').innerHTML, /<div class="session-page github-item">/)
  assert.equal(prPageCardText(app), prTexts[0])
  assert.match(app.elements.get('pr-page-card').innerHTML, /^\s*<div class="row pr">\s*<div class="body">/)
  assert.deepEqual(prPageActions(app), ['checkout', 'github', 'refresh'])

  assert.deepEqual(barLinks(app, 'pr-page-bar'), [{ href: prHash(fooMain, 12), text: 'GitHub' }])
  assert.deepEqual(currentBarLinks(app, 'pr-page-bar'), [prHash(fooMain, 12)])
  assert.doesNotMatch(app.elements.get('pr-page-bar').innerHTML, /Terminal/)
  assert.deepEqual(posts, [])
})

test('a PR page in the app shows the PR in the GitHub view', async () => {
  const { app, invoked } = await prPageApp(undefined, undefined, async () => {})

  assert.deepEqual(invoked, [prShow(12)])
  assert.equal(app.elements.get('github-view').innerHTML, '')
})

test('a PR page after another PR page shows its own PR in the GitHub view', async () => {
  const { app, invoked } = await prPageApp(undefined, undefined, async () => {})

  navigate(app, prHash(fooMain, 7))
  await settle()
  assert.equal(prPageCardText(app), `${prTexts[1]} to review draft`)
  assert.deepEqual(invoked, [prShow(12), prShow(7)])
})

test('a failed show of the PR view shows the error until the page is left', async () => {
  const error = 'Cannot open the GitHub view'
  let failing = true
  const invokeReply = async (command) => {
    if (command !== 'github_view_show' || !failing) return
    failing = false
    throw error
  }
  const { app, invoked } = await prPageApp(undefined, undefined, invokeReply)

  assert.equal(app.elements.get('github-view').innerHTML, error)
  assert.deepEqual(invoked, [prShow(12), ['github_view_hide', { view: 'worktree' }]])

  await app.run('poll()')
  await settle()
  assert.equal(invoked.length, 2)

  navigate(app, prsHashOf(fooMain))
  navigate(app, prHash(fooMain, 12))
  await settle()
  assert.equal(app.elements.get('github-view').innerHTML, '')
  assert.deepEqual(invoked, [prShow(12), ['github_view_hide', { view: 'worktree' }], prShow(12)])
})

test('a PR page in a browser links to the PR', async () => {
  const { app } = await prPageApp()

  assert.equal(app.elements.get('github-view').innerHTML, `<a href="${prList[0].url}" target="_blank" rel="noopener">Open PR #12 on GitHub</a>`)
})

test('a text size step on a PR page in the app zooms the GitHub view and stores the zoom', async () => {
  const { app, invoked } = await prPageApp(undefined, undefined, async () => {})

  app.run('stepTextSize(1)')
  await settle()
  assert.deepEqual(invoked, [prShow(12), prShow(12, 1.1)])
  assert.equal(app.run('fontSize'), 18)
  assert.equal(app.run("localStorage.getItem('jam-board-github-zoom')"), '1.1')
})

test('the zoom keys step the board font on a PR page in a browser', async () => {
  const { app } = await prPageApp()

  assert.ok(press(app, '=', { metaKey: true }))
  assert.equal(app.run('fontSize'), 19)
  assert.equal(app.run('githubZoom'), 1)
})

test('a PR page whose PR is not open says so', async () => {
  let land
  const pending = () => new Promise((resolve) => (land = resolve))
  const { app, invoked } = await prPageApp(undefined, prHash(fooMain, 99), async () => {}, pending)

  assert.equal(prPageCardText(app), 'loading…')

  land(prsJson(prList)())
  await settle()
  assert.equal(prPageCardText(app), 'PR #99 is not open.')
  assert.deepEqual(prPageActions(app), [])
  assert.equal(app.elements.get('github-view').innerHTML, '')
  assert.deepEqual(invoked, [])
})

test('a PR page of an unconfigured checkout shows the reason', async () => {
  const { app } = await prPageApp(undefined, prHash('/nowhere', 12))

  assert.match(app.elements.get('page').innerHTML, /<span class="empty">not a configured repo<\/span>/)
  assert.deepEqual(app.calls.filter((url) => url.startsWith('api/prs')), [])
})

test('a PR page in the app whose PR gains a worktree shows its GitHub item', async () => {
  const { app, repos } = await prPageApp(undefined, undefined, async () => {})

  repos.repos[0].worktrees.push(fixLogin)
  await app.run('poll()')
  await settle()
  assert.equal(app.context.location.hash, githubHashOf(fixLogin.path))
  assert.deepEqual(pageIds(app), ['worktree-card', 'worktree-bar', 'github-view'])
})

test('a PR page in a browser whose PR gains a worktree shows its Terminal item', async () => {
  const { app, repos } = await prPageApp()

  repos.repos[0].worktrees.push(fixLogin)
  await app.run('poll()')
  await settle()
  assert.equal(app.context.location.hash, worktreeHashOf(fixLogin.path))
  assert.deepEqual(pageIds(app), ['worktree-card', 'worktree-bar', 'term-tabs', 'term-view'])
})

test('o on a PR page posts to the PR open route', async () => {
  const { app, posts } = await prPageApp()
  const open = 'api/prs/open?path=%2Fs%2Facme%2Ffoo%2Fmain&number=12'

  assert.ok(press(app, 'o'))
  await settle()
  assert.deepEqual(posts, [open])
  assert.equal(app.context.location.hash, prHash(fooMain, 12))

  clickPrPageCard(app, 'github')
  await settle()
  assert.deepEqual(posts, [open, open])
})

test('u on a PR page refreshes the PR card', async () => {
  const { app, posts, views } = await prPageApp()

  assert.ok(press(app, 'u'))
  assert.deepEqual(viewCalls(app), [viewUrl(12)])
  assert.match(prPageCardText(app), /refreshing…/)

  views.shift()(response(JSON.stringify({ error: null, pr: { ...prList[0], title: 'Fix login v2' } })))
  await settle()
  assert.equal(prPageCardText(app), '#12 Fix login v2 alice · +10 −3 main ← alice/fix-login CI passing · approved')

  clickPrPageCard(app, 'refresh')
  assert.deepEqual(viewCalls(app), [viewUrl(12), viewUrl(12)])
  views.shift()(response(JSON.stringify({ error: null, pr: null })))
  await settle()
  assert.equal(prPageCardText(app), 'PR #12 is not open.')

  assert.equal(press(app, 'o'), false)
  assert.equal(press(app, 'u'), false)
  assert.deepEqual(posts, [])
  assert.equal(viewCalls(app).length, 2)
})

// Opens the PR page of PR 12 from the PRs page of `app` with the filter `fix`.
async function openFilteredPrPage(app) {
  typePrFilter(app, 'fix')
  press(app, 'ArrowDown')

  assert.ok(press(app, 'Enter'))
  app.window.dispatch('hashchange')
  await settle()
  assert.equal(app.context.location.hash, prHash(fooMain, 12))
  assert.equal(app.run('prFilter'), '')
}

test('l, Escape and Cmd+[ on a PR page return to the PRs page with its selection and filter', async () => {
  for (const [key, modifiers] of [['l'], ['Escape'], ['[', { metaKey: true }]]) {
    const { app } = await checkoutApp()
    await openFilteredPrPage(app)

    assert.ok(press(app, key, modifiers), `${key} is taken`)
    assert.equal(app.context.location.hash, prsHashOf(fooMain))
    assert.equal(app.run('selectedItem'), 12)

    app.window.dispatch('hashchange')
    await settle()
    assert.equal(app.elements.get('pr-filter').value, 'fix')
    assert.deepEqual(prClasses(app), ['row pr selected'])
  }
})

// Returns each hash `app` goes to from now on.
function hashRecorder(app) {
  const hashes = []
  const { location } = app.context
  let hash = location.hash

  Object.defineProperty(location, 'hash', {
    get: () => hash,
    set: (value) => {
      hash = value
      hashes.push(value)
    },
  })
  return hashes
}

// Asserts that `app` shows the worktree page of `fixLogin` with one new shell tab, the only socket of `sockets`.
function assertShellTab({ app, sockets }) {
  assert.equal(app.context.location.hash, worktreeHashOf(fixLogin.path))
  assert.equal(sockets.length, 1)
  assert.equal(sockets[0].url, `ws://127.0.0.1:8731/api/terminal?path=${encodedFixLogin}&program=shell&name=shell%201&cols=100&rows=30`)
  assert.deepEqual(tabNames(app), ['shell 1*'])
}

test('c on a PR page checks it out and opens a shell tab on the worktree page', async () => {
  const stubs = await prPageApp()
  const { app, posts } = stubs

  assert.ok(press(app, 'c'))
  await settle()
  assert.deepEqual(posts, [checkoutUrl(12)])
  assert.match(prPageCardText(app), /checking out…/)

  await finishCheckout(stubs)
  assertShellTab(stubs)
  assert.equal(app.run('prBusy.size'), 0)
  assert.equal(app.run('prPageCheckouts.size'), 0)
})

test('the check-out button on a PR page does the same', async () => {
  const stubs = await prPageApp()
  const { app, posts } = stubs

  clickPrPageCard(app, 'checkout')
  await settle()
  assert.deepEqual(posts, [checkoutUrl(12)])
  assert.match(prPageCardText(app), /checking out…/)

  await finishCheckout(stubs)
  assertShellTab(stubs)
})

test('the check-out button on a PR page that an agent worktree holds tells its path and opens nothing', async () => {
  const stubs = await prPageApp()
  const { app, posts, sockets } = stubs
  collectMessages(app)

  clickPrPageCard(app, 'checkout')
  await finishCheckout(stubs, agentWorktree)
  assert.equal(app.context.location.hash, prHash(fooMain, 12))
  assert.deepEqual(app.context.messages, [agentMessage])
  assert.deepEqual(posts, [checkoutUrl(12)])
  assert.equal(sockets.length, 0)
  assert.doesNotMatch(prPageCardText(app), /checking out…/)
})

test("the repos reload of the page's own check out does not show the GitHub item", async () => {
  const stubs = await prPageApp()

  assert.ok(press(stubs.app, 'c'))
  await settle()
  const hashes = hashRecorder(stubs.app)

  await finishCheckout(stubs)
  assert.equal(hashes.includes(githubHashOf(fixLogin.path)), false, hashes.join(' '))
  assertShellTab(stubs)
})

test('a second key during a PR page check out sends nothing', async () => {
  const stubs = await prPageApp()
  const { app, posts } = stubs

  assert.ok(press(app, 'c'))
  assert.ok(press(app, 'c'))
  clickPrPageCard(app, 'checkout')
  await settle()
  assert.deepEqual(posts, [checkoutUrl(12)])

  await finishCheckout(stubs)
  assert.deepEqual(posts, [checkoutUrl(12)])
  assertShellTab(stubs)
})

test('a failed PR page check out keeps the page and tells the error', async () => {
  const { app, checkouts, sockets } = await prPageApp()
  const body = 'Branch alice/fix-login exists locally without a worktree'

  assert.ok(press(app, 'c'))
  checkouts.shift()(response(body, false, { status: 409 }))
  await settle()
  assert.equal(app.context.location.hash, prHash(fooMain, 12))
  assert.equal(app.elements.get('modal').open, true)
  assert.equal(app.elements.get('modal-text').textContent, `Could not check out PR #12: ${body}`)
  assert.equal(app.run('prBusy.size'), 0)
  assert.doesNotMatch(prPageCardText(app), /checking out…/)

  closeModal(app, '')
  await settle()
  assert.equal(app.run('prPageCheckouts.size'), 0)
  assert.equal(app.context.location.hash, prHash(fooMain, 12))
  assert.equal(sockets.length, 0)
})

test('leaving the PR page during its check out opens no tab', async () => {
  const stubs = await prPageApp()
  const { app, sockets } = stubs

  assert.ok(press(app, 'c'))
  navigate(app, prsHashOf(fooMain))
  await finishCheckout(stubs)
  assert.equal(sockets.length, 0)
  assert.equal(app.context.location.hash, prsHashOf(fooMain))
  assert.equal(app.run('prPageCheckouts.size'), 0)
})

test('c on a PR page whose PR is not open does nothing', async () => {
  const { app, posts } = await prPageApp(undefined, prHash(fooMain, 99))

  assert.equal(press(app, 'c'), false)
  await settle()
  assert.deepEqual(posts, [])
})

test('a standalone PR window keeps the new worktree in scope after check out', async () => {
  const root = prHash(fooMain, 12)
  const stubs = await prPageApp(undefined, root, undefined, undefined, '?standalone')
  const { app } = stubs

  assert.ok(press(app, 'c'))
  await finishCheckout(stubs)
  app.window.dispatch('hashchange')
  await settle()
  assertShellTab(stubs)
  assert.equal(scoped(app, worktreeHashOf(fixLogin.path)), true)
  assert.equal(scoped(app, githubHashOf(fixLogin.path)), true)

  assert.ok(press(app, 'l'))
  assert.equal(app.context.location.hash, root)

  app.window.dispatch('hashchange')
  await settle()
  assert.equal(app.context.location.hash, worktreeHashOf(fixLogin.path))

  app.window.dispatch('hashchange')
  assert.equal(app.context.location.hash, worktreeHashOf(fixLogin.path))
})

test('a back key on a worktree page entered from a PR page returns to the PRs page with its selection and filter', async () => {
  const stubs = await checkoutApp()
  const { app } = stubs
  await openFilteredPrPage(app)

  assert.ok(press(app, 'c'))
  await finishCheckout(stubs)
  app.window.dispatch('hashchange')
  await settle()
  assertShellTab(stubs)

  assert.ok(press(app, 'l'))
  assert.equal(app.context.location.hash, prsHashOf(fooMain))
  assert.equal(app.run('selectedItem'), 12)

  app.window.dispatch('hashchange')
  await settle()
  assert.equal(app.elements.get('pr-filter').value, 'fix')
  assert.deepEqual(prClasses(app), ['row pr selected'])
})

// Returns a standalone dashboard opened on `hash`, before any poll of an api that lists `sessions`, answers `api/repos` with `repos`,
// `api/prs?path=…` with `prsReply()` and accepts every POST.
function standaloneDashboard(hash, sessions = [], repos = worktreeRepos, prsReply = () => response('', false, { status: 404 })) {
  return dashboard({
    search: '?standalone',
    hash,
    fetcher: (url, options) => {
      if (options?.method === 'POST') return response('', true, { status: 204 })
      if (url === 'api/repos') return response(JSON.stringify(repos))
      if (url === 'api/sessions') return sessionsReply(sessions.map(sessionEntry))
      if (url.startsWith('api/prs?path=')) return prsReply()
      return response('', false, { status: 404 })
    },
  })
}

// Returns the dashboard of `standaloneDashboard(hash, sessions, repos, prsReply)` after one poll.
async function standaloneApp(hash, sessions = [], repos = worktreeRepos, prsReply = undefined) {
  const app = standaloneDashboard(hash, sessions, repos, prsReply)
  await app.run('poll()')
  await settle()
  return app
}

// Returns true when `app` may show the page of `hash`.
const scoped = (app, hash) => app.run(`inScope(parseRoute(${JSON.stringify(hash)}))`)

test('the main window keeps the header and every route', () => {
  const app = dashboard()

  assert.ok(!app.elements.get('board-header').hidden)
  assert.ok(!app.elements.get('board-footer').hidden)
  assert.equal(app.run('standaloneRoot'), null)
  assert.equal(scoped(app, prsHashOf(mainPath)), true)
  assert.equal(app.run('backTarget("#/")'), '#/')
})

test('a standalone window hides the header and keeps the footer', () => {
  const app = standaloneDashboard(worktreeHashOf(worktreePath))

  assert.equal(app.elements.get('board-header').hidden, true)
  assert.ok(!app.elements.get('board-footer').hidden)
  assert.deepEqual(plain(app.run('standaloneRoot')), { kind: 'worktree', path: worktreePath })
})

test('the footer shows the server version with a v prefix', async () => {
  const app = dashboard({ fetcher: (url) => (url === 'api/version' ? response('{"version":"0.1.4-3e24a0f1"}') : response('', false)) })

  await app.run('loadVersion()')

  assert.ok(app.calls.includes('api/version'))
  assert.equal(app.elements.get('version').textContent, 'v0.1.4-3e24a0f1')
})

test('the footer stays empty when the version call fails or holds no version', async () => {
  const fetchers = [
    () => response('', false),
    () => { throw new Error('disconnected') },
    () => response('not json'),
    () => response('{}'),
    () => response('{"version":3}'),
    () => response('{"version":""}'),
  ]
  for (const fetcher of fetchers) {
    const app = dashboard({ fetcher })
    await app.run('loadVersion()')
    assert.equal(app.elements.get('version').textContent, '')
  }
})

// Returns the actions of the icons on the worktree card.
const cardActions = (app) => [...app.elements.get('worktree-card').innerHTML.matchAll(/data-action="([^"]*)"/g)].map((match) => match[1])

test('Cmd+0 in a standalone app window opens the main board without navigating away', async () => {
  for (const hash of [worktreeHashOf(worktreePath), '#/o/r/main/s1', prsHashOf(fooMain)]) {
    const commands = []
    const app = dashboard({
      search: '?standalone',
      hash,
      tauri: { core: { invoke: async (command) => { commands.push(command) } } },
    })

    assert.equal(press(app, '0', cmd), false, hash)
    menu(app, 'go-board')
    await settle()
    assert.deepEqual(commands, ['open_main_window'])
    assert.equal(app.context.location.hash, hash)
  }
})

test('Cmd+0 does nothing in the main app window or a browser page', () => {
  for (const options of [{ tauri: {} }, {}, { search: '?standalone', hash: '#/o/r/main/s1' }]) {
    const app = dashboard(options)
    assert.equal(press(app, '0', cmd), false)
    menu(app, 'go-board')
    assert.notEqual(app.elements.get('modal').open, true)
  }
})

test('a failure to open the main board shows an error and keeps the standalone page', async () => {
  const hash = '#/o/r/main/s1'
  const app = dashboard({
    search: '?standalone',
    hash,
    tauri: { core: { invoke: async () => { throw new Error('denied') } } },
  })

  menu(app, 'go-board')
  await settle()
  assert.equal(app.elements.get('modal-text').textContent, 'Could not open Jam Board: Error: denied')
  assert.equal(app.context.location.hash, hash)
})

test('the new-window icon opens a main-window worktree page standalone before returning to the home page', async () => {
  const { app } = await worktreeApp()
  const hash = app.context.location.hash
  const opened = []
  let finish
  app.window.__TAURI__ = {
    core: {
      invoke: (command, args) => {
        if (command !== 'open_window') return Promise.resolve()

        opened.push(args.hash)
        return new Promise((resolve) => { finish = resolve })
      },
    },
  }
  app.run('render()')

  assert.deepEqual(cardActions(app), ['lazygit', 'iterm', 'zed', 'intellij', 'github', 'detach'])
  assert.match(app.elements.get('worktree-card').innerHTML, /data-action="detach" title="Open in a new window \(⌘N\)"/)
  clickCard(app, 'detach')
  assert.deepEqual(opened, [hash])
  assert.equal(app.context.location.hash, hash)

  finish()
  await settle()
  assert.equal(app.context.location.hash, '#/')
  app.window.dispatch('hashchange')
  assert.deepEqual(pageIds(app), ['dashboard'])
  assert.deepEqual(opened, [hash])
})

test('Cmd+N opens a main-window worktree page in its own window', async () => {
  const { app } = await worktreeApp()
  const hash = app.context.location.hash
  const opened = []
  app.window.__TAURI__ = { core: { invoke: async (command, args) => { opened.push(`${command} ${args.hash}`) } } }

  assert.equal(press(app, 'n', cmd), false)
  menu(app, 'go-detach')
  await settle()
  assert.deepEqual(opened, [`open_window ${hash}`])
  assert.equal(app.context.location.hash, '#/')
})

test('Cmd+N opens the GitHub and session tabs of a main-window worktree page in their own window', async () => {
  const { app } = await worktreeApp(worktreePath, [worktreeSession])
  const opened = []
  app.window.__TAURI__ = {
    core: {
      invoke: async (command, args) => {
        if (command === 'open_window') opened.push(args.hash)
      },
    },
  }

  const tabs = [app.run(`githubHash(${JSON.stringify(worktreePath)})`), '#/o/r/main/s1']
  for (const hash of tabs) {
    navigate(app, hash)
    menu(app, 'go-detach')
    await settle()
    assert.equal(app.context.location.hash, '#/', hash)
  }

  assert.deepEqual(opened, tabs)
})

test('the new-window icon and Cmd+N apply only to worktree pages of the main app window', async () => {
  const { app } = await worktreeApp()
  assert.ok(!cardActions(app).includes('detach'), 'no icon in a browser')
  assert.equal(press(app, 'n', cmd), false, 'no shortcut in a browser')

  const opened = []
  const tauri = { core: { invoke: async (command) => { opened.push(command) } } }
  app.window.__TAURI__ = tauri
  for (const hash of ['#/', prsHashOf(mainPath)]) {
    navigate(app, hash)
    assert.equal(press(app, 'n', cmd), false, hash)
    menu(app, 'go-detach')
  }

  const standalone = await standaloneApp(worktreeHashOf(worktreePath))
  standalone.window.__TAURI__ = tauri
  standalone.run('render()')
  assert.ok(!cardActions(standalone).includes('detach'))
  assert.equal(press(standalone, 'n', cmd), false)
  menu(standalone, 'go-detach')
  await settle()
  assert.deepEqual(opened.filter((command) => command === 'open_window'), [])
})

test('a failed detach keeps the main window on the worktree and reports the error', async () => {
  const { app } = await worktreeApp()
  const hash = app.context.location.hash
  app.window.__TAURI__ = { core: { invoke: async () => { throw new Error('denied') } } }

  clickCard(app, 'detach')
  await settle()
  assert.equal(app.context.location.hash, hash)
  assert.equal(app.elements.get('modal-text').textContent, 'Could not open a window: Error: denied')
})

test('detaching a worktree leaves a page visited while opening it in place', async () => {
  const { app } = await worktreeApp()
  let finish
  app.window.__TAURI__ = { core: { invoke: () => new Promise((resolve) => { finish = resolve }) } }

  clickCard(app, 'detach')
  navigate(app, prsHashOf(mainPath))
  finish()
  await settle()
  assert.equal(app.context.location.hash, prsHashOf(mainPath))
})

test('a worktree root allows its page and its sessions only', async () => {
  const sessions = [sessionAt('s1', `${worktreePath}/`), sessionAt('s3', mainPath)]
  const app = await standaloneApp(worktreeHashOf(worktreePath), sessions)

  for (const hash of [worktreeHashOf(worktreePath), '#/o/r/main/s1', '#/o/r/main/s1/spec.md']) {
    assert.equal(scoped(app, hash), true, hash)
  }
  for (const hash of ['#/', worktreeHashOf(mainPath), '#/o/r/main/s3', prsHashOf(mainPath)]) {
    assert.equal(scoped(app, hash), false, hash)
  }
})

test("a session root allows its worktree page and that worktree's sessions", async () => {
  const sessions = [sessionAt('s1', worktreePath), sessionAt('s2', worktreePath), sessionAt('s3', mainPath)]
  const app = standaloneDashboard('#/o/r/main/s1', sessions)

  for (const hash of ['#/o/r/main/s1', '#/o/r/main/s1/spec.md']) {
    assert.equal(scoped(app, hash), true, `${hash} before the first poll`)
  }
  for (const hash of [worktreeHashOf(worktreePath), '#/o/r/main/s2']) {
    assert.equal(scoped(app, hash), false, `${hash} before the first poll`)
  }

  await app.run('poll()')
  await settle()
  for (const hash of ['#/o/r/main/s1', worktreeHashOf(worktreePath), '#/o/r/main/s2']) {
    assert.equal(scoped(app, hash), true, hash)
  }
  for (const hash of ['#/', worktreeHashOf(mainPath), '#/o/r/main/s3']) {
    assert.equal(scoped(app, hash), false, hash)
  }
})

test("a PRs root allows its repo's worktrees and their sessions", async () => {
  const repos = plain(selectRepos)
  const app = await standaloneApp(prsHashOf(fooMain), [sessionAt('sa', pathA), sessionAt('sc', pathC)], repos)

  for (const hash of [prsHashOf(fooMain), worktreeHashOf(pathA), worktreeHashOf(pathB), '#/o/r/main/sa']) {
    assert.equal(scoped(app, hash), true, hash)
  }
  for (const hash of ['#/', prsHashOf(orMain), worktreeHashOf(pathC), '#/o/r/main/sc', worktreeHashOf(fixLogin.path)]) {
    assert.equal(scoped(app, hash), false, hash)
  }

  repos.repos[0].worktrees.push(fixLogin)
  await app.run('poll()')
  await settle()
  assert.equal(scoped(app, worktreeHashOf(fixLogin.path)), true, 'a worktree the repos list after a checkout')
})

test('an out-of-scope hash change restores the shown page', async () => {
  const root = worktreeHashOf(worktreePath)
  const app = await standaloneApp(root, [worktreeSession])

  navigate(app, '#/')
  assert.equal(app.context.location.hash, '#/o/r/main/s1')
  assert.equal(app.run('shownHash'), '#/o/r/main/s1')

  navigate(app, root)
  navigate(app, worktreeHashOf(mainPath))
  assert.equal(app.context.location.hash, root)
  assert.equal(app.run('shownHash'), root)
})

test('a back key on the root page does nothing', async () => {
  for (const [root, repos] of [[worktreeHashOf(worktreePath), worktreeRepos], ['#/o/r/main/s1', worktreeRepos], [prsHashOf(fooMain), selectRepos]]) {
    for (const [key, modifiers] of [['l'], ['Escape'], ['[', { metaKey: true }]]) {
      const app = await standaloneApp(root, [worktreeSession], repos)

      assert.ok(press(app, key, modifiers), `${key} is taken on ${root}`)
      assert.equal(app.context.location.hash, root)
    }
  }
})

test('a back key off the root goes back within scope', async () => {
  const worktreeRoot = await standaloneApp(worktreeHashOf(worktreePath), [worktreeSession])
  navigate(worktreeRoot, '#/o/r/main/s1')
  await settle()
  assert.ok(press(worktreeRoot, 'Escape'))
  assert.equal(worktreeRoot.context.location.hash, worktreeHashOf(worktreePath))

  const sessionRoot = await standaloneApp('#/o/r/main/s1', [worktreeSession])
  navigate(sessionRoot, worktreeHashOf(worktreePath))
  assert.ok(press(sessionRoot, 'Escape'))
  assert.equal(sessionRoot.context.location.hash, '#/o/r/main/s1')

  const prsRoot = await standaloneApp(prsHashOf(fooMain), [], selectRepos)
  navigate(prsRoot, worktreeHashOf(pathA))
  assert.ok(press(prsRoot, 'Escape'))
  assert.equal(prsRoot.context.location.hash, prsHashOf(fooMain))
})

test('a standalone PRs window may open a PR page of its checkout', async () => {
  const app = await standaloneApp(prsHashOf(fooMain), [], prPageRepos, prsJson(prList))
  press(app, 'ArrowDown')

  assert.ok(press(app, 'Enter'))
  app.window.dispatch('hashchange')
  await settle()
  assert.equal(app.context.location.hash, prHash(fooMain, 12))
  assert.equal(app.run('shownHash'), prHash(fooMain, 12))
  assert.equal(scoped(app, prHash(orMain, 12)), false)

  assert.ok(press(app, 'Escape'))
  assert.equal(app.context.location.hash, prsHashOf(fooMain))
})

test('a standalone PR window keeps other pages out of scope', async () => {
  const root = prHash(fooMain, 12)
  const app = await standaloneApp(root, [], prPageRepos, prsJson(prList))

  for (const hash of [prsHashOf(fooMain), prHash(fooMain, 7), '#/']) {
    navigate(app, hash)
    assert.equal(app.context.location.hash, root, hash)
    assert.equal(app.run('shownHash'), root, hash)
  }
})

// Gives `app` a fake app window API whose `setTitle` runs `setTitle`, and returns the titles it sets.
function titleRecorder(app, setTitle = async () => {}) {
  const titles = []
  app.window.__TAURI__ = {
    window: {
      getCurrentWindow: () => ({
        setTitle: (title) => {
          titles.push(title)
          return setTitle(title)
        },
      }),
    },
  }
  return titles
}

// Returns a standalone dashboard opened on `hash` and the titles it sets over one poll.
async function titledApp(hash, sessions = [], repos = worktreeRepos, prsReply = undefined) {
  const app = standaloneDashboard(hash, sessions, repos, prsReply)
  const titles = titleRecorder(app)
  await app.run('poll()')
  await settle()
  return { app, titles }
}

test('a standalone worktree window names its repo and branch', async () => {
  const unloaded = standaloneDashboard(worktreeHashOf(worktreePath))
  assert.equal(unloaded.run('standaloneTitle()'), null)

  const { titles } = await titledApp(worktreeHashOf(worktreePath))
  assert.deepEqual(titles, ['Jam · r/feature'])

  const detached = plain(worktreeRepos)
  Object.assign(detached.repos[0].worktrees[1], { branch: null, head: 'abc1234' })
  const { titles: detachedTitles } = await titledApp(worktreeHashOf(worktreePath), [], detached)
  assert.deepEqual(detachedTitles, ['Jam · r/abc1234'])
})

test('a standalone session window names its org, repo and branch', async () => {
  const unloaded = standaloneDashboard('#/org/repo/main/session', [session])
  assert.equal(unloaded.run('standaloneTitle()'), null)

  const { titles } = await titledApp('#/org/repo/main/session', [session])
  assert.deepEqual(titles, ['Jam · org/repo/main'])
})

test('a standalone PRs window names its repo', async () => {
  const { titles } = await titledApp(prsHashOf(fooMain), [], selectRepos)

  assert.deepEqual(titles, ['Jam · foo PRs'])
})

test('a standalone PR window names its repo and PR', async () => {
  const unloaded = standaloneDashboard(prHash(fooMain, 12), [], prPageRepos, prsJson(prList))
  assert.equal(unloaded.run('standaloneTitle()'), null)

  const { titles } = await titledApp(prHash(fooMain, 12), [], prPageRepos, prsJson(prList))
  assert.deepEqual(titles, ['Jam · foo #12 Fix login'])
})

test('the title is set once per change', async () => {
  const repos = plain(worktreeRepos)
  const { app, titles } = await titledApp(worktreeHashOf(worktreePath), [], repos)

  await app.run('poll()')
  await settle()
  assert.deepEqual(titles, ['Jam · r/feature'])

  repos.repos[0].worktrees[1].branch = 'renamed'
  await app.run('poll()')
  await settle()
  assert.deepEqual(titles, ['Jam · r/feature', 'Jam · r/renamed'])
})

test('a failed title change tells the user', async () => {
  const app = standaloneDashboard(worktreeHashOf(worktreePath))
  titleRecorder(app, async () => {
    throw new Error('denied')
  })

  await app.run('poll()')
  await settle()
  assert.equal(app.elements.get('modal').open, true)
  assert.equal(app.elements.get('modal-text').textContent, 'Could not set the window title: Error: denied')
})

test('the main window never sets a title', async () => {
  const app = dashboard({
    hash: worktreeHashOf(worktreePath),
    fetcher: (url) => {
      if (url === 'api/repos') return response(JSON.stringify(worktreeRepos))
      if (url === 'api/sessions') return sessionsReply([])
      return response('', false, { status: 404 })
    },
  })
  const titles = titleRecorder(app)

  await app.run('poll()')
  await settle()
  assert.equal(app.run('standaloneTitle()'), null)
  assert.deepEqual(titles, [])
})

// Clicks the bar item link `href` with `modifiers`, and returns true when the page prevented the default.
function clickBarItem(app, href, modifiers = {}) {
  let prevented = false
  const link = { getAttribute: (name) => (name === 'href' ? href : null) }
  const target = { closest: (selector) => (selector.includes('a.bar-item') ? link : null) }

  app.elements.get('worktree-bar').dispatch('click', { target, ...modifiers, preventDefault: () => { prevented = true } })
  return prevented
}

test('Cmd+click on a bar item opens it in a new app window', async () => {
  const { app } = await worktreeApp(worktreePath, [worktreeSession])
  const opened = appOpener(app)

  assert.equal(clickBarItem(app, '#/o/r/main/s1'), false)
  assert.ok(clickBarItem(app, '#/o/r/main/s1', { metaKey: true }))
  await settle()

  assert.deepEqual(opened, ['#/o/r/main/s1'])
  assert.equal(app.context.location.hash, '#/o/r/main/s1')
})

test('Cmd+click in a standalone window opens another window and stays put', async () => {
  const root = worktreeHashOf(worktreePath)
  const app = await standaloneApp(root, [worktreeSession])
  const opened = appOpener(app)

  assert.ok(clickBarItem(app, '#/o/r/main/s1', { metaKey: true }))
  await settle()

  assert.deepEqual(opened, ['#/o/r/main/s1'])
  assert.equal(app.context.location.hash, '#/o/r/main/s1')
})

// Returns a dashboard on the page of `shown`, a session `s1` of `o/r`, after one poll of an api that answers `api/repos` with `repos`.
async function sessionPageApp(shown = worktreeSession, repos = worktreeRepos) {
  const app = await reposApp(repos, [shown], '#/o/r/main/s1')
  await settle()
  return app
}

test('i and e on a session item post to the worktree open route', async () => {
  const { app, posts, sockets } = await sessionItemApp()

  for (const key of ['i', 'e']) assert.ok(press(app, key), `${key} is taken`)
  await settle()
  assert.deepEqual(posts, ['intellij', 'zed'].map((tool) => `api/open/${tool}?path=${encodedWorktree}`))
  assert.equal(app.context.location.hash, '#/o/r/main/s1')
  assert.equal(sockets.length, 0)
})

test('c on a session item does nothing', async () => {
  const { app, posts } = await sessionItemApp()

  assert.equal(press(app, 'c'), false)
  await settle()
  assert.equal(app.context.location.hash, '#/o/r/main/s1')
  assert.deepEqual(posts, [])
})

test('a, w and the arrows still act on a session item', async () => {
  const api = fileApi({ 'walk.json': walkJson, 'overview.md': '# Overview\n', 'steps/01.md': '## 1\n' })
  const app = await openSession(api, { ...walkSession('walk'), worktree: worktreePath })
  app.context.repos = worktreeRepos
  app.run('reposState = repos')
  app.context.messages = []
  app.run('ask = async (message) => { messages.push(message); return false }')

  assert.ok(press(app, 'a'))
  await settle()
  assert.deepEqual(app.context.messages, ['Archive o/r/main/s? The dashboard will no longer list it.'])

  assert.equal(app.run('sessionView.selected'), 0)
  assert.ok(press(app, 'ArrowDown'))
  assert.equal(app.run('sessionView.selected'), 1)
  app.window.dispatch('hashchange')
  await settle()

  assert.ok(press(app, 'w'))
  assert.equal(app.run('editing.path'), 'steps/01.md')
  assert.equal(editor(app).tagName, 'TEXTAREA')
})

test('the session strip button archives the session', async () => {
  const app = await sessionPageApp()
  app.context.messages = []
  app.run('ask = async (message) => { messages.push(message); return false }')

  const button = { dataset: { action: 'archive' }, closest: () => ({ dataset: { dir: worktreeSession.dir } }) }
  const target = { closest: (selector) => (selector === 'button[data-action]' ? button : null) }
  app.elements.get('session-card').dispatch('click', { target })
  await settle()
  assert.deepEqual(app.context.messages, ['Archive o/r/main/s1? The dashboard will no longer list it.'])
})

test('o, i and e on a session item without a listed worktree post to the session open route', async () => {
  for (const worktree of [undefined, '', '/s/o/r/gone', mainPath]) {
    const { app, posts, sockets } = await sessionItemApp([{ ...worktreeSession, worktree }], () => response(JSON.stringify(linkedRepos)))

    for (const key of ['o', 'i', 'e']) assert.ok(press(app, key), `${key} on worktree ${JSON.stringify(worktree)}`)
    await settle()
    assert.deepEqual(posts, ['github', 'intellij', 'zed'].map((tool) => `api/open/${tool}/o/r/main/s1`))
    assert.equal(app.context.location.hash, '#/o/r/main/s1')
    assert.equal(sockets.length, 0)
  }
})

test('g and t on a session item without a listed worktree tell the user', async () => {
  for (const worktree of [undefined, '', '/s/o/r/gone', mainPath]) {
    const { app, posts, sockets } = await sessionItemApp([{ ...worktreeSession, worktree }], () => response(JSON.stringify(linkedRepos)))

    for (const key of ['g', 't']) {
      assert.ok(press(app, key), `${key} on worktree ${JSON.stringify(worktree)}`)
      assert.equal(app.elements.get('modal').open, true)
      assert.equal(app.elements.get('modal-text').textContent, 'Terminals open only in a linked worktree.')
      closeModal(app, '')
    }

    await settle()
    assert.equal(app.context.location.hash, '#/o/r/main/s1')
    assert.deepEqual(posts, [])
    assert.equal(sockets.length, 0)
  }
})

test('the card of a main checkout page names the checkout', async () => {
  const { app } = await sessionItemApp([{ ...worktreeSession, worktree: mainPath }], () => response(JSON.stringify(linkedRepos)))
  const card = () => app.elements.get('worktree-card').innerHTML

  assert.equal(textOf(card()), 'o/r o/r/main main checkout')
  assert.doesNotMatch(card(), /data-action/)

  navigate(app, worktreeHashOf(mainPath))
  assert.deepEqual(currentBarLinks(app), [])
  assert.equal(textOf(card()), 'o/r o/r/main main checkout')
})

test('t in a standalone session window selects the Terminal item', async () => {
  const app = await standaloneApp('#/o/r/main/s1', [worktreeSession])
  terminalStubs(app)

  assert.ok(press(app, 't'))
  app.window.dispatch('hashchange')
  assert.equal(app.context.location.hash, worktreeHashOf(worktreePath))
  assert.deepEqual(tabNames(app), ['shell 1*'])
})

test('the worktree keys on a session with a trailing slash act on the listed worktree', async () => {
  const sessions = [{ ...worktreeSession, worktree: `${worktreePath}/` }]
  const { app, posts } = await sessionItemApp(sessions, () => response(JSON.stringify(linkedRepos)), prPageReply)

  assert.ok(press(app, 'o'))
  await settle()
  assert.ok(app.calls.includes(`api/github?path=${encodedWorktree}`))
  assert.deepEqual(app.context.location.assigned, ['https://github.com/o/r/pull/7'])
  assert.deepEqual(posts, [])

  assert.ok(press(app, 'g'))
  assert.equal(app.context.location.hash, worktreeHashOf(worktreePath))
  assert.deepEqual(tabNames(app), ['lazygit*'])
})

test('a standalone session window with a trailing slash has the listed worktree page in scope', async () => {
  const app = await standaloneApp('#/o/r/main/s1', [sessionAt('s1', `${worktreePath}/`)], linkedRepos)

  assert.deepEqual(plain(app.run('standaloneWorktrees()')), [worktreePath])
  assert.equal(scoped(app, worktreeHashOf(worktreePath)), true)
})

test('the session strip shows the archive button with its key', async () => {
  const app = await sessionPageApp()

  assert.match(app.elements.get('session-card').innerHTML, /data-action="archive" title="Archive \(a\)"/)
  assert.doesNotMatch(app.elements.get('session-card').innerHTML, /data-action="worktree"/)
})

// Archives `archived` in `app` once the user confirms, and fires the hash change the archive makes.
async function archive(app, archived) {
  const shown = app.context.location.hash
  app.context.archived = archived
  app.run('ask = async () => true')

  await app.run('archiveSession(archived)')
  if (app.context.location.hash !== shown) app.window.dispatch('hashchange')
  await settle()
}

test('archiving a session in a standalone window shows the root', async () => {
  for (const [root, archived] of [[worktreeHashOf(worktreePath), worktreeSession], ['#/o/r/main/s1', otherSession]]) {
    const app = await standaloneApp(root, [worktreeSession, otherSession])
    navigate(app, `#/o/r/main/${archived.id}`)
    await settle()

    await archive(app, archived)
    assert.equal(app.context.location.hash, root)
  }
})

test('archiving the root session of a standalone window closes it', async () => {
  const root = '#/o/r/main/s1'
  const app = await standaloneApp(root, [worktreeSession])
  const closes = appWindow(app)

  await archive(app, worktreeSession)
  assert.equal(closes.count, 1)
  assert.equal(app.context.location.hash, root)
})

test('a back key on a missing session page of a standalone window goes to the root', async () => {
  for (const [root, id] of [[worktreeHashOf(worktreePath), 's1'], ['#/o/r/main/s1', 's2']]) {
    for (const [key, modifiers] of [['l'], ['Escape'], ['[', { metaKey: true }]]) {
      const sessions = [sessionAt('s1', worktreePath), sessionAt('s2', worktreePath)]
      const app = await standaloneApp(root, sessions)
      navigate(app, `#/o/r/main/${id}`)
      await settle()

      sessions.splice(sessions.findIndex((s) => s.id === id), 1)
      await app.run('poll()')
      await settle()
      assert.equal(pageText(app), 'session not found')

      assert.ok(press(app, key, modifiers), `${key} is taken on ${id}`)
      assert.equal(app.context.location.hash, root)
    }
  }
})

test('archiving a session in the main window shows its worktree page', async () => {
  const { app } = await worktreeApp(worktreePath, [worktreeSession])
  navigate(app, '#/o/r/main/s1')
  await settle()
  const closes = appWindow(app)

  await archive(app, worktreeSession)
  assert.equal(app.context.location.hash, worktreeHashOf(worktreePath))
  assert.equal(closes.count, 0)
})

const newWorktree = { path: '/s/acme/foo/fix-it', branch: 'octonato/fix-it', head: null }

// Returns the `api/worktrees` URL of `name` for `fooMain`.
const newWorktreeUrl = (name) => `api/worktrees?path=%2Fs%2Facme%2Ffoo%2Fmain&name=${encodeURIComponent(name)}`

// Returns a dashboard on `hash` after one poll, with the POST URLs and the pending `api/worktrees` replies.
async function newWorktreeApp(hash) {
  const posts = []
  const creates = []
  const repos = plain(selectRepos)
  const app = dashboard({
    fetcher: (url, options) => {
      if (options?.method === 'POST') {
        posts.push(url)
        return new Promise((resolve) => creates.push(resolve))
      }
      if (url === 'api/repos') return response(JSON.stringify(repos))
      if (url === 'api/sessions') return sessionsReply([])
      if (url.startsWith('api/prs?path=')) return prsJson(prList)()
      return response('', false, { status: 404 })
    },
  })
  app.context.location.hash = hash
  await app.run('poll()')
  await settle()
  return { app, posts, creates, repos }
}

// Types `name` into the open modal and presses Enter in its text field.
function enterName(app, name) {
  const input = app.elements.get('modal-input')
  input.value = name

  let prevented = false
  input.dispatch('keydown', { key: 'Enter', preventDefault: () => { prevented = true } })
  assert.ok(prevented)
}

// Answers the first pending creation with the path of `newWorktree`, which `api/repos` lists from then on, and waits for the board.
async function finishCreate({ creates, repos }) {
  repos.repos[0].worktrees.push(newWorktree)
  creates.shift()(response(JSON.stringify({ path: newWorktree.path })))
  await settle()
}

test('b on the PRs page asks for a name, creates the worktree and opens its page', async () => {
  const stubs = await newWorktreeApp(prsHashOf(fooMain))
  const { app, posts } = stubs

  assert.ok(press(app, 'b'))
  assert.equal(app.elements.get('modal').open, true)
  assert.equal(app.elements.get('modal-input').hidden, false)
  assert.equal(app.elements.get('modal-input').focused, true)
  assert.equal(app.elements.get('modal-text').textContent, 'Name of the new worktree of acme/foo')

  enterName(app, ' fix it ')
  await settle()
  assert.deepEqual(posts, [newWorktreeUrl('fix it')])
  assert.equal(app.context.location.hash, prsHashOf(fooMain))

  await finishCreate(stubs)
  assert.equal(app.context.location.hash, worktreeHashOf(newWorktree.path))
  assert.equal(app.run('creatingWorktree'), false)
})

test('b and the card button on the PRs page create a worktree', async () => {
  for (const act of [(app) => press(app, 'b'), (app) => clickCardButton(app, 'new-worktree')]) {
    const stubs = await newWorktreeApp(prsHashOf(fooMain))
    const { app, posts } = stubs

    act(app)
    assert.equal(app.elements.get('modal').open, true)
    enterName(app, 'fix-it')
    await settle()
    assert.deepEqual(posts, [newWorktreeUrl('fix-it')])

    await finishCreate(stubs)
    assert.equal(app.context.location.hash, worktreeHashOf(newWorktree.path))
  }
})

// Clicks the card button of `action` on the PRs page.
function clickCardButton(app, action) {
  const button = { dataset: { action } }
  const target = { closest: (selector) => (selector === 'button[data-action]' ? button : null) }
  app.elements.get('pr-card').dispatch('click', { target })
}

test('the PRs page card holds the create worktree button', async () => {
  const { app } = await newWorktreeApp(prsHashOf(fooMain))

  assert.match(app.elements.get('pr-card').innerHTML, /data-action="new-worktree" title="Create a worktree \(b\)"/)
})

test('a cancelled or blank name creates nothing', async () => {
  for (const close of [(app) => closeModal(app, 'cancel'), (app) => closeModal(app, ''), (app) => enterName(app, '   ')]) {
    const { app, posts } = await newWorktreeApp(prsHashOf(fooMain))

    assert.ok(press(app, 'b'))
    close(app)
    await settle()
    assert.deepEqual(posts, [])
    assert.equal(app.run('creatingWorktree'), false)
    assert.equal(app.context.location.hash, prsHashOf(fooMain))
  }
})

test('a failed creation tells the error and stays on the page', async () => {
  const { app, creates } = await newWorktreeApp(prsHashOf(fooMain))

  press(app, 'b')
  enterName(app, 'taken')
  await settle()
  creates.shift()(response('Branch octonato/taken already exists', false, { status: 409 }))
  await settle()

  assert.equal(app.elements.get('modal').open, true)
  assert.equal(app.elements.get('modal-input').hidden, true)
  assert.equal(app.elements.get('modal-text').textContent, 'Could not create the worktree taken: Branch octonato/taken already exists')
  assert.equal(app.context.location.hash, prsHashOf(fooMain))
  assert.equal(app.run('creatingWorktree'), false)
})

test('leaving the page during a creation stays where the user went', async () => {
  const stubs = await newWorktreeApp(prsHashOf(fooMain))
  const { app } = stubs

  press(app, 'b')
  enterName(app, 'fix-it')
  await settle()
  navigate(app, '#/')
  await finishCreate(stubs)

  assert.equal(app.context.location.hash, '#/')
})

// The `api/worktrees/remove` URL of `pathA`.
const removeAlphaUrl = `api/worktrees/remove?path=${encodeURIComponent(pathA)}`

// The `api/worktrees/merged` URL of `pathA`.
const mergedAlphaUrl = `api/worktrees/merged?path=${encodeURIComponent(pathA)}`

// The confirm question for the removal of `pathA`.
const removeAlphaQuestion = 'Remove the worktree acme/foo/alpha? Its terminals close. Jam Board deletes the branch alpha.'

// Returns a dashboard on `hash` after one poll of an api that lists `selectRepos` and `sessions`, with fake terminals, the POST URLs and the pending `api/worktrees/remove` replies.
// The `api/worktrees/merged` route answers with `merged`.
async function removeWorktreeApp(hash, sessions = [], search = '', merged = response(JSON.stringify({ merged: true }))) {
  const posts = []
  const removals = []
  const repos = plain(selectRepos)
  const app = dashboard({
    search,
    hash,
    fetcher: (url, options) => {
      if (options?.method === 'POST') {
        posts.push(url)
        if (url.startsWith('api/worktrees/remove')) return new Promise((resolve) => removals.push(resolve))
        return response('', true, { status: 204 })
      }
      if (url === mergedAlphaUrl) return merged
      if (url === 'api/repos') return response(JSON.stringify(repos))
      if (url === 'api/sessions') return sessionsReply(sessions.map(sessionEntry))
      return response('', false, { status: 404 })
    },
  })
  const stubs = terminalStubs(app)
  app.context.location.hash = hash
  await app.run('poll()')
  await settle()
  return { app, posts, removals, repos, ...stubs }
}

// Confirms the removal question and waits for the POST.
async function confirmRemoval(app) {
  await settle()
  assert.equal(app.elements.get('modal').open, true)
  assert.equal(app.elements.get('modal-text').textContent, removeAlphaQuestion)
  assert.equal(app.elements.get('modal-input').hidden, true)

  closeModal(app, 'ok')
  await settle()
}

// Answers the first pending removal with success, after which `api/repos` no longer lists `pathA`, and waits for the board.
async function finishRemoval({ removals, repos }) {
  repos.repos[0].worktrees = repos.repos[0].worktrees.filter((worktree) => worktree.path !== pathA)
  removals.shift()(response('', true, { status: 204 }))
  await settle()
}

test('d on a worktree page removes the worktree, drops its tabs and returns to the home page', async () => {
  const stubs = await removeWorktreeApp(worktreeHashOf(pathA))
  const { app, posts, sockets } = stubs
  clickTab(app, 'add')
  assert.equal(tabsOf(app, pathA).length, 1)

  assert.ok(press(app, 'd'))
  await confirmRemoval(app)
  assert.deepEqual(posts, [removeAlphaUrl])
  assert.equal(app.run('removingWorktree'), true)

  await finishRemoval(stubs)
  assert.equal(app.context.location.hash, '#/')
  assert.equal(app.run('removingWorktree'), false)
  assert.equal(app.run(`worktreeTerms.has(${JSON.stringify(pathA)})`), false)
  assert.equal(sockets[0].closed, true)
})

test('d on a session item removes its worktree and returns to the home page', async () => {
  const stubs = await removeWorktreeApp('#/o/r/main/s1', [sessionAt('s1', pathA)])
  const { app, posts } = stubs

  assert.ok(press(app, 'd'))
  await confirmRemoval(app)
  await finishRemoval(stubs)

  assert.deepEqual(posts, [removeAlphaUrl])
  assert.equal(app.context.location.hash, '#/')
})

test('d does nothing on a session without a listed worktree', async () => {
  const { app, posts } = await removeWorktreeApp('#/o/r/main/s1', [sessionAt('s1', '/s/elsewhere')])

  assert.equal(press(app, 'd'), false)
  assert.notEqual(app.elements.get('modal').open, true)
  assert.deepEqual(posts, [])
})

test('a cancelled removal posts nothing', async () => {
  const { app, posts } = await removeWorktreeApp(worktreeHashOf(pathA))

  press(app, 'd')
  await settle()
  closeModal(app, 'cancel')
  await settle()

  assert.deepEqual(posts, [])
  assert.equal(app.run('removingWorktree'), false)
  assert.equal(app.context.location.hash, worktreeHashOf(pathA))
})

// The force question for the removal of `pathA` when its branch is not merged.
const forceAlphaQuestion = 'The branch alpha is not merged into main yet. Force removes the worktree acme/foo/alpha and deletes the branch anyway. Its terminals close.'

test('Force on an unmerged worktree posts a forced removal and returns to the home page', async () => {
  const unmerged = response(JSON.stringify({ merged: false }))
  const stubs = await removeWorktreeApp(worktreeHashOf(pathA), [], '', unmerged)
  const { app, posts } = stubs

  press(app, 'd')
  await settle()

  assert.equal(app.elements.get('modal').open, true)
  assert.equal(app.elements.get('modal-text').textContent, forceAlphaQuestion)
  assert.equal(app.elements.get('modal-ok').textContent, 'Force')
  assert.equal(app.elements.get('modal-cancel').hidden, false)

  closeModal(app, 'ok')
  await settle()

  assert.deepEqual(posts, [`${removeAlphaUrl}&force=true`])
  assert.equal(app.elements.get('modal-ok').textContent, 'OK')

  await finishRemoval(stubs)
  assert.equal(app.context.location.hash, '#/')
  assert.equal(app.run('removingWorktree'), false)
})

test('a cancelled force on an unmerged worktree posts nothing', async () => {
  const unmerged = response(JSON.stringify({ merged: false }))
  const { app, posts } = await removeWorktreeApp(worktreeHashOf(pathA), [], '', unmerged)

  press(app, 'd')
  await settle()
  closeModal(app, 'cancel')
  await settle()

  assert.deepEqual(posts, [])
  assert.equal(app.elements.get('modal-ok').textContent, 'OK')
  assert.equal(app.run('removingWorktree'), false)
  assert.equal(app.context.location.hash, worktreeHashOf(pathA))
})

test('a failed merge check tells the error and posts nothing', async () => {
  const failed = response('boom', false, { status: 500 })
  const { app, posts } = await removeWorktreeApp(worktreeHashOf(pathA), [], '', failed)

  press(app, 'd')
  await settle()

  assert.equal(app.elements.get('modal-text').textContent, `Could not check the worktree acme/foo/alpha: 500 ${mergedAlphaUrl}`)
  assert.equal(app.run('removingWorktree'), false)

  closeModal(app, 'ok')
  await settle()

  assert.deepEqual(posts, [])
})

test('a second d during a removal asks nothing', async () => {
  const stubs = await removeWorktreeApp(worktreeHashOf(pathA))
  const { app, posts } = stubs

  press(app, 'd')
  await confirmRemoval(app)
  press(app, 'd')
  assert.notEqual(app.elements.get('modal').open, true)

  await finishRemoval(stubs)
  assert.deepEqual(posts, [removeAlphaUrl])
})

test('a failed removal tells the error and stays on the page', async () => {
  const { app, removals } = await removeWorktreeApp(worktreeHashOf(pathA))

  press(app, 'd')
  await confirmRemoval(app)
  removals.shift()(response('fatal: contains modified or untracked files', false, { status: 409 }))
  await settle()

  assert.equal(app.elements.get('modal').open, true)
  assert.equal(app.elements.get('modal-text').textContent, 'Could not remove the worktree acme/foo/alpha: fatal: contains modified or untracked files')
  assert.equal(app.context.location.hash, worktreeHashOf(pathA))
  assert.equal(app.run('removingWorktree'), false)
})

test('leaving the page during a removal stays where the user went', async () => {
  const stubs = await removeWorktreeApp(worktreeHashOf(pathA))
  const { app } = stubs

  press(app, 'd')
  await confirmRemoval(app)
  navigate(app, '#/')
  await finishRemoval(stubs)

  assert.equal(app.context.location.hash, '#/')
})

test('removing the worktree of a standalone window closes it', async () => {
  const stubs = await removeWorktreeApp(worktreeHashOf(pathA), [], '?standalone')
  const { app } = stubs
  const closes = appWindow(app)

  press(app, 'd')
  await confirmRemoval(app)
  await finishRemoval(stubs)

  assert.equal(closes.count, 1)
  assert.equal(app.context.location.hash, worktreeHashOf(pathA))
})

const jumpDialog = (app) => app.elements.get('jump')
const jumpText = (app) => textOf(app.elements.get('jump-list').innerHTML)
const jumpTabsText = (app) => textOf(app.elements.get('jump-tabs').innerHTML)

// Returns the label of each tab the pop-up marks active.
const activeJumpTab = (app) => [...app.elements.get('jump-tabs').innerHTML.matchAll(/aria-selected="true">([^<]*)</g)].map((match) => match[1])

// Returns the text of each selected row of the pop-up.
const selectedJumpText = (app) => [...app.elements.get('jump-list').innerHTML.matchAll(/<div class="jump-row selected"[^>]*>([\s\S]*?)<\/div>/g)]
  .map((match) => textOf(match[1]))

const shift = { metaKey: true, shiftKey: true }

// Returns the paths of the rows the pop-up shows.
const jumpPaths = (app) => plain(app.run('shownJumpRows().map((row) => row.path)'))

// Types `text` into the field of the pop-up.
function typeJump(app, text) {
  const field = app.elements.get('jump-input')
  field.value = text
  field.dispatch('input')
}

// Clicks the pop-up tab label of `tab`.
function clickJumpTab(app, tab) {
  const button = { dataset: { tab } }
  const target = { closest: (selector) => (selector === 'button[data-tab]' ? button : null) }
  app.elements.get('jump-tabs').dispatch('click', { target })
}

// The repos of `selectRepos` and a checkout with an error.
const jumpRepos = {
  error: null,
  repos: [
    ...selectRepos.repos,
    { org: 'x', repo: 'broken', path: '/s/x/broken', branch: null, error: 'not a git checkout', worktrees: [{ path: '/s/x/wt', branch: 'wt', head: null }] },
  ],
}

test('each shortcut opens the pop-up on its tab', async () => {
  const cases = [
    ['b', shift, 'branches', 'acme/foo/main o/r/main'],
    ['w', shift, 'worktrees', 'acme/foo/alpha acme/foo/beta o/r/gamma'],
    ['t', shift, 'terminals', 'No match.'],
    ['B', shift, 'branches', 'acme/foo/main o/r/main'],
  ]
  for (const [key, modifiers, tab, text] of cases) {
    const app = await reposApp(jumpRepos)

    assert.ok(press(app, key, modifiers))
    assert.equal(jumpDialog(app).open, true)
    assert.equal(app.elements.get('jump-input').focused, true)
    assert.equal(app.run('jump.tab'), tab)
    assert.equal(jumpText(app), text)
    assert.equal(jumpTabsText(app), 'Branches Worktrees Terminals')
    assert.deepEqual(activeJumpTab(app), [plain(app.run('JUMP_TABS')).find((entry) => entry.tab === tab).label])
  }
})

test('jumpRows lists each main checkout, then its worktrees', async () => {
  const app = await reposApp(jumpRepos)
  assert.deepEqual(plain(app.run('jumpRows()')), [
    { path: fooMain, kind: 'branch', label: 'acme/foo/main', branch: 'main', hash: prsHashOf(fooMain), terminals: false, state: null },
    { path: pathA, kind: 'worktree', label: 'acme/foo/alpha', branch: 'alpha', hash: worktreeHashOf(pathA), terminals: false, state: null },
    { path: pathB, kind: 'worktree', label: 'acme/foo/beta', branch: 'beta', hash: worktreeHashOf(pathB), terminals: false, state: null },
    { path: orMain, kind: 'branch', label: 'o/r/main', branch: 'main', hash: prsHashOf(orMain), terminals: false, state: null },
    { path: pathC, kind: 'worktree', label: 'o/r/gamma', branch: 'gamma', hash: worktreeHashOf(pathC), terminals: false, state: null },
  ])
})

test('Cmd+B opens no pop-up', async () => {
  const app = await reposApp(selectRepos)
  assert.equal(press(app, 'b', cmd), false)
  assert.equal(app.run('jump'), null)
  assert.notEqual(jumpDialog(app).open, true)
})

test('Cmd+K with any modifiers and the tab shortcuts with Ctrl or Alt open no pop-up', async () => {
  const app = await reposApp(selectRepos)

  for (const modifiers of [{}, { shiftKey: true }, { ctrlKey: true }, { altKey: true }]) {
    press(app, 'k', { ...cmd, ...modifiers })
    assert.equal(app.run('jump'), null)
  }

  for (const key of ['b', 'w', 't']) {
    for (const modifiers of [{ ctrlKey: true }, { altKey: true }]) {
      press(app, key, { ...shift, ...modifiers })
      assert.equal(app.run('jump'), null)
    }
  }
  assert.notEqual(jumpDialog(app).open, true)
})

test('typing in the pop-up filters its rows and selects the first one', async () => {
  const app = await reposApp(selectRepos)
  press(app, 'w', shift)
  for (let i = 0; i < 2; i += 1) press(app, 'ArrowDown')
  assert.equal(app.run('jump.selected'), pathC)

  typeJump(app, 'acme')
  assert.deepEqual(jumpPaths(app), [pathA, pathB])
  assert.equal(app.run('jump.selected'), pathA)
  assert.equal(jumpText(app), 'acme/foo/alpha acme/foo/beta')

  typeJump(app, 'foo  ETA')
  assert.deepEqual(jumpPaths(app), [pathB])
  assert.equal(app.run('jump.selected'), pathB)

  typeJump(app, 'nothing')
  assert.deepEqual(jumpPaths(app), [])
  assert.equal(app.run('jump.selected'), null)
  assert.equal(jumpText(app), 'No match.')
})

test('arrows move the pop-up selection and stop at the ends', async () => {
  const app = await reposApp(selectRepos)
  press(app, 'w', shift)
  assert.equal(app.run('jump.selected'), pathA)
  assert.deepEqual(selectedJumpText(app), ['acme/foo/alpha'])

  assert.ok(press(app, 'ArrowUp'))
  assert.equal(app.run('jump.selected'), pathA)

  for (const path of [pathB, pathC, pathC]) {
    assert.ok(press(app, 'ArrowDown'))
    assert.equal(app.run('jump.selected'), path)
  }
  assert.deepEqual(selectedJumpText(app), ['o/r/gamma'])

  assert.ok(press(app, 'ArrowUp'))
  assert.equal(app.run('jump.selected'), pathB)
})

test('Enter opens the PRs page of a branch and the worktree page of a worktree', async () => {
  const app = await reposApp(selectRepos)

  press(app, 'b', shift)
  assert.ok(press(app, 'Enter'))
  assert.equal(app.context.location.hash, prsHashOf(fooMain))
  assert.equal(app.run('jump'), null)
  assert.equal(jumpDialog(app).open, false)

  app.window.dispatch('hashchange')
  press(app, 'w', shift)
  assert.ok(press(app, 'Enter'))
  assert.equal(app.context.location.hash, worktreeHashOf(pathA))
  assert.equal(app.run('jump'), null)
  assert.equal(jumpDialog(app).open, false)
})

test('the shortcut of the active tab closes the pop-up; another shortcut switches the tab', async () => {
  const app = await reposApp(selectRepos)

  press(app, 'w', shift)
  press(app, 'ArrowDown')
  assert.equal(app.run('jump.tab'), 'worktrees')
  assert.equal(app.run('jump.selected'), pathB)

  assert.ok(press(app, 'b', shift))
  assert.equal(app.run('jump.tab'), 'branches')
  assert.equal(app.run('jump.selected'), fooMain)

  assert.ok(press(app, 'b', shift))
  assert.equal(app.run('jump'), null)
  assert.equal(jumpDialog(app).open, false)
})

test('Shift+Cmd+[ and Shift+Cmd+] step through the tabs and wrap', async () => {
  const app = await reposApp(selectRepos)
  press(app, 'b', shift)

  for (const tab of ['worktrees', 'terminals', 'branches']) {
    assert.ok(press(app, ']', shift))
    assert.equal(app.run('jump.tab'), tab)
  }
  assert.ok(press(app, '{', shift))
  assert.equal(app.run('jump.tab'), 'terminals')
  assert.ok(press(app, '}', shift))
  assert.equal(app.run('jump.tab'), 'branches')
  assert.ok(press(app, '[', shift))
  assert.equal(app.run('jump.tab'), 'terminals')
  assert.deepEqual(activeJumpTab(app), ['Terminals'])
})

test('clicking a tab label switches the tab and focuses the field', async () => {
  const app = await reposApp(selectRepos)
  press(app, 'b', shift)
  app.elements.get('jump-input').focused = false

  clickJumpTab(app, 'worktrees')
  assert.equal(app.run('jump.tab'), 'worktrees')
  assert.equal(jumpText(app), 'acme/foo/alpha acme/foo/beta o/r/gamma')
  assert.equal(app.elements.get('jump-input').focused, true)
})

test('a tab with no match has no selection and Enter does nothing', async () => {
  const app = await reposApp(selectRepos)
  press(app, 'w', shift)
  typeJump(app, 'alpha')

  press(app, '[', shift)
  assert.equal(app.run('jump.tab'), 'branches')
  assert.equal(jumpText(app), 'No match.')
  assert.equal(app.run('jump.selected'), null)
  assert.equal(press(app, 'Enter'), false)
  assert.equal(app.context.location.hash, '#/')
})

test('Shift+Cmd+] with the pop-up closed still shows the next terminal tab', async () => {
  const { app } = await worktreeApp()
  clickTab(app, 'add')
  clickTab(app, 'add')
  assert.deepEqual(tabNames(app), ['shell 1', 'shell 2*'])

  assert.ok(press(app, ']', shift))
  assert.equal(app.run('jump'), null)
  assert.notEqual(jumpDialog(app).open, true)
  assert.deepEqual(tabNames(app), ['shell 1*', 'shell 2'])
})

test('Esc and a native close clear the pop-up', async () => {
  const app = await reposApp(selectRepos)

  press(app, 'w', shift)
  assert.ok(press(app, 'Escape'))
  assert.equal(app.run('jump'), null)
  assert.equal(jumpDialog(app).open, false)
  assert.equal(app.context.location.hash, '#/')

  press(app, 'b', shift)
  jumpDialog(app).close()
  assert.equal(app.run('jump'), null, 'a native Esc clears the pop-up')
})

test('the filter stays when the tab changes and matches the branch name', async () => {
  const { app } = await worktreeApp(worktreePath, [], () => response(JSON.stringify(linkedRepos)))
  press(app, 'w', shift)

  typeJump(app, 'feature')
  assert.equal(jumpText(app), "o/r/work tree's")

  press(app, 'b', shift)
  assert.equal(app.run('jump.filter'), 'feature')
  assert.equal(jumpText(app), 'No match.')
})

test('a worktree with terminal tabs shows ▣ and the Terminals tab lists it', async () => {
  const { app, sockets } = await worktreeApp(worktreePath, [], () => response(JSON.stringify(linkedRepos)))
  clickTab(app, 'add')

  press(app, 't', shift)
  assert.equal(jumpText(app), "o/r/work tree's ▣")
  assert.equal(app.run('jump.selected'), worktreePath)

  press(app, 'w', shift)
  assert.equal(jumpText(app), "o/r/work tree's ▣")

  press(app, 't', shift)
  sockets[0].onclose({ code: 1000, reason: '' })
  app.run('render()')
  assert.equal(jumpText(app), 'No match.')
  assert.equal(app.run('jump.selected'), null)
})

test('a main checkout with terminal tabs shows no ▣ and has no row in Terminals', async () => {
  const { app } = await worktreeApp(mainPath, [sessionAt('s1', mainPath)], () => response(JSON.stringify(linkedRepos)))
  toTerminalItem(app, mainPath)
  clickTab(app, 'add')
  assert.equal(tabsOf(app, mainPath).length, 1)

  press(app, 'w', shift)
  assert.equal(jumpText(app), "o/r/work tree's")

  press(app, 't', shift)
  assert.equal(jumpText(app), 'No match.')
})

test('the pop-up row and the bar item color their square', async () => {
  let running = [shellOnServer, { ...claudeOnServer, state: 'attention' }]
  const { app } = await worktreeApp(worktreePath, [], () => response(JSON.stringify(linkedRepos)), () => terminalsReply(running))
  const bar = () => app.elements.get('worktree-bar').innerHTML
  const list = () => app.elements.get('jump-list').innerHTML
  press(app, 't', shift)

  assert.match(bar(), /<span class="term-attention" title="needs you">▣<\/span> Terminal<\/a>/)
  assert.match(list(), /<span class="jump-term term-attention" title="needs you">▣<\/span>/)
  assert.equal(barLinks(app)[0].text, '▣ Terminal')
  assert.equal(jumpText(app), "o/r/work tree's ▣")

  running = [{ ...shellOnServer, state: 'idle' }, { ...claudeOnServer, state: 'idle' }]
  await app.run('poll()')
  assert.match(bar(), /<span class="term-idle" title="idle">▣<\/span> Terminal<\/a>/)
  assert.match(list(), /<span class="jump-term term-idle" title="idle">▣<\/span>/)

  running = [shellOnServer, { ...claudeOnServer, state: 'idle' }]
  await app.run('poll()')
  assert.match(bar(), /<span class="term-busy" title="busy">▣<\/span> Terminal<\/a>/)
  assert.match(list(), /<span class="jump-term term-busy" title="busy">▣<\/span>/)

  assert.match(html, /\.term-attention \{ color: var\(--critical\); \}/)
  assert.match(html, /\.term-idle \{ color: var\(--accent\); \}/)
  assert.match(html, /\.term-busy \{ color: var\(--ink-2\); \}/)
})

test('the header alert and the pop-up Terminals tab show ⚠ while a tab needs attention', async () => {
  let running = [shellOnServer, { ...claudeOnServer, state: 'attention' }]
  const { app } = await worktreeApp(worktreePath, [], undefined, () => terminalsReply(running))
  const alert = '<span class="term-attention" title="needs you">⚠</span>'
  press(app, 'b', shift)

  assert.equal(app.elements.get('alert').innerHTML, ` ${alert}`)
  assert.ok(app.elements.get('jump-tabs').innerHTML.includes(`>Terminals ${alert}</button>`))
  assert.equal(jumpTabsText(app), 'Branches Worktrees Terminals ⚠')

  running = [shellOnServer, { ...claudeOnServer, state: 'idle' }]
  await app.run('poll()')
  assert.equal(app.elements.get('alert').innerHTML, '')
  assert.equal(jumpTabsText(app), 'Branches Worktrees Terminals')
})

test('closing a tab in attention drops the red marks', async () => {
  const { app } = await runningApp([shellOnServer, { ...claudeOnServer, state: 'attention' }])
  const [, claude] = tabsOf(app)
  const parts = ['alert', 'jump-tabs', 'jump-list', 'worktree-bar', 'term-tabs']
  const marked = () => parts.filter((id) => /term-attention|⚠/.test(app.elements.get(id).innerHTML))
  press(app, 'w', shift)
  assert.deepEqual(marked(), parts)

  clickTab(app, 'close', claude.id)
  app.run('render()')
  assert.deepEqual(marked(), [])

  press(app, 'Escape')
  navigate(app, '#/')
  assert.doesNotMatch(app.elements.get('dashboard').innerHTML, /term-attention/)
})

test('the pop-up shortcuts open the pop-up from a terminal tab and from the editor', async () => {
  const terminal = { closest: (selector) => (selector === '#term-view' ? {} : null) }
  for (const key of ['b', 'w', 't']) {
    const app = await reposApp(selectRepos, [], worktreeHashOf(pathA))

    assert.ok(press(app, key, shift, terminal))
    assert.equal(jumpDialog(app).open, true)
  }

  const api = fileApi({ 'spec.md': '# Spec\n' })
  const app = await openFile(api, 'spec.md')
  press(app, 'w')
  editor(app).value = '# Typed\n'

  assert.ok(press(app, 'w', shift, editor(app)))
  await settle()
  assert.equal(jumpDialog(app).open, true)
  assert.equal(app.run('jump.tab'), 'worktrees')
  assert.deepEqual(api.puts, [])
  assert.equal(app.run('editing.editor.value()'), '# Typed\n')
})

test('keys in the pop-up do not reach the page', async () => {
  const app = await reposApp(selectRepos, [], worktreeHashOf(pathA))

  press(app, 'w', shift)
  assert.equal(press(app, 'd'), false)
  assert.notEqual(app.elements.get('modal').open, true)
  assert.equal(app.run('removingWorktree'), false)

  assert.ok(press(app, 'ArrowDown'))
  assert.ok(press(app, 'ArrowDown'))
  assert.equal(app.run('jump.selected'), pathC)
  assert.equal(app.context.location.hash, worktreeHashOf(pathA))

  assert.equal(press(app, '?', { shiftKey: true }), false)
  assert.notEqual(shortcutsDialog(app).open, true)

  const { app: page, sockets } = await worktreeApp()
  press(page, 'w', shift)
  assert.equal(press(page, 't', cmd), false)
  assert.equal(sockets.length, 0)
})

test('the pop-up shortcuts do nothing while the modal is open', async () => {
  const app = await reposApp(selectRepos)

  app.elements.get('modal').open = true
  assert.equal(press(app, 'w', shift), false)
  assert.equal(app.run('jump'), null)
  assert.notEqual(jumpDialog(app).open, true)

  app.elements.get('modal').open = false
  press(app, '?', { shiftKey: true })
  assert.equal(press(app, 'b', shift), false)
  assert.equal(app.run('jump'), null)
  assert.notEqual(jumpDialog(app).open, true)
})

test('the modal above the pop-up keeps its keys', async () => {
  const app = await reposApp(selectRepos)
  const opened = appOpener(app)

  menu(app, 'go-branches')
  app.run('tell("Could not refresh.")')
  assert.equal(app.elements.get('modal').open, true)

  assert.equal(press(app, 'Enter'), false)
  assert.equal(press(app, 'Enter', cmd), false)
  await settle()
  assert.equal(app.context.location.hash, '#/')
  assert.deepEqual(opened, [])

  assert.equal(press(app, 'Escape'), false)
  assert.equal(press(app, 'b', shift), false)
  menu(app, 'go-branches')
  assert.equal(app.run('jump.tab'), 'branches')
  assert.equal(jumpDialog(app).open, true)

  closeModal(app, '')
  assert.ok(press(app, 'Escape'))
  assert.equal(app.run('jump'), null)
  assert.equal(jumpDialog(app).open, false)
})

test('Enter on the discard prompt above the pop-up opens no row', async () => {
  const app = await openFile(fileApi({ 'spec.md': '# Spec\n' }), 'spec.md')
  const closes = appWindow(app)
  const href = app.context.location.hash
  app.context.repos = selectRepos
  app.run('reposState = repos')

  press(app, 'w')
  editor(app).value = '# Typed\n'
  menu(app, 'go-branches')
  assert.equal(app.run('onCloseRequested()'), false)
  assert.equal(app.elements.get('modal-text').textContent, 'Discard your changes?')

  assert.equal(press(app, 'Enter'), false)
  closeModal(app, 'cancel')
  await settle()
  assert.equal(app.context.location.hash, href)
  assert.equal(closes.count, 0)
  assert.equal(app.run('editing.editor.value()'), '# Typed\n')
  assert.equal(jumpDialog(app).open, true)
})

test('the pop-up is empty and Enter does nothing before the repos load', () => {
  const app = dashboard()
  app.context.location.hash = '#/'

  assert.ok(press(app, 'b', shift))
  assert.equal(jumpText(app), 'No match.')
  assert.equal(app.run('jump.selected'), null)

  assert.equal(press(app, 'Enter'), false)
  assert.equal(app.context.location.hash, '#/')
  assert.equal(jumpDialog(app).open, true)
})

test('a poll keeps the pop-up filter and selection', async () => {
  const repos = plain(selectRepos)
  const app = await reposApp(repos)
  press(app, 'w', shift)
  typeJump(app, 'acme')
  press(app, 'ArrowDown')

  await app.run('poll()')
  assert.equal(app.run('jump.filter'), 'acme')
  assert.equal(app.run('jump.selected'), pathB)
  assert.deepEqual(selectedJumpText(app), ['acme/foo/beta'])

  repos.repos[0].worktrees = repos.repos[0].worktrees.filter((worktree) => worktree.path !== pathB)
  await app.run('poll()')
  assert.equal(app.run('jump.selected'), pathA)
  assert.equal(jumpText(app), 'acme/foo/alpha')
})

// Returns a counter of the writes to the innerHTML of the element `id`.
function countHtmlWrites(app, id) {
  const el = app.elements.get(id)
  const { get, set } = Object.getOwnPropertyDescriptor(el, 'innerHTML')
  const writes = { count: 0 }
  Object.defineProperty(el, 'innerHTML', {
    configurable: true,
    get,
    set: (value) => {
      writes.count += 1
      set(value)
    },
  })
  return writes
}

test('a poll leaves the pop-up tab strip unwritten; a tab switch and a fresh open draw it', async () => {
  const app = await reposApp(selectRepos)
  press(app, 'b', shift)
  const writes = countHtmlWrites(app, 'jump-tabs')

  await app.run('poll()')
  app.run('render()')
  assert.equal(writes.count, 0)

  press(app, ']', shift)
  assert.equal(writes.count, 1)
  assert.deepEqual(activeJumpTab(app), ['Worktrees'])

  press(app, 'Escape')
  press(app, 'b', shift)
  assert.equal(writes.count, 2)
  assert.deepEqual(activeJumpTab(app), ['Branches'])
})

test('Enter on a worktree row while the editor holds unsaved changes asks to discard them', async () => {
  const app = await openFile(fileApi({ 'spec.md': '# Spec\n' }), 'spec.md')
  terminalStubs(app)
  const href = app.context.location.hash
  app.context.repos = selectRepos
  app.run('reposState = repos')

  press(app, 'w')
  editor(app).value = '# Typed\n'
  press(app, 'w', shift, editor(app))
  assert.ok(press(app, 'Enter'))
  app.window.dispatch('hashchange')
  assert.equal(app.elements.get('modal').open, true)
  assert.equal(app.elements.get('modal-text').textContent, 'Discard your changes?')

  closeModal(app, 'cancel')
  await settle()
  assert.equal(app.context.location.hash, href)
  assert.equal(app.run('editing.editor.value()'), '# Typed\n')

  press(app, 'w', shift, editor(app))
  press(app, 'Enter')
  app.window.dispatch('hashchange')
  closeModal(app, 'ok')
  await settle()
  assert.equal(app.run('editing'), null)
  assert.equal(app.context.location.hash, worktreeHashOf(pathA))
})

test('Cmd+Enter in the main window opens the row in its own window', async () => {
  const app = await reposApp(selectRepos)
  const opened = appOpener(app)

  menu(app, 'go-worktrees')
  assert.ok(press(app, 'Enter', cmd))
  await settle()

  assert.deepEqual(opened, [worktreeHashOf(pathA)])
  assert.equal(app.context.location.hash, '#/')
  assert.equal(app.run('jump'), null)
  assert.equal(jumpDialog(app).open, false)
})

test('Enter in a standalone window opens the row in its own window and keeps the page', async () => {
  const root = worktreeHashOf(pathA)
  const app = await standaloneApp(root, [], selectRepos)
  const opened = appOpener(app)

  menu(app, 'go-branches')
  assert.ok(press(app, 'Enter'))
  await settle()

  assert.deepEqual(opened, [prsHashOf(fooMain)])
  assert.equal(app.context.location.hash, root)
  assert.equal(app.run('jump'), null)
  assert.equal(jumpDialog(app).open, false)
})

test('Cmd+Enter in a browser behaves like Enter', async () => {
  const app = await reposApp(selectRepos)

  press(app, 'w', shift)
  assert.ok(press(app, 'Enter', cmd))

  assert.equal(app.context.location.hash, worktreeHashOf(pathA))
  assert.equal(app.run('jump'), null)
  assert.equal(jumpDialog(app).open, false)
})

test('the shortcuts dialog lists the pop-up shortcuts', () => {
  const app = dashboard()
  app.context.location.hash = '#/'
  press(app, '?', { shiftKey: true })

  assert.match(shortcutsText(app), /^Everywhere \? Show or hide the shortcuts ⌘ click Open a repo tile, row or bar item in a new window ⇧⌘B Open the pop-up on Branches ⇧⌘W Open the pop-up on Worktrees ⇧⌘T Open the pop-up on Terminals ⇧⌘G Open the GitHub pop-up ⌘= ⌘- Make the text of the shown tab bigger or smaller Pop-up /)
})

test('the shortcuts dialog lists the pop-up tab keys', () => {
  const app = dashboard()
  app.context.location.hash = '#/'
  press(app, '?', { shiftKey: true })

  assert.match(shortcutsText(app), /Pop-up ↑ ↓ Move the selection ⇧⌘\[ ⇧⌘\] Show the previous or next tab Enter Open the selected row ⌘Enter Open the selected row in its own window Esc Close the pop-up Filter field /)
})

const githubMain = '/a/main'
const githubWorktree = '/a/feature x+y'

// The repos of a checkout at `githubMain` with the linked worktree `githubWorktree`, as `api/repos` lists them.
const githubRepos = {
  error: null,
  repos: [{ org: 'a', repo: 'r', path: githubMain, error: null, worktrees: [{ path: githubWorktree, branch: 'feature', head: null }] }],
}

// Returns the hash of the GitHub item of `path`.
const githubHashOf = (path) => `#/github/${encodeURIComponent(path)}`

// Returns the dashboard of `worktreeApp(path, sessions)` on the checkouts of `githubRepos`, in the app with a stub `invoke`.
async function githubApp(path, sessions = []) {
  const opened = await worktreeApp(path, sessions, () => response(JSON.stringify(githubRepos)))
  opened.app.window.__TAURI__ = { core: { invoke: async () => {} } }
  opened.app.run('render()')
  return opened
}

test('the GitHub route parses', () => {
  const app = dashboard()

  assert.deepEqual(plain(app.run('parseRoute("#/github/%2Fa%2Ffeature%20x%2By")')), { kind: 'github', path: '/a/feature x+y' })
  assert.equal(app.run(`githubHash(${JSON.stringify(githubWorktree)})`), '#/github/%2Fa%2Ffeature%20x%2By')
})

// Runs the Go menu item `id`, follows the new hash, and returns true when the page acted.
async function goMenu(app, id) {
  const acted = menu(app, id)
  app.window.dispatch('hashchange')
  await settle()
  return acted
}

test('the GitHub item shows in the app on configured checkouts once Cmd+G opens it', async () => {
  const sessions = [sessionAt('s1', githubWorktree), sessionAt('s2', githubMain)]
  const { app } = await githubApp(githubWorktree, sessions)
  assert.deepEqual(barLinks(app), [{ href: '#/o/r/main/s1', text: 's1 build implement' }])

  assert.ok(await goMenu(app, 'go-github-item'))
  assert.equal(app.context.location.hash, githubHashOf(githubWorktree))
  assert.deepEqual(barLinks(app), [
    { href: githubHashOf(githubWorktree), text: 'GitHub' },
    { href: '#/o/r/main/s1', text: 's1 build implement' },
  ])
  assert.match(app.elements.get('worktree-bar').innerHTML, /<svg viewBox="0 0 16 16" aria-hidden="true"><path fill="currentColor"/)

  navigate(app, '#/o/r/main/s1')
  await settle()
  assert.deepEqual(barLinks(app).map(({ text }) => text), ['GitHub', 's1 build implement'])

  navigate(app, worktreeHashOf(githubMain))
  await settle()
  assert.equal(app.context.location.hash, '#/o/r/main/s2')
  assert.deepEqual(barLinks(app).map(({ text }) => text), ['s2 build implement'])

  assert.ok(await goMenu(app, 'go-github-item'))
  assert.deepEqual(barLinks(app), [
    { href: githubHashOf(githubMain), text: 'GitHub' },
    { href: '#/o/r/main/s2', text: 's2 build implement' },
  ])
})

test('Cmd+click on the GitHub button of the worktree card opens the GitHub item', async () => {
  const { app, posts } = await githubApp(githubWorktree, [sessionAt('s1', githubWorktree)])
  const button = { dataset: { action: 'github' } }
  const target = { closest: (selector) => (selector === 'button[data-action]' ? button : null) }

  app.elements.get('worktree-card').dispatch('click', { target, metaKey: true })
  app.window.dispatch('hashchange')
  await settle()

  assert.equal(app.context.location.hash, githubHashOf(githubWorktree))
  assert.deepEqual(barLinks(app).map(({ text }) => text), ['GitHub', 's1 build implement'])
  assert.deepEqual(posts, [])
})

test('the GitHub item hides outside the app and on unlisted paths', async () => {
  const gone = '/a/gone'
  const sessions = [sessionAt('s1', githubWorktree), sessionAt('s2', gone)]

  const { app: browser } = await worktreeApp(githubWorktree, sessions, () => response(JSON.stringify(githubRepos)))
  assert.equal(menu(browser, 'go-github-item'), false)
  assert.deepEqual(barLinks(browser).map(({ text }) => text), ['s1 build implement'])

  const { app } = await githubApp(githubWorktree, sessions)
  navigate(app, '#/o/r/main/s2')
  await settle()
  assert.equal(menu(app, 'go-github-item'), false)
  assert.deepEqual(barLinks(app).map(({ text }) => text), ['s2 build implement'])
  assert.equal(app.run(`hasGithubItem(${JSON.stringify(gone)})`), false)
})

test('the GitHub route shows the worktree page with the GitHub item current and parks the terminal', async () => {
  const { app } = await githubApp(githubWorktree)
  clickTab(app, 'add')
  const [tab] = tabsOf(app, githubWorktree)

  navigate(app, githubHashOf(githubWorktree))
  assert.deepEqual(pageIds(app), ['worktree-card', 'worktree-bar', 'github-view'])
  assert.match(app.elements.get('page').innerHTML, /<div class="session-page github-item">/)
  assert.deepEqual(currentBarLinks(app), [githubHashOf(githubWorktree)])
  assert.deepEqual(app.elements.get('term-store').children, [tab.el])
  assert.match(html, /\.session-page\.github-item \{\s*grid-template-columns: minmax\(0, 1fr\);\s*grid-template-rows: auto auto minmax\(0, 1fr\);\s*\}/)

  app.window.dispatch('resize')
  navigate(app, worktreeHashOf(githubWorktree))
  assert.deepEqual(shownTerms(app), [tab.el])
})

test('a standalone worktree keeps its GitHub route in scope', async () => {
  const root = worktreeHashOf(githubWorktree)

  for (const [key, modifiers] of [['l'], ['Escape'], ['[', { metaKey: true }]]) {
    const app = await standaloneApp(root, [], githubRepos)
    app.window.__TAURI__ = { core: { invoke: async () => {} } }

    assert.equal(app.run(`inScope(parseRoute(githubHash(${JSON.stringify(githubWorktree)})))`), true)
    assert.equal(scoped(app, githubHashOf(githubMain)), false)
    assert.equal(scoped(app, githubHashOf('/a/other')), false)

    navigate(app, githubHashOf(githubWorktree))
    assert.equal(app.context.location.hash, githubHashOf(githubWorktree))
    assert.ok(press(app, key, modifiers), `${key} is taken`)
    assert.equal(app.context.location.hash, root)
  }
})

test('a GitHub root allows its worktree page and names its repo and branch', async () => {
  const root = githubHashOf(githubWorktree)
  const { app, titles } = await titledApp(root, [sessionAt('s1', githubWorktree)], githubRepos)

  for (const hash of [root, worktreeHashOf(githubWorktree), '#/o/r/main/s1']) assert.equal(scoped(app, hash), true, hash)
  for (const hash of ['#/', githubHashOf(githubMain), worktreeHashOf(githubMain)]) assert.equal(scoped(app, hash), false, hash)
  assert.deepEqual(titles, ['Jam · r/feature'])
})

test('the bar steps onto the GitHub item once it is open', async () => {
  const { app } = await githubApp(githubWorktree, [sessionAt('s1', githubWorktree)])

  // Runs the Go menu bar item of `direction`, follows the new hash, and returns it.
  const step = async (direction) => {
    await goMenu(app, `go-${direction}-bar`)
    return app.context.location.hash
  }

  assert.equal(await step('previous'), '#/o/r/main/s1')
  await goMenu(app, 'go-github-item')

  assert.equal(await step('next'), '#/o/r/main/s1')
  assert.equal(await step('next'), githubHashOf(githubWorktree))
  assert.deepEqual(currentBarLinks(app), [githubHashOf(githubWorktree)])

  toTerminalItem(app, githubWorktree)
  clickTab(app, 'add')
  assert.deepEqual(currentBarLinks(app), [worktreeHashOf(githubWorktree)])
  assert.equal(await step('previous'), githubHashOf(githubWorktree))
  assert.equal(await step('previous'), '#/o/r/main/s1')
})

test('opening a worktree with a session shows its first session item', async () => {
  const { app } = await githubApp(githubWorktree, [sessionAt('s1', githubWorktree), sessionAt('s2', githubWorktree)])
  assert.equal(app.context.location.hash, '#/o/r/main/s1')

  navigate(app, '#/')
  navigate(app, worktreeHashOf(githubWorktree))
  assert.equal(app.context.location.hash, '#/o/r/main/s1')
  await settle()
  assert.deepEqual(currentBarLinks(app), ['#/o/r/main/s1'])

  toTerminalItem(app, githubWorktree)
  assert.equal(app.context.location.hash, worktreeHashOf(githubWorktree))
})

test('opening a worktree with a session and a terminal tab shows its first session item', async () => {
  const { app } = await githubApp(githubWorktree, [sessionAt('s1', githubWorktree)])
  toTerminalItem(app, githubWorktree)
  clickTab(app, 'add')

  navigate(app, '#/')
  navigate(app, worktreeHashOf(githubWorktree))
  assert.equal(app.context.location.hash, '#/o/r/main/s1')
})

test('opening a worktree with no session and no terminal tab shows an empty page', async () => {
  const { app } = await githubApp(githubWorktree)

  navigate(app, '#/')
  navigate(app, worktreeHashOf(githubWorktree))
  assert.equal(app.context.location.hash, worktreeHashOf(githubWorktree))
  assert.deepEqual(barLinks(app), [])
  assert.deepEqual(tabNames(app), [])
  assert.deepEqual(shownTerms(app), [])
})

test('opening a standalone worktree window shows its first session item', async () => {
  const root = worktreeHashOf(worktreePath)
  const app = await standaloneApp(root, [worktreeSession])

  assert.equal(app.context.location.hash, '#/o/r/main/s1')
  assert.equal(app.run('isRoot(parseRoute(location.hash))'), false)
  assert.equal(scoped(app, '#/o/r/main/s1'), true)
})

test('opening a worktree with a terminal tab shows its Terminal item', async () => {
  const { app } = await githubApp(githubWorktree)
  clickTab(app, 'add')

  navigate(app, '#/')
  navigate(app, worktreeHashOf(githubWorktree))
  assert.equal(app.context.location.hash, worktreeHashOf(githubWorktree))
  assert.deepEqual(currentBarLinks(app), [worktreeHashOf(githubWorktree)])
})

test('opening a worktree with a program shows its Terminal item, even with a session', async () => {
  const { app } = await githubApp(githubWorktree, [sessionAt('s1', githubWorktree)])
  navigate(app, '#/')

  app.run(`openWorktree(${JSON.stringify(githubWorktree)}, 'lazygit')`)
  app.window.dispatch('hashchange')
  assert.equal(app.context.location.hash, worktreeHashOf(githubWorktree))
  assert.deepEqual(tabsOf(app, githubWorktree).map((tab) => tab.program), ['lazygit'])
  assert.deepEqual(currentBarLinks(app), [worktreeHashOf(githubWorktree)])

  navigate(app, '#/')
  app.run(`startReview(${JSON.stringify(githubWorktree)})`)
  app.window.dispatch('hashchange')
  assert.equal(app.context.location.hash, worktreeHashOf(githubWorktree))
})

test('a row of the Terminals pop-up tab opens the Terminal item, and a row of the Worktrees tab the first session', async () => {
  const { app } = await worktreeApp(worktreePath, [sessionAt('s1', worktreePath)], () => response(JSON.stringify(linkedRepos)))
  toTerminalItem(app)
  clickTab(app, 'add')
  navigate(app, '#/')

  press(app, 't', shift)
  assert.ok(press(app, 'Enter'))
  app.window.dispatch('hashchange')
  assert.equal(app.context.location.hash, worktreeHashOf(worktreePath))

  navigate(app, '#/')
  press(app, 'w', shift)
  assert.ok(press(app, 'Enter'))
  app.window.dispatch('hashchange')
  assert.equal(app.context.location.hash, '#/o/r/main/s1')
})

const githubPr = 'https://github.com/o/r/pull/7'

// The bounds of the GitHub placeholder in the dashboards of `githubViewApp`.
const githubBounds = { x: 0, y: 96, width: 1200, height: 640 }

// Returns the `api/github` reply that carries `url` or `error`.
const githubReply = (url, error = null) => response(JSON.stringify({ url, error }))

// Returns the `github_view_show` call of `url` for `githubWorktree` at `bounds` and `zoom`, in a viewport that ends at the bottom of `bounds`.
const githubShow = (url, bounds = githubBounds, zoom = 1) => ['github_view_show', { view: 'worktree', path: githubWorktree, url, ...bounds, viewportHeight: bounds.y + bounds.height, zoom }]

const githubPlaceholder = (app) => app.elements.get('github-view').textContent

// Returns a dashboard in the app on `hash` after one poll, the `[command, args]` of each invoke, and the pending `api/github` fetches as `{ url, answer }`.
// Each invoke settles as `invokeReply(command)` does, and `api/repos` lists `repos`.
async function githubViewApp(invokeReply = async () => {}, repos = githubRepos, hash = '#/') {
  const invoked = []
  const fetches = []
  const invoke = (command, args) => {
    invoked.push(args === undefined ? [command] : [command, plain(args)])
    return invokeReply(command)
  }

  const app = dashboard({
    pageTop: githubBounds.y,
    pageHeight: githubBounds.height,
    tauri: { core: { invoke } },
    fetcher: (url) => {
      if (url === 'api/repos') return response(JSON.stringify(repos))
      if (url === 'api/sessions') return sessionsReply([])
      if (url.startsWith('api/github?')) return new Promise((answer) => fetches.push({ url, answer }))
      return response('', false, { status: 404 })
    },
  })
  app.context.location.hash = hash
  await app.run('poll()')
  return { app, invoked, fetches }
}

// Returns the dashboard of `githubViewApp(invokeReply, repos)` on the GitHub item of `githubWorktree` once its URL fetch answers `url`.
async function shownGithubApp(url = githubPr, invokeReply = undefined, repos = undefined) {
  const opened = await githubViewApp(invokeReply, repos)
  navigate(opened.app, githubHashOf(githubWorktree))
  opened.fetches[0].answer(githubReply(url))
  await settle()
  return opened
}

test('entering the GitHub route shows the view', async () => {
  const { app, invoked, fetches } = await githubViewApp()

  navigate(app, githubHashOf(githubWorktree))
  assert.deepEqual(fetches.map(({ url }) => url), ['api/github?path=%2Fa%2Ffeature%20x%2By'])
  assert.equal(githubPlaceholder(app), 'loading…')
  assert.deepEqual(invoked, [])

  fetches[0].answer(githubReply(githubPr))
  await settle()
  assert.deepEqual(invoked, [githubShow(githubPr)])
  assert.equal(githubPlaceholder(app), '')
})

test('a failed fetch shows the error', async () => {
  const { app, invoked, fetches } = await githubViewApp()

  navigate(app, githubHashOf(githubWorktree))
  fetches[0].answer(githubReply(null, 'gh: not logged in'))
  await settle()

  assert.equal(githubPlaceholder(app), 'gh: not logged in')
  assert.deepEqual(invoked, [])
})

test('leaving the route hides the view', async () => {
  const { app, invoked } = await shownGithubApp()

  navigate(app, '#/')
  await settle()
  assert.deepEqual(invoked, [githubShow(githubPr), ['github_view_hide', { view: 'worktree' }]])

  await app.run('poll()')
  await settle()
  assert.deepEqual(invoked, [githubShow(githubPr), ['github_view_hide', { view: 'worktree' }]])
})

test('leaving the route hides the view only once the pending show settles', async () => {
  let finishShow
  const invokeReply = async (command) => {
    if (command === 'github_view_show') await new Promise((resolve) => (finishShow = resolve))
  }
  const { app, invoked } = await shownGithubApp(githubPr, invokeReply)

  navigate(app, '#/')
  await settle()
  assert.deepEqual(invoked, [githubShow(githubPr)])

  finishShow()
  await settle()
  assert.deepEqual(invoked, [githubShow(githubPr), ['github_view_hide', { view: 'worktree' }]])
})

test('a worktree gone from the repos hides the view', async () => {
  const repos = { ...githubRepos, repos: [{ ...githubRepos.repos[0] }] }
  const { app, invoked } = await shownGithubApp(githubPr, undefined, repos)

  repos.repos[0].worktrees = []
  await app.run('poll()')
  await settle()
  assert.equal(app.context.location.hash, githubHashOf(githubWorktree))
  assert.deepEqual(invoked, [githubShow(githubPr), ['github_view_hide', { view: 'worktree' }]])
})

test('pop-ups hide and restore the view', async () => {
  const { app, invoked } = await shownGithubApp()
  const popUps = [
    [() => menu(app, 'go-branches'), () => press(app, 'Escape')],
    [() => press(app, '?', { shiftKey: true }), () => press(app, '?', { shiftKey: true })],
    [() => app.run('tell("Done.")'), () => closeModal(app, 'ok')],
  ]

  for (const [open, close] of popUps) {
    invoked.length = 0
    open()
    await settle()
    assert.deepEqual(invoked, [['github_view_hide', { view: 'worktree' }]])

    close()
    await settle()
    assert.deepEqual(invoked, [['github_view_hide', { view: 'worktree' }], githubShow(githubPr)])
  }
})

test('a late fetch does not show the view under a pop-up', async () => {
  const { app, invoked, fetches } = await githubViewApp()

  navigate(app, githubHashOf(githubWorktree))
  menu(app, 'go-branches')
  assert.equal(jumpDialog(app).open, true)
  fetches[0].answer(githubReply(githubPr))
  await settle()
  assert.deepEqual(invoked, [])

  assert.ok(press(app, 'Escape'))
  await settle()
  assert.deepEqual(invoked, [githubShow(githubPr)])
})

test('the GitHub item of another worktree hides the view while it loads or fails', async () => {
  const other = { path: '/a/other', branch: 'other', head: null }
  const repos = { ...githubRepos, repos: [{ ...githubRepos.repos[0], worktrees: [...githubRepos.repos[0].worktrees, other] }] }
  const { app, invoked, fetches } = await shownGithubApp(githubPr, undefined, repos)

  navigate(app, githubHashOf(other.path))
  await settle()
  assert.deepEqual(fetches.map(({ url }) => url), ['api/github?path=%2Fa%2Ffeature%20x%2By', 'api/github?path=%2Fa%2Fother'])
  assert.equal(githubPlaceholder(app), 'loading…')
  assert.deepEqual(invoked, [githubShow(githubPr), ['github_view_hide', { view: 'worktree' }]])

  fetches[1].answer(githubReply(null, 'gh: not logged in'))
  await settle()
  assert.equal(githubPlaceholder(app), 'gh: not logged in')
  assert.deepEqual(invoked, [githubShow(githubPr), ['github_view_hide', { view: 'worktree' }]])
})

test('a show error shows in the placeholder', async () => {
  const error = 'Cannot read githubSignInHosts from /home/me/.jam-factory/config.json: bad entry *okta.com'
  const invokeReply = async (command) => {
    if (command === 'github_view_show') throw error
  }
  const { app, invoked } = await shownGithubApp(githubPr, invokeReply)

  assert.equal(githubPlaceholder(app), error)
  assert.deepEqual(invoked, [githubShow(githubPr), ['github_view_hide', { view: 'worktree' }]])

  await app.run('poll()')
  await settle()
  assert.equal(invoked.length, 2)
})

test('the URL is fetched once per path', async () => {
  const { app, invoked, fetches } = await shownGithubApp()

  navigate(app, worktreeHashOf(githubWorktree))
  navigate(app, githubHashOf(githubWorktree))
  await settle()

  assert.equal(fetches.length, 1)
  assert.deepEqual(invoked, [githubShow(githubPr), ['github_view_hide', { view: 'worktree' }], githubShow(githubPr)])
})

test('the view follows its placeholder on resize and font-size change', async () => {
  const { app, invoked } = await shownGithubApp()

  app.window.dispatch('resize')
  await app.run('poll()')
  await settle()
  assert.deepEqual(invoked, [githubShow(githubPr)])

  app.geometry.pageHeight = 500
  app.window.dispatch('resize')
  await settle()
  assert.deepEqual(invoked.at(-1), githubShow(githubPr, { ...githubBounds, height: 500 }))

  app.geometry.pageTop = 120
  app.elements.get('font-down').dispatch('click')
  await settle()
  assert.deepEqual(invoked.at(-1), githubShow(githubPr, { ...githubBounds, y: 120, height: 500 }))
  assert.equal(invoked.length, 3)
})

test('a text size step on the GitHub item zooms the view and stores the zoom', async () => {
  const { app, invoked } = await shownGithubApp()

  app.run('stepTextSize(1)')
  await settle()
  assert.deepEqual(invoked, [githubShow(githubPr), githubShow(githubPr, githubBounds, 1.1)])
  assert.equal(app.run('fontSize'), 18)
  assert.equal(app.run("localStorage.getItem('jam-board-github-zoom')"), '1.1')
})

test('the zoom keys step the board font on the home page in the app', async () => {
  const { app, invoked } = await githubViewApp(undefined, undefined, '#/')

  app.run('stepTextSize(1)')
  await settle()
  assert.equal(app.run('fontSize'), 19)
  assert.deepEqual(invoked, [])
})

test('the zoom keys step the board font on the browser home page', () => {
  const app = dashboard({ hash: '#/' })

  assert.ok(press(app, '=', { metaKey: true }))
  assert.equal(app.run('fontSize'), 19)
})

test('the shortcuts dialog has no Repos, Sessions or Terminals section', () => {
  const app = dashboard()

  assert.deepEqual(plain(app.run('SHORTCUTS.filter((section) => ["Repos", "Sessions", "Terminals"].includes(section.title))')), [])
})

const barMain = '/s/acme/bar/main'
const barFeature = '/s/acme/bar/feature'

// The repos of the GitHub pop-up: `acme/bar` on GitHub as `acme/acme-bar` with the worktree `barFeature`, `o/r` under its local name, and a checkout with an error.
const popupRepos = {
  error: null,
  repos: [
    { org: 'acme', repo: 'bar', path: barMain, branch: 'main', github: 'acme/acme-bar', error: null, worktrees: [{ path: barFeature, branch: 'feature', head: null }] },
    { org: 'o', repo: 'r', path: orMain, branch: 'main', github: 'o/r', error: null, worktrees: [] },
    { org: 'x', repo: 'broken', path: '/s/x/broken', branch: null, github: 'other/repo', error: 'not a git checkout', worktrees: [] },
  ],
}

const barPr = 'https://github.com/acme/acme-bar/pull/12'
const barIssue = 'https://github.com/acme/acme-bar/issues/45'
const barRepoUrl = 'https://github.com/acme/acme-bar'

// The `github_view_show` call of the GitHub item of `barFeature` in the dashboards of `githubPopupApp`.
const barShow = ['github_view_show', { view: 'worktree', path: barFeature, url: barRepoUrl, ...githubBounds, viewportHeight: githubBounds.y + githubBounds.height, zoom: 1 }]

const barHide = ['github_view_hide', { view: 'worktree' }]

const githubPopupDialog = (app) => app.elements.get('github-popup')
const githubPopupText = (app) => textOf(app.elements.get('github-popup-list').innerHTML)

// Types `text` into the field of the GitHub pop-up.
function typeGithub(app, text) {
  const field = app.elements.get('github-popup-input')
  field.value = text
  field.dispatch('input')
}

// Returns a dashboard in the app on `hash` after one poll of `popupRepos`, the `[command, args]` of each invoke, and the URL of each post.
// It answers `api/github` with `barRepoUrl`, and `reply(url)` answers each other fetch but `api/repos` and `api/sessions`.
async function githubPopupApp(reply = () => response('', false, { status: 404 }), hash = githubHashOf(barFeature)) {
  const invoked = []
  const posts = []
  const invoke = async (command, args) => {
    invoked.push(args === undefined ? [command] : [command, plain(args)])
  }

  const app = dashboard({
    pageTop: githubBounds.y,
    pageHeight: githubBounds.height,
    tauri: { core: { invoke } },
    fetcher: (url, options = {}) => {
      if (options.method === 'POST') posts.push(url)
      if (url === 'api/repos') return response(JSON.stringify(popupRepos))
      if (url === 'api/sessions') return sessionsReply([])
      if (url.startsWith('api/github?')) return githubReply(barRepoUrl)
      return reply(url)
    },
  })
  app.context.location.hash = hash
  await app.run('poll()')
  await settle()
  return { app, invoked, posts }
}

test('github page actions parse PR and issue URLs', async () => {
  const app = await reposApp(popupRepos)
  const action = (url) => plain(app.run(`githubPageAction(${JSON.stringify(url)})`))

  assert.deepEqual(action('https://github.com/acme/acme-bar/pull/12/files'), { kind: 'pr', number: 12, path: barMain })
  assert.deepEqual(action('https://github.com/Acme/acme-bar/issues/45#issuecomment-1'), { kind: 'issue', number: 45, path: barMain })
  assert.deepEqual(action('https://github.com/acme/acme-bar/pull/7?w=1'), { kind: 'pr', number: 7, path: barMain })

  // `other/repo` names only the checkout with an error.
  const none = [
    'https://github.com/other/repo/pull/1',
    'https://github.com/acme/acme-bar',
    'https://github.com/acme/acme-bar/pulls',
    'https://github.com/acme/acme-bar/pull/12x',
    'https://github.com/pulls',
    'https://gist.github.com/acme/acme-bar/pull/1',
    'http://github.com/acme/acme-bar/pull/1',
    null,
  ]
  for (const url of none) assert.equal(action(url), null, url)
})

test('github rows list the action then the repos', async () => {
  const app = await reposApp(popupRepos)
  const rows = (url) => plain(app.run(`githubRows(${JSON.stringify(url)})`))

  assert.deepEqual(rows(barPr), [
    { id: 'action', kind: 'action', label: 'Check out PR #12', detail: '', path: barMain, github: 'acme/acme-bar' },
    { id: barMain, kind: 'repo', label: 'acme/bar', detail: 'acme/acme-bar', path: barMain, github: 'acme/acme-bar' },
    { id: orMain, kind: 'repo', label: 'o/r', detail: '', path: orMain, github: 'o/r' },
  ])
  assert.deepEqual(rows(barIssue).map((row) => row.label), ['Start work on issue #45', 'acme/bar', 'o/r'])
  assert.deepEqual(rows(null).map((row) => row.label), ['acme/bar', 'o/r'])
})

test('the github popup filters on local and github names', async () => {
  const { app } = await githubPopupApp()

  menu(app, 'go-github')
  assert.equal(githubPopupDialog(app).open, true)
  assert.equal(app.elements.get('github-popup-input').focused, true)
  assert.equal(githubPopupText(app), 'acme/bar acme/acme-bar o/r')

  for (const filter of ['acme-ba', 'acme/ba', 'acme bar']) {
    typeGithub(app, filter)
    assert.equal(githubPopupText(app), 'acme/bar acme/acme-bar', filter)
  }

  typeGithub(app, 'nothing')
  assert.equal(githubPopupText(app), 'No match.')
  assert.equal(press(app, 'Enter'), false)
  assert.equal(githubPopupDialog(app).open, true)

  press(app, 'Escape')
  app.run(`openGithubPopup(${JSON.stringify(barPr)})`)
  typeGithub(app, 'check')
  assert.equal(githubPopupText(app), 'Check out PR #12')
  typeGithub(app, 'acme/bar')
  assert.equal(githubPopupText(app), 'Check out PR #12 acme/bar acme/acme-bar')
})

test('the github popup opens only over a github view and above no other pop-up', async () => {
  const { app, invoked } = await githubPopupApp()

  menu(app, 'go-github')
  assert.equal(githubPopupDialog(app).open, true)
  await settle()
  assert.deepEqual(invoked.at(-1), barHide)
  menu(app, 'go-branches')
  assert.equal(app.run('jump'), null)

  menu(app, 'go-github')
  assert.equal(githubPopupDialog(app).open, false)
  assert.equal(app.run('githubPopup'), null)
  await settle()
  assert.deepEqual(invoked.at(-1), barShow)

  menu(app, 'go-github')
  assert.ok(press(app, 'g', shift), 'Shift+Cmd+G still closes the pop-up')
  assert.equal(app.run('githubPopup'), null)

  menu(app, 'go-github')
  githubPopupDialog(app).close()
  assert.equal(app.run('githubPopup'), null, 'a native Esc clears the pop-up')

  menu(app, 'go-branches')
  menu(app, 'go-github')
  assert.notEqual(githubPopupDialog(app).open, true)
  press(app, 'Escape')

  app.elements.get('modal').open = true
  menu(app, 'go-github')
  assert.notEqual(githubPopupDialog(app).open, true)
  app.elements.get('modal').open = false

  press(app, '?', { shiftKey: true })
  menu(app, 'go-github')
  assert.notEqual(githubPopupDialog(app).open, true)
  press(app, '?', { shiftKey: true })

  navigate(app, '#/')
  menu(app, 'go-github')
  assert.notEqual(githubPopupDialog(app).open, true)

  const browser = await reposApp(popupRepos, [], '#/')
  assert.equal(press(browser, 'g', shift), false)
  assert.notEqual(githubPopupDialog(browser).open, true)
})

test('enter on a repo row navigates the github view', async () => {
  const { app, invoked } = await githubPopupApp()

  menu(app, 'go-github')
  typeGithub(app, 'acme/ba')
  assert.ok(press(app, 'Enter'))
  await settle()

  assert.equal(githubPopupDialog(app).open, false)
  assert.equal(app.run('githubPopup'), null)
  assert.deepEqual(invoked.slice(-2), [barShow, ['github_view_navigate', { view: 'worktree', url: barRepoUrl }]])

  menu(app, 'go-github')
  assert.ok(press(app, 'ArrowDown'))
  assert.ok(press(app, 'Enter'))
  await settle()
  assert.deepEqual(invoked.at(-1), ['github_view_navigate', { view: 'worktree', url: 'https://github.com/o/r' }])

  const { app: worktree, invoked: shown } = await shownGithubApp()
  worktree.run('openGithubPopup(null)')
  assert.equal(githubPopupText(worktree), 'a/r')
  assert.ok(press(worktree, 'Enter'))
  await settle()
  assert.deepEqual(shown.at(-1), ['github_view_navigate', { view: 'worktree', url: 'https://github.com/a/r' }])
})

test('start work on an issue suggests the slug and opens the worktree', async () => {
  const folder = '/s/acme/bar/add_x_45'
  const reply = (url) => {
    if (url.startsWith('api/issues/view?')) return response(JSON.stringify({ number: 45, title: 'Add X', url: barIssue, slug: 'add_x_45' }))
    if (url.startsWith('api/worktrees?')) return response(JSON.stringify({ path: folder }))
    return response('', false, { status: 404 })
  }
  const { app, invoked, posts } = await githubPopupApp(reply)

  app.run(`openGithubPopup(${JSON.stringify(`${barIssue}#issuecomment-1`)})`)
  assert.equal(githubPopupText(app), 'Start work on issue #45 acme/bar acme/acme-bar o/r')
  assert.ok(press(app, 'Enter'))
  await settle()

  assert.ok(app.calls.includes('api/issues/view?path=%2Fs%2Facme%2Fbar%2Fmain&number=45'))
  assert.equal(app.elements.get('modal').open, true)
  assert.equal(app.elements.get('modal-text').textContent, 'Name of the worktree for issue #45')
  assert.equal(app.elements.get('modal-input').value, 'add_x_45')
  assert.equal(app.elements.get('modal-input').focused, true)
  assert.equal(app.elements.get('modal-input').selected, true)
  assert.deepEqual(posts, [])

  const loads = app.calls.filter((url) => url === 'api/repos').length
  closeModal(app, 'ok')
  await settle()

  assert.deepEqual(posts, ['api/worktrees?path=%2Fs%2Facme%2Fbar%2Fmain&name=add_x_45&issue=45'])
  assert.equal(app.calls.filter((url) => url === 'api/repos').length, loads + 1)
  assert.deepEqual(invoked.at(-1), ['open_window', { hash: worktreeHashOf(folder) }])
  assert.equal(app.run('creatingWorktree'), false)
})

test('a cancelled or failed issue start creates no worktree window', async () => {
  let view = response(JSON.stringify({ number: 45, title: 'Add X', url: barIssue, slug: 'add_x_45' }))
  const reply = (url) => {
    if (url.startsWith('api/issues/view?')) return view
    if (url.startsWith('api/worktrees?')) return response('add_x_45 already exists', false, { status: 409 })
    return response('', false, { status: 404 })
  }
  const { app, invoked, posts } = await githubPopupApp(reply)
  const opened = () => invoked.filter(([command]) => command === 'open_window')

  app.run(`openGithubPopup(${JSON.stringify(barIssue)})`)
  press(app, 'Enter')
  await settle()
  closeModal(app, 'cancel')
  await settle()
  assert.deepEqual(posts, [])
  assert.equal(app.run('creatingWorktree'), false)

  app.run(`openGithubPopup(${JSON.stringify(barIssue)})`)
  press(app, 'Enter')
  await settle()
  closeModal(app, 'ok')
  await settle()
  assert.equal(posts.length, 1)
  assert.equal(app.elements.get('modal-text').textContent, 'Could not create the worktree add_x_45: add_x_45 already exists')
  closeModal(app, 'ok')

  view = response('gh: issue not found', false)
  app.run(`openGithubPopup(${JSON.stringify(barIssue)})`)
  press(app, 'Enter')
  await settle()
  assert.equal(app.elements.get('modal-text').textContent, 'Could not read issue #45: gh: issue not found')
  assert.equal(posts.length, 1)
  assert.deepEqual(opened(), [])
  assert.equal(app.run('creatingWorktree'), false)
})

test('check out a PR opens its window', async () => {
  const folder = '/s/acme/bar/pr-12'
  const reply = (url) => (url.startsWith('api/prs/checkout?') ? response(JSON.stringify({ path: folder })) : response('', false, { status: 404 }))
  const { app, invoked, posts } = await githubPopupApp(reply)

  app.run(`openGithubPopup(${JSON.stringify(`${barPr}/files`)})`)
  assert.ok(press(app, 'Enter'))
  await settle()

  assert.deepEqual(posts, ['api/prs/checkout?path=%2Fs%2Facme%2Fbar%2Fmain&number=12'])
  assert.deepEqual(invoked.at(-1), ['open_window', { hash: worktreeHashOf(folder) }])
})

test('menu shortcuts open the jump pop-up and the github pop-up', async () => {
  const { app } = await githubPopupApp()

  menu(app, 'go-branches')
  assert.equal(jumpDialog(app).open, true)
  assert.equal(app.run('jump.tab'), 'branches')
  assert.equal(app.elements.get('jump-input').focused, true)
  assert.equal(jumpText(app), 'acme/bar/main o/r/main')

  menu(app, 'go-branches')
  assert.equal(app.run('jump'), null)
  assert.equal(jumpDialog(app).open, false)

  menu(app, 'go-terminals')
  menu(app, 'go-worktrees')
  assert.equal(app.run('jump.tab'), 'worktrees')
  menu(app, 'go-github', barPr)
  assert.equal(app.run('githubPopup'), null)
  assert.equal(jumpDialog(app).open, true)
  press(app, 'Escape')

  menu(app, 'go-github', `${barPr}/files`)
  assert.equal(githubPopupDialog(app).open, true)
  assert.equal(app.elements.get('github-popup-input').focused, true)
  assert.equal(githubPopupText(app), 'Check out PR #12 acme/bar acme/acme-bar o/r')

  menu(app, 'go-branches')
  assert.equal(app.run('jump'), null)
  assert.equal(githubPopupDialog(app).open, true)

  menu(app, 'go-github', null)
  assert.equal(githubPopupDialog(app).open, false)
  assert.equal(app.run('githubPopup'), null)
})

test('menu shortcuts respect open overlays', async () => {
  const { app } = await githubPopupApp()

  // Runs the pop-up items of the Go menu and checks that neither pop-up opened under `overlay`.
  const opensNothing = (overlay) => {
    for (const id of ['go-branches', 'go-github']) menu(app, id, barPr)
    assert.equal(app.run('jump'), null, overlay)
    assert.equal(app.run('githubPopup'), null, overlay)
    assert.notEqual(jumpDialog(app).open, true, overlay)
    assert.notEqual(githubPopupDialog(app).open, true, overlay)
  }

  app.run('tell("Done.")')
  opensNothing('the modal')
  closeModal(app, 'ok')

  press(app, '?', { shiftKey: true })
  opensNothing('the shortcuts dialog')
  press(app, '?', { shiftKey: true })

  menu(app, 'go-branches')
  app.run('tell("Done.")')
  menu(app, 'go-branches')
  menu(app, 'go-worktrees')
  assert.equal(app.run('jump.tab'), 'branches')
  assert.equal(jumpDialog(app).open, true)
  closeModal(app, 'ok')
  menu(app, 'go-branches')

  menu(app, 'go-github', barPr)
  app.run('tell("Done.")')
  menu(app, 'go-github', barPr)
  assert.equal(githubPopupDialog(app).open, true)
})

test('menu bar steps do nothing under an overlay or in the editor', async () => {
  const { app } = await githubApp(githubWorktree, [sessionAt('s1', githubWorktree), sessionAt('s2', githubWorktree)])
  const start = app.context.location.hash

  app.run('tell("Done.")')
  menu(app, 'go-next-bar')
  closeModal(app, 'ok')

  press(app, '?', { shiftKey: true })
  menu(app, 'go-next-bar')
  press(app, '?', { shiftKey: true })

  menu(app, 'go-branches')
  menu(app, 'go-previous-bar')
  press(app, 'Escape')
  assert.equal(app.context.location.hash, start)

  app.run('editing = {}')
  app.context.document.activeElement = { closest: (selector) => (selector === '#view' ? {} : null) }
  menu(app, 'go-next-bar')
  assert.equal(app.context.location.hash, start)

  app.run('editing = null')
  menu(app, 'go-next-bar')
  assert.notEqual(app.context.location.hash, start)
})

test('menu shortcuts answer whether the page acted', async () => {
  const { app: home } = await githubPopupApp(undefined, '#/')
  assert.equal(menu(home, 'go-next-bar'), false)
  assert.equal(menu(home, 'go-previous-bar'), false)
  assert.equal(menu(home, 'go-github', barPr), false)

  const { app } = await githubPopupApp()
  assert.equal(menu(app, 'go-unknown'), false)

  assert.equal(menu(app, 'go-branches'), true)
  assert.equal(menu(app, 'go-github', barPr), false)
  assert.equal(menu(app, 'go-branches'), true)
  assert.equal(jumpDialog(app).open, false)

  assert.equal(menu(app, 'go-github', barPr), true)
  assert.equal(menu(app, 'go-branches'), false)
  assert.equal(menu(app, 'go-github', barPr), true)
  assert.equal(githubPopupDialog(app).open, false)

  app.run('tell("Done.")')
  assert.equal(menu(app, 'go-branches'), false)
  closeModal(app, 'ok')

  const { app: page, invoked } = await shownGithubApp()
  const hash = page.context.location.hash
  const calls = invoked.length

  assert.equal(menu(page, 'go-board'), false)
  assert.equal(page.context.location.hash, hash)
  assert.equal(invoked.length, calls)

  assert.equal(menu(page, 'go-next-bar'), true)
  assert.equal(page.context.location.hash, hash)

  assert.equal(menu(page, 'go-detach'), true)
})

test('inside tauri the keys are left to the menu', async () => {
  const { app } = await githubPopupApp()

  for (const key of ['b', 'w', 't', 'g']) assert.equal(press(app, key, shift), false, key)
  assert.equal(app.run('jump'), null)
  assert.equal(app.run('githubPopup'), null)
  assert.notEqual(jumpDialog(app).open, true)
  assert.notEqual(githubPopupDialog(app).open, true)

  const { app: page } = await githubApp(githubWorktree, [sessionAt('s1', githubWorktree)])
  const hash = page.context.location.hash
  assert.equal(pressBar(page, 'next'), false)
  for (const key of ['n', 't', 'g', 's']) assert.equal(press(page, key, cmd), false, key)
  assert.equal(page.context.location.hash, hash)

  const browser = await reposApp(popupRepos, [], '#/')
  assert.ok(press(browser, 'b', shift))
  assert.equal(jumpDialog(browser).open, true)
})

test('the bar item menu shortcuts go to the GitHub, session and Terminal items', async () => {
  const { app, sockets } = await githubApp(githubWorktree, [sessionAt('s1', githubWorktree)])
  navigate(app, '#/o/r/main/s1')
  await settle()

  assert.equal(menu(app, 'go-github-item'), true)
  assert.equal(app.context.location.hash, githubHashOf(githubWorktree))
  app.window.dispatch('hashchange')
  await settle()

  assert.equal(menu(app, 'go-session-item'), true)
  assert.equal(app.context.location.hash, '#/o/r/main/s1')
  app.window.dispatch('hashchange')
  await settle()

  assert.equal(menu(app, 'go-terminal-item'), true)
  assert.equal(app.context.location.hash, worktreeHashOf(githubWorktree))
  assert.equal(sockets.length, 1)

  assert.equal(menu(app, 'go-terminal-item'), true)
  assert.equal(sockets.length, 2)

  app.elements.get('modal').open = true
  assert.equal(menu(app, 'go-github-item'), false)
})
