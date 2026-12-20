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

function dashboard({ script = source, pageWidth = 1200, pageLeft = 0, pageTop = 0, pageHeight = 800, splitterWidth = 6, fetcher, storage = new Map(), hash = '' } = {}) {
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

  for (const id of ['board-header', 'page', 'board-footer', 'version', 'status','problems', 'font-down', 'font-up', 'font-value', 'modal', 'modal-text', 'modal-cancel', 'modal-ok', 'shortcuts', 'shortcuts-list']) element(id)
  for (const dialog of [elements.get('modal'), elements.get('shortcuts')]) {
    dialog.showModal = () => { dialog.open = true }
    dialog.close = (value = '') => {
      dialog.returnValue = value
      dialog.open = false
      dialog.dispatch('close')
    }
  }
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
  const window = Object.assign(new Target(), {
    opened: [],
    open(...args) { this.opened.push(args) },
  })
  Object.defineProperty(window, 'innerHeight', { get: () => geometry.pageTop + geometry.pageHeight })
  const context = vm.createContext({
    document,
    window,
    location: { hash, get href() { return `http://127.0.0.1:8731/dashboard.html${this.hash}` }, replace(url) { this.hash = url } },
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

  assert.match(header, /<h1><a href="#\/">Jam Board<\/a><\/h1>/)
  assert.doesNotMatch(header, /class="tabs?"|#\/sessions|#\/terminals|id="alert"/)
})

test('open posts to the api route with the org', async () => {
  const posts = []
  const app = dashboard({
    hash: prsHashOf(fooMain),
    fetcher: (url, options) => {
      if (options?.method === 'POST') posts.push(url)
      return url === 'api/sessions' ? sessionsReply([]) : response('')
    },
  })
  app.context.session = { ...session, org: 'my org', repo: 'a b%c', id: 's1' }

  await app.run('openCitation(session, "spec.md", undefined, "zed")')
  await new Promise(setImmediate)
  assert.deepEqual(posts, ['api/open/zed/my%20org/a%20b%25c/main/s1?file=spec.md'])

  const failing = dashboard({ fetcher: () => response('zed is missing', false) })
  failing.context.messages = []
  failing.context.session = app.context.session
  failing.run('tell = async (message) => { messages.push(message) }')
  await failing.run('openCitation(session, "spec.md", undefined, "zed")')
  assert.deepEqual(failing.context.messages, ['Could not open spec.md in Zed: zed is missing'])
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
  assert.equal(press(app, 'l'), false)
  assert.equal(app.context.location.hash, '#/')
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

test('? in a text field or an open dialog opens no shortcuts', () => {
  const app = dashboard()
  app.context.location.hash = '#/'
  const field = { closest: (selector) => (selector.includes('input') ? {} : null) }

  assert.equal(press(app, '?', { shiftKey: true }, field), false)

  app.elements.get('modal').open = true
  assert.equal(press(app, '?', { shiftKey: true }), false)
  assert.notEqual(shortcutsDialog(app).open, true)
})

test('the shortcuts dialog lists every page key', () => {
  const app = dashboard()
  const sections = plain(app.run('SHORTCUTS'))
  const keysOf = (title) => sections.find((section) => section.title === title).rows.flatMap((row) => row.keys)
  const { github, submit } = plain(app.run('({ github: GITHUB_KEY, submit: SUBMIT_KEY })'))

  const expected = [
    ['Worktree page', [github, '⌘S']],
    ['Session item', [github, submit, 'w']],
    ['PRs page', [github, 'Enter', '/']],
    ['PR page', [github]],
  ]
  for (const [title, keys] of expected) {
    for (const key of keys) assert.ok(keysOf(title).includes(key), `${title} lists ${key}`)
  }
})

test('the shortcuts dialog lists no removed key', () => {
  const app = dashboard()
  const keys = plain(app.run('SHORTCUTS')).flatMap((section) => section.rows.flatMap((row) => row.keys))

  for (const key of ['a', 'g', 'e', 'i', 't', 'r', 'u', 'c', 'b', 'd', 'x', '⌘T', '⌘G', '⌘N', '⌘0', '⇧⌘G', '⌘Enter']) {
    assert.ok(!keys.includes(key), `the shortcuts list ${key}`)
  }
  assert.ok(!plain(app.run('SHORTCUTS')).some((section) => section.title === 'Standalone window'))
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

test('postedReviewUrl gives the https URL of a 200 reply, or null', () => {
  const app = dashboard()
  const url = 'https://github.com/o/r/pull/42#pullrequestreview-7'
  const posted = (status, body) => app.run(`postedReviewUrl(${status}, ${JSON.stringify(body)})`)

  assert.equal(posted(200, JSON.stringify({ url, posted: '2026-12-05T18:02:11Z' })), url)
  assert.equal(posted(200, JSON.stringify({ url: 'http://github.com/o/r/pull/42' })), null)
  assert.equal(posted(200, JSON.stringify({ url: 'javascript:alert(1)' })), null)
  assert.equal(posted(200, JSON.stringify({ url: 42 })), null)
  assert.equal(posted(200, JSON.stringify({})), null)
  assert.equal(posted(200, 'null'), null)
  assert.equal(posted(200, 'not json'), null)
  assert.equal(posted(201, JSON.stringify({ url })), null)
  assert.equal(posted(500, JSON.stringify({ url })), null)
})

// Makes `window.open` of `app` return a tab that records its location and whether it closed.
function blankTab(app) {
  const tab = { opener: app.window, location: null, closed: false, close() { this.closed = true } }
  app.window.open = function (...args) {
    this.opened.push(args)
    return tab
  }
  return tab
}

test('Submit opens a tab on confirm and points it at the posted review', async () => {
  const { app } = await submitApp()
  const tab = blankTab(app)

  clickSubmit(app)
  closeModal(app, 'cancel')
  await settle()
  assert.deepEqual(app.window.opened, [])

  clickSubmit(app)
  closeModal(app, 'ok')
  await settle()
  assert.deepEqual(plain(app.window.opened), [['', '_blank']])
  assert.equal(tab.opener, null)
  assert.equal(tab.location, 'https://github.com/o/r/pull/42#pullrequestreview-7')
  assert.equal(tab.closed, false)
  assert.deepEqual(app.context.messages, [])
})

test('Submit closes the tab when the post fails or names no https URL', async () => {
  const posted = 'Posted https://github.com/o/r/pull/42#pullrequestreview-7, but could not write submitted.md: disk full'
  const cases = [
    [() => response('Round 1 was already posted', false, { status: 409 }), ["Could not post round 1's comment: Round 1 was already posted"]],
    [() => response(posted, false, { status: 500 }), [posted]],
    [() => response(JSON.stringify({ url: 'http://github.com/o/r/pull/42' })), []],
    [() => response('not json'), []],
  ]

  for (const [reply, messages] of cases) {
    const { app, posts } = await submitApp({ reply })
    const tab = blankTab(app)

    clickSubmit(app)
    closeModal(app, 'ok')
    await settle()
    assert.deepEqual(posts, [submitUrl])
    assert.equal(tab.closed, true)
    assert.equal(tab.location, null)
    assert.deepEqual(app.context.messages, messages)
  }
})

test('a blocked tab leaves Submit posting as before', async () => {
  const { app, posts } = await submitApp()
  app.window.open = function (...args) {
    this.opened.push(args)
    return null
  }

  clickSubmit(app)
  closeModal(app, 'ok')
  await settle()
  assert.deepEqual(plain(app.window.opened), [['', '_blank']])
  assert.deepEqual(posts, [submitUrl])
  assert.deepEqual(app.context.messages, [])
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

// Returns a dashboard on the worktree page of `path` after one poll of an api that lists `sessions`, answers `api/repos` with `reposReply()`
// and each post with `postReply()`, and the URLs it posts.
async function worktreeApp(
  path = worktreePath,
  sessions = [],
  reposReply = () => response(JSON.stringify(worktreeRepos)),
  postReply = () => response('', true, { status: 204 }),
) {
  const posts = []
  const app = dashboard({
    fetcher: (url, options) => {
      if (options?.method === 'POST') {
        posts.push(options.body === undefined ? url : `${url} ${options.body}`)
        return postReply()
      }
      if (url === 'api/repos') return reposReply()
      if (url === 'api/sessions') return sessionsReply(sessions.map(sessionEntry))
      return response('', false, { status: 404 })
    },
  })
  app.context.location.hash = worktreeHashOf(path)
  await app.run('poll()')
  return { app, posts }
}

// Goes to `hash` as a click on a link does.
function navigate(app, hash) {
  app.context.location.hash = hash
  app.window.dispatch('hashchange')
}

// The repo of `worktreePath` on GitHub.
const repoUrl = 'https://github.com/o/r'

// Returns the decoded links of the GitHub links in `html`.
const githubLinks = (html) => [...html.matchAll(/<a class="icon" href="([^"]*)" target="_blank" rel="noopener"/g)].map((match) => unescapeHtml(match[1]))

// Returns the items of the bar `id`, each with its decoded link and its text.
const barLinks = (app, id = 'worktree-bar') => [...app.elements.get(id).innerHTML.matchAll(/<a class="bar-item[^"]*" href="([^"]*)"[^>]*>([\s\S]*?)<\/a>/g)]
  .map((match) => ({ href: unescapeHtml(match[1]), text: textOf(match[2]) }))

// Returns the decoded links of the items of the bar `id` that carry `aria-current`.
const currentBarLinks = (app, id = 'worktree-bar') => [...app.elements.get(id).innerHTML.matchAll(/href="([^"]*)" aria-current="page"/g)]
  .map((match) => unescapeHtml(match[1]))

// Returns the element ids in the markup of the shown page.
const pageIds = (app) => [...app.elements.get('page').innerHTML.matchAll(/ id="([^"]+)"/g)].map((match) => match[1])

test('the bar lists the sessions of the worktree', async () => {
  const sessions = [
    sessionAt('s1', worktreePath),
    { ...sessionAt('s2', `${worktreePath}/`), flow: 'review', stage: 'verify' },
    sessionAt('s3', mainPath),
  ]
  const { app } = await worktreeApp(worktreePath, sessions)
  const links = [
    { href: '#/o/r/main/s1', text: 's1 build implement' },
    { href: '#/o/r/main/s2', text: 's2 review verify' },
  ]

  assert.deepEqual(barLinks(app), links)
  assert.deepEqual(currentBarLinks(app), ['#/o/r/main/s1'])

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

test('a worktree page with no session shows the worktree card and a no sessions line', async () => {
  const { app } = await worktreeApp(worktreePath, [sessionAt('s1', mainPath)])

  assert.equal(app.context.location.hash, worktreeHashOf(worktreePath))
  assert.deepEqual(pageIds(app), ['worktree-card', 'worktree-bar'])
  assert.match(app.elements.get('page').innerHTML, /<div class="session-page no-session">/)
  assert.match(app.elements.get('page').innerHTML, /<p class="empty">no sessions<\/p>/)
  assert.equal(textOf(app.elements.get('worktree-card').innerHTML), "o/r o/r/work tree's feature")
  assert.deepEqual(barLinks(app), [])
  assert.match(html, /\.session-page\.no-session \{\s*grid-template-columns: minmax\(0, 1fr\);\s*grid-template-rows: auto auto minmax\(0, 1fr\);\s*\}/)
})

test('a session item shows its strip, timeline and viewer', async () => {
  const { app } = await worktreeApp(worktreePath, [sessionAt('s1', worktreePath)])
  navigate(app, '#/o/r/main/s1')
  await settle()

  assert.deepEqual(pageIds(app), ['worktree-card', 'worktree-bar', 'session-card', 'timeline-pane', 'timeline', 'splitter', 'viewer-head', 'view'])
  assert.match(app.elements.get('page').innerHTML, /<div class="session-page">/)

  const strip = app.elements.get('session-card').innerHTML
  assert.equal(textOf(strip), 'build default implement')
  assert.doesNotMatch(strip, /data-action=/)

  const card = app.elements.get('worktree-card').innerHTML
  assert.equal(textOf(card), "o/r o/r/work tree's feature")
  assert.deepEqual(githubLinks(card), [repoUrl])
  assert.doesNotMatch(card, /data-action=/)

  for (const part of ['session-bar', 'worktree-bar', 'session-strip']) {
    assert.match(html, new RegExp(`\\.${part} \\{[^}]*grid-column: 1 / -1;`), part)
  }
})

test('a session on an unlisted worktree renders the page with the reason', async () => {
  const gone = '/s/o/r/gone'
  const { app } = await worktreeApp(worktreePath, [sessionAt('s1', gone)])
  navigate(app, '#/o/r/main/s1')
  await settle()

  assert.deepEqual(barLinks(app), [{ href: '#/o/r/main/s1', text: 's1 build implement' }])
  assert.equal(textOf(app.elements.get('worktree-card').innerHTML), `${gone} not a configured worktree`)
  assert.ok(pageIds(app).includes('timeline'))

  navigate(app, '#/')
  navigate(app, worktreeHashOf(gone))
  await settle()
  assert.equal(app.context.location.hash, '#/o/r/main/s1')
  assert.deepEqual(currentBarLinks(app), ['#/o/r/main/s1'])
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
      assert.ok(pressStep(app, 'next'))
      assert.ok(pressStep(app, 'previous'))
      assert.equal(app.context.location.hash, hash)
    }
  }
})

test('switching items with unsaved changes asks to discard them', async () => {
  const app = dashboard({ fetcher: fileApi({ 'spec.md': '# Spec\n' }).fetcher })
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

test('the worktree card holds only the GitHub link, which opens in a new tab and shows its key', async () => {
  const { app } = await worktreeApp()

  const card = app.elements.get('worktree-card').innerHTML
  assert.match(card, /<a class="icon" href="https:\/\/github\.com\/o\/r" target="_blank" rel="noopener" title="Open on GitHub \(o\)">/)
  assert.doesNotMatch(card, /<button/)
})

test('the GitHub link of a worktree goes to its open PR, else its repo', () => {
  const app = dashboard()
  const url = (repo, worktree) => app.run(`worktreeGithubUrl(${JSON.stringify(repo)}, ${JSON.stringify(worktree)})`)
  const repo = { org: 'o', repo: 'r', path: mainPath }

  assert.equal(url(repo, { path: worktreePath, branch: 'feature', head: null }), repoUrl)
  assert.equal(url({ ...repo, github: 'Acme/R' }, { path: worktreePath, branch: 'fix/a b#1', head: null }), 'https://github.com/Acme/R')
  assert.equal(url(repo, { path: worktreePath, branch: null, head: 'abc1234' }), repoUrl)

  app.run(`worktreePrs = { path: ${JSON.stringify(mainPath)}, prs: [{ number: 7, branch: 'feature', url: 'https://github.com/o/r/pull/7' }], fresh: true }`)
  assert.equal(url(repo, { path: worktreePath, branch: 'feature', head: null }), 'https://github.com/o/r/pull/7')
})

test('the GitHub link of a worktree goes to the PR of its branch in any state first', () => {
  const app = dashboard()
  const url = (worktree) => app.run(`worktreeGithubUrl(${JSON.stringify({ org: 'o', repo: 'r', path: mainPath })}, ${JSON.stringify(worktree)})`)
  const feature = { path: worktreePath, branch: 'feature', head: null }
  const merged = 'https://github.com/o/r/pull/3'

  app.run(`worktreePrUrl = { path: ${JSON.stringify(worktreePath)}, url: ${JSON.stringify(merged)} }`)
  assert.equal(url(feature), merged)
  assert.equal(url({ ...feature, path: mainPath }), repoUrl)

  app.run(`worktreePrs = { path: ${JSON.stringify(mainPath)}, prs: [{ number: 7, branch: 'feature', url: 'https://github.com/o/r/pull/7' }], fresh: true }`)
  assert.equal(url(feature), merged)

  app.run(`worktreePrUrl = { path: ${JSON.stringify(worktreePath)}, url: null }`)
  assert.equal(url(feature), 'https://github.com/o/r/pull/7')
})

// Returns a dashboard on the worktree page of `worktreePath` after one poll of an api that answers `api/worktrees/pr?path=…` with `prReply()`.
async function worktreePrApp(prReply) {
  const app = dashboard({
    fetcher: (url) => {
      if (url === 'api/repos') return response(JSON.stringify(worktreeRepos))
      if (url === 'api/sessions') return sessionsReply([])
      if (url.startsWith('api/worktrees/pr?path=')) return prReply()
      return response('', false, { status: 404 })
    },
  })
  app.context.location.hash = worktreeHashOf(worktreePath)
  await app.run('poll()')
  await settle()
  return app
}

test('a worktree page links and opens the PR of its branch that the server finds in any state', async () => {
  const closed = 'https://github.com/o/r/pull/3'
  const app = await worktreePrApp(() => response(JSON.stringify({ url: closed })))

  assert.deepEqual(app.calls.filter((url) => url.startsWith('api/worktrees/pr?')), [`api/worktrees/pr?path=${encodedWorktree}`])
  assert.deepEqual(githubLinks(app.elements.get('worktree-card').innerHTML), [closed])

  assert.ok(press(app, 'o'))
  assert.deepEqual(plain(app.window.opened), [[closed, '_blank', 'noopener']])
})

test('a worktree page links its repo when the server finds no PR of its branch', async () => {
  for (const prReply of [() => response(JSON.stringify({ url: null })), () => response('', false, { status: 500 })]) {
    const app = await worktreePrApp(prReply)

    assert.deepEqual(githubLinks(app.elements.get('worktree-card').innerHTML), [repoUrl])

    assert.ok(press(app, 'o'))
    assert.deepEqual(plain(app.window.opened), [[repoUrl, '_blank', 'noopener']])
  }
})

test('an unknown worktree path says so', async () => {
  const { app } = await worktreeApp('/s/o/r')
  assert.equal(pageText(app), 'not a configured worktree')

  const loading = dashboard()
  loading.context.location.hash = worktreeHashOf(worktreePath)
  loading.run('render()')
  assert.equal(pageText(loading), 'loading…')
})

test('a worktree page with no session shows the repos error', async () => {
  const { app } = await worktreeApp(worktreePath, [], () => response('', false, { status: 500 }))
  assert.equal(pageText(app), '500 api/repos')
  assert.match(app.elements.get('page').innerHTML, /class="config-error"/)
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

test('the stored viewer zoom comes back when the board opens', () => {
  const storage = new Map([['jam-board-viewer-zoom', '1.25']])
  const app = dashboard({ storage })

  assert.equal(app.context.document.documentElement.style['--viewer-zoom'], '1.25')
})

test('a stored viewer zoom out of range falls back to the default', () => {
  for (const zoom of ['1.3', 'big']) {
    const app = dashboard({ storage: new Map([['jam-board-viewer-zoom', zoom]]) })
    assert.equal(app.context.document.documentElement.style['--viewer-zoom'], '1', zoom)
  }
})

test('the zoom stops at the first and the last level', () => {
  const app = dashboard()
  assert.equal(app.run('stepZoom(2, 1)'), 2)
  assert.equal(app.run('stepZoom(0.5, -1)'), 0.5)
  assert.equal(app.run('stepZoom(1, 1)'), 1.1)
})

const tabKeyModifiers = { metaKey: true, shiftKey: true }
const cmd = { metaKey: true }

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

test('Cmd+S does nothing without a session item, and Cmd+G does nothing', async () => {
  const { app } = await worktreeApp()
  const hash = app.context.location.hash

  assert.equal(press(app, 's', cmd), false)
  assert.equal(press(app, 'g', cmd), false)
  assert.equal(app.context.location.hash, hash)

  navigate(app, '#/')
  assert.equal(press(app, 's', cmd), false)
})

test('Shift+Cmd+] and Cmd+T do nothing', async () => {
  const { app } = await worktreeApp(worktreePath, [sessionAt('s1', worktreePath)])

  assert.equal(press(app, ']', tabKeyModifiers), false)
  assert.equal(press(app, 't', cmd), false)
  assert.equal(app.context.location.hash, '#/o/r/main/s1')
})

const stepModifiers = { metaKey: true, altKey: true }

// Presses Alt+Cmd+[ when `step` is `previous`, else Alt+Cmd+], with the keys macOS gives under Alt and `modifiers`, on `target`. Returns true when the page took it.
function pressStep(app, step, target = undefined, modifiers = {}) {
  const [key, code] = step === 'previous' ? ['“', 'BracketLeft'] : ['‘', 'BracketRight']
  return press(app, key, { ...stepModifiers, code, ...modifiers }, target)
}

test('Alt+Cmd+[ and Alt+Cmd+] step through the bar and wrap', async () => {
  const { app } = await worktreeApp(worktreePath, [sessionAt('s1', worktreePath), sessionAt('s2', worktreePath)])

  // Presses the bar key of `direction`, follows the new hash, and returns it.
  const step = async (direction) => {
    assert.ok(pressStep(app, direction), `${direction} is taken`)
    app.window.dispatch('hashchange')
    await settle()
    return app.context.location.hash
  }

  assert.equal(await step('next'), '#/o/r/main/s2')
  assert.equal(await step('next'), '#/o/r/main/s1')
  assert.equal(await step('previous'), '#/o/r/main/s2')
  assert.deepEqual(currentBarLinks(app), ['#/o/r/main/s2'])
  assert.equal(await step('previous'), '#/o/r/main/s1')
})

test('Alt+Cmd+] with an empty bar stays put', async () => {
  const { app } = await worktreeApp()

  assert.ok(pressStep(app, 'next'))
  assert.ok(pressStep(app, 'previous'))
  assert.equal(app.context.location.hash, worktreeHashOf(worktreePath))
  assert.deepEqual(barLinks(app), [])
})

test('the bar keys do nothing off the worktree page or with Shift or Ctrl', async () => {
  const { app } = await worktreeApp(worktreePath, [sessionAt('s1', worktreePath)])

  for (const modifiers of [{ shiftKey: true }, { ctrlKey: true }]) assert.equal(pressStep(app, 'next', undefined, modifiers), false)
  assert.equal(app.context.location.hash, '#/o/r/main/s1')

  navigate(app, '#/')
  assert.equal(pressStep(app, 'next'), false)
  assert.equal(pressStep(app, 'previous'), false)
  assert.equal(app.context.location.hash, '#/')
})

// The keys and the modified keys of the removed buttons and windows.
const removedKeys = [
  ...['g', 'e', 'i', 't', 'r', 'u', 'c', 'b', 'd', 'x'].map((key) => [key, {}]),
  ['t', { metaKey: true }],
  ['g', { metaKey: true }],
  ['n', { metaKey: true }],
  ['0', { metaKey: true }],
  ['g', { metaKey: true, shiftKey: true }],
]

test('the keys of the removed buttons do nothing on a worktree page', async () => {
  const { app, posts } = await worktreeApp()

  for (const [key, modifiers] of removedKeys) assert.equal(press(app, key, modifiers), false, key)
  await settle()
  assert.deepEqual(posts, [])
  assert.deepEqual(app.window.opened, [])
  assert.equal(app.elements.get('modal').open, undefined)
  assert.equal(app.context.location.hash, worktreeHashOf(worktreePath))
})

test('o on a worktree page opens its GitHub link in a new tab and stays on the page', async () => {
  const { app, posts } = await worktreeApp()

  assert.ok(press(app, 'o'))
  await settle()
  assert.deepEqual(plain(app.window.opened), [[repoUrl, '_blank', 'noopener']])
  assert.deepEqual(posts, [])
  assert.equal(app.context.location.hash, worktreeHashOf(worktreePath))
})

test('o does nothing on an unknown worktree page', async () => {
  const { app, posts } = await worktreeApp('/s/o/r')

  assert.equal(press(app, 'o'), false, 'o needs a configured worktree')
  await settle()
  assert.deepEqual(posts, [])
  assert.deepEqual(app.window.opened, [])
  assert.equal(app.context.location.hash, worktreeHashOf('/s/o/r'))

  assert.ok(press(app, 'Escape'))
  assert.equal(app.context.location.hash, '#/')
})

const worktreeSession = { ...session, org: 'o', repo: 'r', id: 's1', dir: 'api/file/o/r/main/s1/', worktree: worktreePath }

// Returns a dashboard on the item of `s1` of the worktree page of `worktreePath`, after one poll of an api that lists `sessions` and answers `api/repos` with `reposReply()`,
// and the URLs it posts.
async function sessionItemApp(sessions = [worktreeSession], reposReply = undefined) {
  const stubs = await worktreeApp(worktreePath, sessions, reposReply)
  navigate(stubs.app, '#/o/r/main/s1')
  await settle()
  return stubs
}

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

test('a PR row shows the session mark of its worktree in the color of its state', async () => {
  const repos = plain(prPageRepos)
  repos.repos[0].worktrees.push(fixLogin)
  const app = await prsApp(repos, prsJson(prList))
  const marks = (number) => marksOf(app.run(`prRowHtml(reposState.repos[0], prsState.prs.find((pr) => pr.number === ${number}), false)`))

  assert.deepEqual(marks(12), [])

  app.run(`state.sessions = [{ id: 's1', worktree: ${JSON.stringify(fixLogin.path)}, stage: 'done' }]`)
  assert.deepEqual(marks(12), ['session-done: Sessions done: s1 done'])
  assert.deepEqual(marks(7), [])

  app.run(`state.sessions.push({ id: 's2', worktree: ${JSON.stringify(fixLogin.path)}, stage: 'implement' })`)
  assert.deepEqual(marks(12), ['session-ongoing: Sessions ongoing: s1 done, s2 implement'])

  app.run(`state.sessions.push({ id: 's3', worktree: ${JSON.stringify(fixLogin.path)}, stage: 'triage', mode: 'interactive' })`)
  assert.deepEqual(marks(12), ['session-waiting: Sessions needs you: s1 done, s2 implement, s3 triage'])

  app.run(`state.sessions.push({ id: 's4', worktree: ${JSON.stringify(fixLogin.path)}, stage: 'blocked' })`)
  assert.deepEqual(marks(12), ['session-blocked: Sessions blocked: s1 done, s2 implement, s3 triage, s4 blocked'])

  const prsHtml = app.run(`prRowHtml(reposState.repos[0], prsState.prs[0], false)`)
  assert.match(prsHtml, /<div class="pr-chips"><span class="pr-mark session-blocked"/)
  assert.doesNotMatch(prsHtml, /term-/)
})

test('a worktree row without a PR shows the session mark of its worktree', async () => {
  const app = await prsApp(prPageRepos, prsJson(prList))
  const worktree = { path: '/s/acme/foo/wip', branch: 'wip', head: null }
  const marks = () => marksOf(app.run(`wipRowHtml(${JSON.stringify(worktree)}, false)`))

  assert.deepEqual(marks(), [])

  app.run(`state.sessions = [{ id: 's1', worktree: ${JSON.stringify(`${worktree.path}/`)}, stage: 'implement' }]`)
  assert.deepEqual(marks(), ['session-ongoing: Sessions ongoing: s1 implement'])
})

const brokenPath = '/s/x/broken'

// The repos of the home page: `selectRepos`, then a checkout with an error.
const tileRepos = { error: null, repos: [...selectRepos.repos, { org: 'x', repo: 'broken', path: brokenPath, branch: null, error: 'not a git checkout', worktrees: [] }] }

// The GitHub data of `acme/foo`.
const fooGithub = { name: 'acme-javafoo', version: 'v3.4.1', prs: 3, error: null, fetchedAt: '2026-12-05T08:00:00Z' }

// Returns the path that the URL `url` names after `prefix`, or null when `url` does not start with `prefix`.
const pathAfter = (url, prefix) => (url.startsWith(prefix) ? decodeURIComponent(url.slice(prefix.length)) : null)

// Returns a dashboard on `hash` after one poll.
// It answers `api/repos` with `repos`, `api/notifications` with `notifications` and `reviewed`, `api/repos/github/cached?path=…` with the entry of `cached` for the path or null,
// and `api/repos/github?path=…` with `fresh(path)`.
async function tilesApp({ cached = { [fooMain]: fooGithub }, fresh = () => response('', false, { status: 404 }), repos = tileRepos, hash = '#/', notifications = [], reviewed = [] } = {}) {
  const app = dashboard({
    hash,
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
  return { app }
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

// Clicks the tile of `path` with `modifiers`.
function clickTile(app, path, modifiers = {}) {
  const target = { closest: (selector) => (selector === '.repo-tile' ? { dataset: { path } } : null) }
  app.elements.get('dashboard').dispatch('click', { target, ...modifiers })
}

// Starts the refresh of the GitHub data of the repo at `path` and returns its promise.
const refreshTile = (app, path) => app.run(`refreshRepoGithub(${JSON.stringify(path)})`)

// Returns the URLs of the GitHub route of the repos that the dashboard fetched.
const repoGithubCalls = (app) => app.calls.filter((url) => url.startsWith('api/repos/github?'))

test('the root route shows the repo dashboard', async () => {
  for (const hash of ['', '#/']) {
    const { app } = await tilesApp({ hash })

    assert.deepEqual(pageIds(app), ['dashboard'], JSON.stringify(hash))
    assert.match(app.elements.get('dashboard').innerHTML, /^<h2 class="org-title">acme<\/h2><div class="repo-tiles">/)
    assert.equal(repoTiles(app).length, 3)
  }

  assert.match(html, /\.repo-tiles \{\s*display: grid;\s*grid-template-columns: repeat\(auto-fill, minmax\(18em, 1fr\)\);/)
})

test('tiles follow the config order and show name, key, version and counts', async () => {
  const orGithub = { name: 'or-on-github', version: 'v1', prs: 1, error: null, fetchedAt: '2026-12-05T08:00:00Z' }
  const { app } = await tilesApp({ cached: { [fooMain]: fooGithub, [orMain]: orGithub } })
  app.run(`state.sessions = [{ id: 's1', worktree: ${JSON.stringify(pathA)}, stage: 'implement' }, { id: 's2', worktree: ${JSON.stringify(pathB)}, stage: 'done' }, { id: 's3', worktree: ${JSON.stringify(fooMain)}, stage: 'verify' }]`)
  app.run('render()')

  const [foo, or, broken] = repoTiles(app)
  assert.deepEqual([foo.path, or.path, broken.path], [fooMain, orMain, brokenPath])
  assert.equal(foo.text, 'acme-javafoo acme/foo v3.4.1 3 PRs 2 worktrees 2 sessions')
  assert.equal(or.text, 'or-on-github o/r v1 1 PR 1 worktree 0 sessions')
  assert.match(foo.html, /<div class="title">acme-javafoo<\/div>\s*<div class="key">acme\/foo<\/div>/)
  assert.match(foo.html, /<div class="version">v3\.4\.1<\/div>/)
  assert.deepEqual(app.calls.filter((url) => url.startsWith('api/repos/github/cached?')), [fooMain, orMain].map((path) => `api/repos/github/cached?path=${encodeURIComponent(path)}`))
})

test('the repos list drops worktrees in temp folders', async () => {
  const temps = ['/tmp/claude-502/a', '/private/tmp/claude-502/b', '/var/folders/xy/T/c', '/private/var/folders/xy/T/d']
  const worktrees = [fixLogin, ...temps.map((path, index) => ({ path, branch: `agent-${index}`, head: null }))]
  const { app } = await tilesApp({ repos: { error: null, repos: [{ ...selectRepos.repos[0], worktrees }] } })

  assert.deepEqual(plain(app.run('reposState.repos[0].worktrees.map((w) => w.path)')), ['/s/acme/foo/fix-login'])
  assert.equal(repoTiles(app)[0].text, 'acme-javafoo acme/foo v3.4.1 3 PRs 1 worktree 0 sessions')
})

test('a tile shows the config repo name until the GitHub data loads', async () => {
  let release
  const { app } = await tilesApp({ cached: {}, fresh: () => new Promise((resolve) => { release = resolve }) })
  assert.equal(repoTiles(app)[0].text, 'foo acme/foo – PRs 2 worktrees 0 sessions')

  refreshTile(app, fooMain)
  assert.equal(repoTiles(app)[0].text, 'foo acme/foo – PRs 2 worktrees 0 sessions')

  release(response(JSON.stringify(fooGithub)))
  await settle()
  assert.equal(repoTiles(app)[0].text, 'acme-javafoo acme/foo v3.4.1 3 PRs 2 worktrees 0 sessions')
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

  assert.equal(foo.text, 'acme-javafoo acme/foo 3 PRs 2 worktrees 0 sessions')
  assert.doesNotMatch(foo.html, /class="version"|class="config-error"/)
})

test('a tile shows the GitHub error, and a failed refresh keeps its values', async () => {
  let reply = response(JSON.stringify({ ...fooGithub, error: 'gh: not logged in' }))
  const { app } = await tilesApp({ fresh: () => reply })

  await refreshTile(app, fooMain)
  assert.equal(repoTiles(app)[0].text, 'acme-javafoo acme/foo v3.4.1 3 PRs 2 worktrees 0 sessions gh: not logged in')
  assert.match(repoTiles(app)[0].html, /<div class="config-error">gh: not logged in<\/div>/)

  reply = response('', false, { status: 500 })
  await refreshTile(app, fooMain)
  assert.equal(repoTiles(app)[0].text, `acme-javafoo acme/foo v3.4.1 3 PRs 2 worktrees 0 sessions 500 api/repos/github?path=${encodeURIComponent(fooMain)}`)
  assert.equal(app.run('repoGithub.get(reposState.repos[0].path).refreshing'), false)
})

test('a failed refresh with no cached values on the server keeps the shown values', async () => {
  const { app } = await tilesApp({ fresh: () => response(JSON.stringify({ name: null, version: null, prs: null, error: 'gh: offline', fetchedAt: '2026-12-05T08:05:00Z' })) })
  assert.equal(repoTiles(app)[0].text, 'acme-javafoo acme/foo v3.4.1 3 PRs 2 worktrees 0 sessions')

  await refreshTile(app, fooMain)
  assert.equal(repoTiles(app)[0].text, 'acme-javafoo acme/foo v3.4.1 3 PRs 2 worktrees 0 sessions gh: offline')
  assert.equal(app.run('repoGithub.get(reposState.repos[0].path).fetchedAt'), '2026-12-05T08:05:00Z')
})

test('the session mark takes the most urgent state', async () => {
  const { app } = await tilesApp()
  const marks = (index = 0) => repoTiles(app)[index].marks
  const none = ['none: No sessions']
  assert.deepEqual(marks(), none)

  app.run(`state.sessions = [{ id: 's1', worktree: ${JSON.stringify(pathA)}, stage: 'implement' }, { id: 's2', worktree: ${JSON.stringify(pathB)}, stage: 'done' }]`)
  app.run('render()')
  assert.deepEqual(marks(), ['session-ongoing: Sessions ongoing: s1 implement'])

  app.run(`state.sessions.push({ id: 's3', worktree: ${JSON.stringify(pathB)}, stage: 'triage', mode: 'interactive' })`)
  app.run('render()')
  assert.deepEqual(marks(), ['session-waiting: Sessions needs you: s1 implement, s3 triage'])

  app.run(`state.sessions.push({ id: 's4', worktree: ${JSON.stringify(fooMain)}, stage: 'blocked' })`)
  app.run('render()')
  assert.deepEqual(marks(), ['session-blocked: Sessions blocked: s4 blocked, s1 implement, s3 triage'])
  assert.deepEqual(marks(1), none)

  assert.match(html, /\.pr-mark\.none \{ color: var\(--muted\); \}/)
})

test('a tile click and a command click open the PRs page in place', async () => {
  const { app } = await tilesApp()
  clickTile(app, fooMain)
  assert.equal(app.context.location.hash, prsHashOf(fooMain))

  const { app: commanded } = await tilesApp()
  clickTile(commanded, orMain, { metaKey: true })
  assert.equal(commanded.context.location.hash, prsHashOf(orMain))
})

test('a tile has no buttons', async () => {
  const { app } = await tilesApp({ fresh: () => response(JSON.stringify(fooGithub)) })

  for (const tile of repoTiles(app)) assert.doesNotMatch(tile.html, /<button|class="actions"|spinner/, tile.path)
  assert.doesNotMatch(html, /\.repo-tile \.spinner|@keyframes spin/)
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
  clickTile(browser, brokenPath, { metaKey: true })
  assert.equal(browser.context.location.hash, '#/')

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
  assert.equal(repoTiles(app)[0].text, 'acme-javafoo acme/foo v3.4.1 3 PRs 2 worktrees 0 sessions')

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

test('a refresh of a repo does nothing while its refresh runs', async () => {
  const releases = []
  const { app } = await tilesApp({ cached: {}, fresh: () => new Promise((resolve) => releases.push(resolve)) })
  await pollOnce(app)
  assert.deepEqual(repoGithubCalls(app), [freshUrl(fooMain)])

  refreshTile(app, fooMain)
  await settle()
  assert.deepEqual(repoGithubCalls(app), [freshUrl(fooMain)])

  refreshTile(app, orMain)
  await settle()
  assert.deepEqual(repoGithubCalls(app), [freshUrl(fooMain), freshUrl(orMain)], 'another repo refreshes at once')

  releases[0](freshNow())
  releases[1](freshNow())
  await settle()
  refreshTile(app, fooMain)
  await settle()
  assert.deepEqual(repoGithubCalls(app), [freshUrl(fooMain), freshUrl(orMain), freshUrl(fooMain)], 'a direct refresh skips the gap')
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
  assert.deepEqual(githubLinks(card), [prList[0].url])
  assert.doesNotMatch(card, /data-action=/)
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

// Returns a `pr.md` text with `title` and `description`.
const prDraftText = (title = 'feat: open the PR form', description = 'Adds an **Open PR** button.\n') =>
  `# PR: s1\n\n- title: ${title}\n\n## Description\n\n${description}`

// The PR form of `prDraftText()` from `main` to the branch of `fixLogin`.
const prFormUrl = 'https://github.com/acme/foo/compare/main...alice%2Ffix-login?expand=1&title=feat%3A%20open%20the%20PR%20form&body=Adds%20an%20**Open%20PR**%20button.'

test('parsePrDraft reads the title and the description', () => {
  const app = dashboard()
  const parse = (text) => plain(app.run(`parsePrDraft(${JSON.stringify(text)})`))

  assert.deepEqual(parse(prDraftText()), { title: 'feat: open the PR form', description: 'Adds an **Open PR** button.' })
  assert.deepEqual(parse('- title: T\r\n\r\n## Description\r\n\r\nBody\r\n'), { title: 'T', description: 'Body' })

  assert.equal(parse('# PR: s1\n\n## Description\n\nAdds a button.\n'), null)
  assert.equal(parse('# PR: s1\n\n## Description\n\n- title: feat: too late\n'), null)
  assert.equal(parse('# PR: s1\n\n- title: feat: open the PR form\n\nAdds a button.\n'), null)
  assert.equal(parse(''), null)

  const description = '## What\n\n- Adds the `Open PR` button.\n- Opens [GitHub](https://github.com).\n\n```js\nopenGithub(url)\n```\n\n## Description\n\nKept.'
  assert.deepEqual(parse(prDraftText('fix: one  two', `${description}\n`)), { title: 'fix: one  two', description })
})

test('prDraftUrl fills the compare page of the repo on GitHub, or gives null without a base or a branch', () => {
  const app = dashboard()
  const url = (repo, base, branch, draft) => app.run(`prDraftUrl(${JSON.stringify(repo)}, ${JSON.stringify(base)}, ${JSON.stringify(branch)}, ${JSON.stringify(draft)})`)
  const repo = { org: 'o', repo: 'r', path: mainPath }
  const draft = { title: 'fix: a & b #1', description: 'Line one\nLine two' }

  assert.equal(
    url(repo, 'main', 'octonato/fix a#1', draft),
    'https://github.com/o/r/compare/main...octonato%2Ffix%20a%231?expand=1&title=fix%3A%20a%20%26%20b%20%231&body=Line%20one%0ALine%20two',
  )
  assert.equal(url({ ...repo, github: 'Acme/R' }, 'main', 'fix', draft).split('?')[0], 'https://github.com/Acme/R/compare/main...fix')

  for (const [base, branch] of [[null, 'fix'], [undefined, 'fix'], ['', 'fix'], ['main', null], ['main', '']]) {
    assert.equal(url(repo, base, branch, draft), null, `${base} ${branch}`)
  }
})

test('showOpenPr holds only for a build or vibe session with pr.md, in a repo with PRs enabled, without a PR of its branch', () => {
  const app = dashboard()
  const show = (fields, repoFields = {}, files = ['session.json', 'pr.md'], hasPr = false) => {
    app.context.args = { session: { ...session, ...fields }, repo: { org: 'o', repo: 'r', path: mainPath, ...repoFields }, files, hasPr }
    return app.run('showOpenPr(args.session, args.repo, args.files, args.hasPr)')
  }

  assert.equal(show({}), true)
  assert.equal(show({ flow: undefined }), true)
  assert.equal(show({ flow: 'vibe' }), true)
  assert.equal(show({}, { prEnabled: true }), true)

  assert.equal(show({}, { prEnabled: false }), false)
  assert.equal(show({}, {}, ['session.json']), false)
  assert.equal(show({}, {}, undefined, true), false)
  assert.equal(show({ flow: 'review', category: 'review', pr: 12 }), false)
  assert.equal(show({ flow: 'walk' }), false)
})

test('worktreeHasPr holds for an open PR of the branch, or a PR of the branch in any state', () => {
  const app = dashboard()
  const repo = { org: 'o', repo: 'r', path: mainPath }
  const worktree = { path: worktreePath, branch: 'feature' }
  const has = () => app.run(`worktreeHasPr(${JSON.stringify(repo)}, ${JSON.stringify(worktree)})`)

  assert.equal(has(), false)

  app.run(`worktreePrUrl = { path: ${JSON.stringify(worktreePath)}, url: null }`)
  assert.equal(has(), false)

  app.run(`worktreePrUrl = { path: '/elsewhere', url: 'https://github.com/o/r/pull/3' }`)
  assert.equal(has(), false)

  app.run(`worktreePrUrl = { path: ${JSON.stringify(worktreePath)}, url: 'https://github.com/o/r/pull/3' }`)
  assert.equal(has(), true)

  app.run('worktreePrUrl = null')
  app.run(`worktreePrs = { path: ${JSON.stringify(mainPath)}, prs: [{ number: 7, branch: 'feature', url: 'https://github.com/o/r/pull/7' }], fresh: true }`)
  assert.equal(has(), true)
})

// Returns `prRepos()` with `prEnabled` on `acme/foo`.
const prEnabledRepos = (prEnabled) => {
  const repos = prRepos()
  repos.repos[0].prEnabled = prEnabled
  return repos
}

// The URL of the `pr.md` of `prFormApp`'s session.
const prDraftFileUrl = 'api/file/acme/foo/fix-login/s1/pr.md'

// Returns a dashboard on `s1`, a session of `acme/foo` on the worktree `fixLogin` with `fields`, after one poll of an api
// that answers `api/repos` with `repos`, lists `files`, serves `draft` as `pr.md`, lists `prs` as the open PRs and
// gives `branchPr` as the PR of the branch in any state.
async function prFormApp({ fields = {}, repos = prRepos(), files = ['session.json', 'pr.md'], draft = prDraftText(), prs = [], branchPr = null } = {}) {
  const shown = { ...session, org: 'acme', repo: 'foo', branch: 'fix-login', id: 's1', dir: 'api/file/acme/foo/fix-login/s1/', worktree: fixLogin.path, base: 'main', ...fields }
  const app = dashboard({
    fetcher: (url) => {
      if (url === 'api/repos') return response(JSON.stringify(repos))
      if (url === 'api/sessions') return sessionsReply([sessionEntry(shown)])
      if (url === 'api/files/acme/foo/fix-login/s1') return filesReply(files)
      if (url === prDraftFileUrl) return response(draft)
      if (url.startsWith('api/prs')) return prsJson(prs)()
      if (url.startsWith('api/worktrees/pr?')) return response(JSON.stringify({ url: branchPr }))
      return response('', false, { status: 404 })
    },
  })
  app.context.location.hash = '#/acme/foo/fix-login/s1'
  await app.run('poll()')
  await settle()
  return app
}

// Clicks the Open PR button of the viewer head.
function clickOpenPr(app) {
  const target = { closest: (selector) => (selector === 'button[data-action="open-pr"]' ? {} : null) }
  app.elements.get('viewer-head').dispatch('click', { target })
}

test('the viewer head of a build or vibe session with pr.md offers Open PR, which opens the filled PR form in a new tab', async () => {
  for (const fields of [{}, { flow: 'vibe' }]) {
    const app = await prFormApp({ fields })

    assert.match(viewerHead(app), /<button type="button" class="open-pr" data-action="open-pr" title="Open the PR form on GitHub">Open PR<\/button>/)
    assert.equal(app.run('sessionView.prForm'), prFormUrl)

    clickOpenPr(app)
    assert.deepEqual(plain(app.window.opened), [[prFormUrl, '_blank', 'noopener']])
  }

  assert.match(html, /\.viewer-head \.submit,\s*\.viewer-head \.open-pr \{/)
})

test('the viewer head offers no Open PR without a parsed pr.md, with PRs disabled, with a PR of the branch, without a base, or for a review', async () => {
  const cases = [
    { files: ['session.json'] },
    { draft: '# PR: s1\n\n- title: feat: no description\n' },
    { repos: prEnabledRepos(false) },
    { prs: prList },
    { prs: [], branchPr: 'https://github.com/acme/foo/pull/12' },
    { fields: { base: undefined } },
    { fields: { flow: 'review', pr: 12 } },
  ]

  for (const options of cases) {
    const app = await prFormApp(options)

    assert.doesNotMatch(viewerHead(app), /data-action="open-pr"/, JSON.stringify(options))
    assert.equal(app.run('sessionView.prForm'), null)

    clickOpenPr(app)
    assert.deepEqual(app.window.opened, [])
  }
})

test('pr.md is fetched only while the viewer head can offer Open PR', async () => {
  for (const options of [{ files: ['session.json'] }, { repos: prEnabledRepos(false) }, { fields: { flow: 'review', pr: 12 } }]) {
    const app = await prFormApp(options)
    assert.ok(!app.calls.includes(prDraftFileUrl), JSON.stringify(options))
  }

  const app = await prFormApp({ repos: prEnabledRepos(true) })
  assert.ok(app.calls.includes(prDraftFileUrl))
  assert.equal(app.run('sessionView.prForm'), prFormUrl)
})

test('a PR row holds only the GitHub link of its PR, and a worktree row holds no icon', async () => {
  const repos = plain(prPageRepos)
  repos.repos[0].worktrees.push(fixLogin, selectRepos.repos[0].worktrees[0])
  const app = await prsApp(repos, prsJson(prList))

  const [checkedOut, fresh] = prRows(app)
  assert.deepEqual(githubLinks(checkedOut.actions), [prList[0].url])
  assert.deepEqual(githubLinks(fresh.actions), [prList[1].url])
  for (const row of [checkedOut, fresh]) assert.match(row.actions, /title="Open on GitHub \(o\)"/)

  assert.equal(wipRows(app).length, 1)
  assert.doesNotMatch(app.elements.get('pr-list').innerHTML, /<button|data-action=/)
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
  const { app, posts } = await postsApp()

  clickPr(app, 12)
  await settle()
  assert.deepEqual(posts, [])
  assert.equal(app.run('selectedItem'), 12)
  assert.equal(app.context.location.hash, prHash(fooMain, 12))
})

test('a click on a checked-out PR row opens its worktree page', async () => {
  const repos = plain(prPageRepos)
  repos.repos[0].worktrees.push(fixLogin)
  const { app, posts } = await postsApp(repos)

  clickPr(app, 12)
  await settle()
  assert.deepEqual(posts, [])
  assert.equal(app.run('selectedItem'), 12)
  assert.equal(app.context.location.hash, worktreeHashOf(fixLogin.path))
})

// Returns the worktree rows of the PRs page, each with its class, its path, its body text and its chips text.
const wipRows = (app) => [...app.elements.get('pr-list').innerHTML.matchAll(/<div class="(row wip[^"]*)" data-path="([^"]*)">\s*<div class="body">([\s\S]*?)<\/div>\s*<div class="foot">\s*<div class="pr-chips">([\s\S]*?)<\/div>\s*<\/div>/g)]
  .map((match) => ({ class: match[1], path: match[2], text: textOf(match[3]), chips: textOf(match[4]) }))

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

test('Enter on a worktree without a PR opens its worktree page, and the removed keys do nothing', async () => {
  const { app, posts } = await postsApp(plain(selectRepos))

  press(app, 'ArrowDown')
  press(app, 'ArrowDown')
  assert.equal(app.run('selectedItem'), pathB)
  assert.deepEqual(wipRows(app).map((row) => row.class), ['row wip', 'row wip selected'])

  assert.equal(press(app, 'o'), false, 'o needs a PR')
  for (const [key, modifiers] of removedKeys) assert.equal(press(app, key, modifiers), false, key)
  await settle()
  assert.deepEqual(posts, [])
  assert.deepEqual(app.window.opened, [])
  assert.equal(app.context.location.hash, prsHashOf(fooMain))

  assert.ok(press(app, 'Enter'))
  assert.equal(app.context.location.hash, worktreeHashOf(pathB))
})

test('a click on a worktree row without a PR opens its worktree page', async () => {
  const { app } = await postsApp(plain(selectRepos))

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

// Returns a dashboard on the PRs page of `fooMain` after one poll, and the POST URLs.
// It answers `api/repos` with `repos` and `api/sessions` with `sessions`.
async function postsApp(repos = plain(prPageRepos), sessions = []) {
  const posts = []
  const app = dashboard({
    fetcher: (url, options) => {
      if (options?.method === 'POST') {
        posts.push(url)
        return response('', true, { status: 204 })
      }
      if (url === 'api/repos') return response(JSON.stringify(repos))
      if (url === 'api/sessions') return sessionsReply(sessions.map(sessionEntry))
      if (url.startsWith('api/prs?path=')) return prsJson(prList)()
      return response('', false, { status: 404 })
    },
  })
  app.context.location.hash = prsHashOf(fooMain)
  await app.run('poll()')
  await settle()
  return { app, posts }
}

test('Enter on a checked-out PR goes to its worktree page', async () => {
  const repos = plain(prPageRepos)
  repos.repos[0].worktrees.push(fixLogin)
  const { app, posts } = await postsApp(repos)
  press(app, 'ArrowDown')

  assert.ok(press(app, 'Enter'))
  await settle()
  assert.equal(app.context.location.hash, worktreeHashOf(fixLogin.path))
  assert.deepEqual(posts, [])
})

test('Enter on a new PR opens its PR page and posts nothing', async () => {
  const { app, posts } = await postsApp()
  press(app, 'ArrowDown')

  assert.ok(press(app, 'Enter'))
  await settle()
  assert.equal(app.context.location.hash, prHash(fooMain, 12))
  assert.equal(app.run('selectedItem'), 12)
  assert.deepEqual(posts, [])
})

// Makes the `tell` of `app` collect the messages in `app.context.messages`.
function collectMessages(app) {
  app.context.messages = []
  app.run('tell = async (message) => { messages.push(message) }')
}

test('o opens the selected PR on GitHub in a new tab and stays on the PRs page', async () => {
  const { app, posts } = await postsApp()

  assert.equal(press(app, 'o'), false, 'o needs a selected PR')
  press(app, 'ArrowDown')
  press(app, 'ArrowDown')

  assert.ok(press(app, 'o'))
  await settle()
  assert.deepEqual(plain(app.window.opened), [[prList[1].url, '_blank', 'noopener']])
  assert.deepEqual(posts, [])
  assert.equal(app.context.location.hash, prsHashOf(fooMain))
})

test('the removed keys do nothing on a selected PR', async () => {
  const { app, posts } = await postsApp()
  press(app, 'ArrowDown')

  for (const [key, modifiers] of removedKeys) assert.equal(press(app, key, modifiers), false, key)
  await settle()
  assert.deepEqual(posts, [])
  assert.deepEqual(app.window.opened, [])
  assert.equal(app.elements.get('modal').open, undefined)
  assert.equal(app.context.location.hash, prsHashOf(fooMain))
})

test('a click on the GitHub link of a PR row leaves the row and the page alone', async () => {
  const { app } = await postsApp()
  const link = {}
  const target = { closest: (selector) => (selector === 'a' ? link : selector === '.row.pr' ? { dataset: { number: '12' } } : null) }

  app.elements.get('pr-list').dispatch('click', { target })
  assert.equal(app.run('selectedItem'), null)
  assert.equal(app.context.location.hash, prsHashOf(fooMain))
})

test('Cmd+click on a PR row opens its PR page as a click does', async () => {
  const { app, posts } = await postsApp()

  clickPr(app, 12, { metaKey: true })
  await settle()
  assert.deepEqual(posts, [])
  assert.deepEqual(app.window.opened, [])
  assert.equal(app.run('selectedItem'), 12)
  assert.equal(app.context.location.hash, prHash(fooMain, 12))
})

test('back from a page entered from a PRs page restores its selection and filter', async () => {
  const repos = plain(prPageRepos)
  repos.repos[0].worktrees.push(fixLogin)
  const fixSession = { ...session, org: 'acme', repo: 'foo', branch: 'fix-login', id: 's2', dir: 'api/file/acme/foo/fix-login/s2/', worktree: fixLogin.path }

  for (const [key, modifiers] of [['l'], ['Escape'], ['[', { metaKey: true }]]) {
    const { app } = await postsApp(repos, [fixSession])
    typePrFilter(app, 'fix')
    press(app, 'ArrowDown')

    assert.ok(press(app, 'Enter'))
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
  const { app } = await postsApp(repos)
  press(app, 'ArrowDown')

  assert.ok(press(app, 'Enter'))
  await settle()
  app.window.dispatch('hashchange')

  navigate(app, '#/')
  navigate(app, worktreeHashOf(fixLogin.path))
  assert.ok(press(app, 'Escape'))
  assert.equal(app.context.location.hash, '#/')
})

// Returns a dashboard on the worktree page of `path` after one poll, and the URLs it posts.
// It answers `api/repos` with `prRepos()`, `api/sessions` with `sessions`, `api/prs?path=…` with `prsReply()`, `api/prs/cached?path=…` with 404,
// `api/notifications` with `notifications` and `reviewed`, and each post with `postReply()`.
// Its `tell` collects the messages in `app.context.messages`.
async function reviewApp(
  path = fixLogin.path,
  sessions = [],
  prsReply = prsJson(prList),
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
      if (url === 'api/notifications') return response(JSON.stringify({ notifications, reviewed }))
      if (url.startsWith('api/prs?path=')) return prsReply()
      return response('', false, { status: 404 })
    },
  })
  app.context.messages = []
  app.run('tell = async (message) => { messages.push(message) }')
  app.context.location.hash = worktreeHashOf(path)
  await app.run('poll()')
  await settle()
  return { app, posts }
}

// Returns the HTML of the worktree card.
const worktreeCard = (app) => app.elements.get('worktree-card').innerHTML

// The notification of new commits on PR 12 in `fixLogin`.
const fixLoginNotification = { repo: fooMain, number: 12, worktree: fixLogin.path, head: 'bbb' }

// The submitted review of PR 12 in `fixLogin`, as reported even after its session is gone.
const fixLoginReview = { repo: fooMain, number: 12, worktree: fixLogin.path }

// Matches the green reviewed chip.
const greenChip = /<span class="pr-chip reviewed" title="Review submitted\. No new commits or comments\.">reviewed<\/span>/

// Matches the orange reviewed chip with its bell.
const orangeChip = /<span class="pr-chip reviewed notified" title="New commits or comments since your review">reviewed<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 7a4 4 0 0 1 8 0/

// Matches the standalone bell mark of a PR row.
const bellMark = /<span class="pr-mark notify" title="New commits or comments since your review"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 7a4 4 0 0 1 8 0/

test('a notification turns the chip of the worktree card orange until the server drops it', async () => {
  const notifications = [fixLoginNotification]
  const { app, posts } = await reviewApp(fixLogin.path, [], undefined, undefined, notifications, [fixLoginReview])
  assert.match(worktreeCard(app), orangeChip)
  assert.doesNotMatch(worktreeCard(app), /data-action=/)

  assert.equal(press(app, 'x'), false)
  await settle()
  assert.deepEqual(posts, [])

  notifications.length = 0
  await app.run('poll()')
  await settle()
  assert.match(worktreeCard(app), greenChip)
  assert.doesNotMatch(worktreeCard(app), /icon reviewed|notified/)
})

test('submitted reviews show green on the card and PR row without a live session', async () => {
  const { app, posts } = await reviewApp(fixLogin.path, [], undefined, undefined, [], [fixLoginReview])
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

test('a removed session leaves its reviewed API status green', async () => {
  const sessions = [{ ...sessionAt('s1', fixLogin.path), flow: 'review', stage: 'done' }]
  const { app } = await reviewApp(fixLogin.path, sessions, undefined, undefined, [], [fixLoginReview])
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
    const { app } = await reviewApp(fixLogin.path, [], undefined, undefined, [], [{ ...fixLoginReview, ...fields }])
    assert.doesNotMatch(worktreeCard(app), /pr-chip reviewed/, JSON.stringify(fields))
  }
})

test('new activity takes precedence over a submitted review on both pages', async () => {
  const notifications = [fixLoginNotification]
  const { app } = await reviewApp(fixLogin.path, [], undefined, undefined, notifications, [fixLoginReview])
  assert.match(worktreeCard(app), orangeChip)
  assert.doesNotMatch(worktreeCard(app), greenChip)

  navigate(app, prsHashOf(fooMain))
  await settle()
  assert.match(app.elements.get('pr-list').innerHTML, orangeChip)
  assert.doesNotMatch(app.elements.get('pr-list').innerHTML, greenChip)

  notifications.length = 0
  await app.run('poll()')
  await settle()
  assert.match(app.elements.get('pr-list').innerHTML, greenChip)
})

test('new activity on a reviewed PR turns its chip orange with a bell', async () => {
  const notifications = [fixLoginNotification]
  const { app } = await reviewApp(fixLogin.path, [], undefined, undefined, notifications, [fixLoginReview])
  const shownRow = async () => {
    navigate(app, prsHashOf(fooMain))
    await settle()
    return prRowOf(app, 12)
  }

  const orange = await shownRow()
  assert.match(orange, /class="pr-chip reviewed notified" title="New commits or comments since your review">reviewed<svg/)
  assert.match(orange, /M4 7a4 4 0 0 1 8 0/)

  notifications.length = 0
  await app.run('poll()')
  await settle()

  const green = await shownRow()
  assert.match(green, greenChip)
  assert.doesNotMatch(green, /notified|M4 7a4 4 0 0 1 8 0/)
})

test('a notification without a submitted review shows a bell mark on the PR row', async () => {
  const { app } = await reviewApp(fixLogin.path, [], undefined, undefined, [fixLoginNotification], [])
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
  const { app, posts } = await reviewApp(fixLogin.path, [], undefined, postReply, notifications, reviewed)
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
  assert.doesNotMatch(worktreeCard(app), /pr-mark notify/)
})

test('a failed submission preserves outstanding activity', async () => {
  const { app } = await reviewApp(fixLogin.path, [], undefined, () => response('offline', false), [fixLoginNotification], [fixLoginReview])
  app.context.review = { ...reviewSession, pr: 12 }
  const submitted = app.run('submitRound(review, 1)')
  closeModal(app, 'ok')
  await submitted
  await settle()

  assert.match(worktreeCard(app), orangeChip)
  assert.doesNotMatch(worktreeCard(app), greenChip)
  assert.deepEqual(app.context.messages, ["Could not post round 1's comment: offline"])
})

test('the PR row shows the bell', async () => {
  const { app } = await reviewApp(fixLogin.path, [], undefined, undefined, [fixLoginNotification], [fixLoginReview])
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
  const { app } = await reviewApp(fixLogin.path, [], undefined, undefined, [fixLoginNotification], [fixLoginReview])
  assert.match(worktreeCard(app), orangeChip)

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
  assert.match(worktreeCard(app), orangeChip)
  assert.deepEqual(plain(app.run('notifications')), [fixLoginNotification])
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
  const { app } = await reviewApp(fixLogin.path, [], undefined, undefined, [fixLoginNotification], [fixLoginReview])
  const fetch = app.context.fetch
  for (const fail of failures) {
    app.context.fetch = (url, options) => url === 'api/notifications' ? fail() : fetch(url, options)
    await app.run('poll()')
    await settle()
    assert.match(worktreeCard(app), orangeChip)
    assert.deepEqual(plain(app.run('notifications')), [fixLoginNotification])
    assert.deepEqual(plain(app.run('reviewedPrs')), [fixLoginReview])
  }

  app.context.fetch = (url, options) => url === 'api/notifications'
    ? response(JSON.stringify({ notifications: [], reviewed: [] }))
    : fetch(url, options)
  await app.run('poll()')
  await settle()
  assert.doesNotMatch(worktreeCard(app), /notified|pr-chip reviewed/)
})

test('an invalid poll cannot remove a green chip', async () => {
  const { app } = await reviewApp(fixLogin.path, [], undefined, undefined, [], [fixLoginReview])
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
  assert.doesNotMatch(html, /notify-dot|\.icon\.reviewed|data-action="dismiss"/)
})

// Returns a dashboard on `hash` after one poll, and the POST URLs.
// It answers `api/repos` with `repos`, `api/prs/cached` with 404 and `api/prs?path=…` with `prsReply()`.
async function prPageApp(repos = plain(prPageRepos), hash = prHash(fooMain, 12), prsReply = prsJson(prList)) {
  const posts = []
  const app = dashboard({
    hash,
    fetcher: (url, options) => {
      if (options?.method === 'POST') {
        posts.push(url)
        return response('', true, { status: 204 })
      }
      if (url === 'api/repos') return response(JSON.stringify(repos))
      if (url === 'api/sessions') return sessionsReply([])
      if (url.startsWith('api/prs/cached?')) return response('', false, { status: 404 })
      if (url.startsWith('api/prs?path=')) return prsReply()
      return response('', false, { status: 404 })
    },
  })
  await app.run('poll()')
  await settle()
  return { app, posts, repos }
}

// Returns the text of the card of the PR page.
const prPageCardText = (app) => textOf(app.elements.get('pr-page-card').innerHTML)

// Returns the HTML of the link below the card of the PR page.
const prPageLink = (app) => app.elements.get('pr-page-link').innerHTML

test('parseRoute reads a PR page route', () => {
  const app = dashboard()

  assert.equal(app.run("prHash('/a b', 12)"), prHash('/a b', 12))
  assert.deepEqual(plain(app.run(`parseRoute(${JSON.stringify(prHash('/a b', 12))})`)), { kind: 'pr', path: '/a b', number: 12 })

  for (const hash of ['#/pr/%2Fa/0', '#/pr/%2Fa/012', '#/pr/%2Fa/1.5', '#/pr/%2Fa/x', '#/pr/%2Fa']) {
    assert.equal(app.run(`parseRoute(${JSON.stringify(hash)}).kind`), 'session', hash)
  }
})

test('a PR page shows the PR card with its GitHub link, then a link to the PR', async () => {
  const { app, posts } = await prPageApp()
  const card = app.elements.get('pr-page-card').innerHTML

  assert.deepEqual(pageIds(app), ['pr-page-card', 'pr-page-link'])
  assert.match(app.elements.get('page').innerHTML, /<div class="session-page pr-page">/)
  assert.equal(prPageCardText(app), prTexts[0])
  assert.match(card, /^\s*<div class="row pr">\s*<div class="body">/)
  assert.deepEqual(githubLinks(card), [prList[0].url])
  assert.doesNotMatch(card, /<button|data-action=/)
  assert.equal(prPageLink(app), `<a href="${prList[0].url}" target="_blank" rel="noopener">Open PR #12 on GitHub</a>`)
  assert.deepEqual(posts, [])
})

test('a PR page after another PR page shows its own PR', async () => {
  const { app } = await prPageApp()

  navigate(app, prHash(fooMain, 7))
  await settle()
  assert.equal(prPageCardText(app), `${prTexts[1]} to review draft`)
  assert.equal(prPageLink(app), `<a href="${prList[1].url}" target="_blank" rel="noopener">Open PR #7 on GitHub</a>`)
})

test('the zoom keys step the board font on a PR page', async () => {
  const { app } = await prPageApp()

  assert.ok(press(app, '=', { metaKey: true }))
  assert.equal(app.run('fontSize'), 19)
})

test('a PR page whose PR is not open says so', async () => {
  let land
  const pending = () => new Promise((resolve) => (land = resolve))
  const { app } = await prPageApp(undefined, prHash(fooMain, 99), pending)

  assert.equal(prPageCardText(app), 'loading…')

  land(prsJson(prList)())
  await settle()
  assert.equal(prPageCardText(app), 'PR #99 is not open.')
  assert.deepEqual(githubLinks(app.elements.get('pr-page-card').innerHTML), [])
  assert.equal(prPageLink(app), '')
  assert.equal(press(app, 'o'), false)
  assert.deepEqual(app.window.opened, [])
})

test('a PR page of an unconfigured checkout shows the reason', async () => {
  const { app } = await prPageApp(undefined, prHash('/nowhere', 12))

  assert.match(app.elements.get('page').innerHTML, /<span class="empty">not a configured repo<\/span>/)
  assert.deepEqual(app.calls.filter((url) => url.startsWith('api/prs')), [])
})

test('a PR page whose PR gains a worktree shows its worktree page', async () => {
  const { app, repos } = await prPageApp()

  repos.repos[0].worktrees.push(fixLogin)
  await app.run('poll()')
  await settle()
  assert.equal(app.context.location.hash, worktreeHashOf(fixLogin.path))
  assert.deepEqual(pageIds(app), ['worktree-card', 'worktree-bar'])
  assert.equal(pageText(app).endsWith('no sessions'), true)
})

test('o on a PR page opens the PR on GitHub in a new tab and stays on the page', async () => {
  const { app, posts } = await prPageApp()

  assert.ok(press(app, 'o'))
  await settle()
  assert.deepEqual(plain(app.window.opened), [[prList[0].url, '_blank', 'noopener']])
  assert.deepEqual(posts, [])
  assert.equal(app.context.location.hash, prHash(fooMain, 12))
})

test('the removed keys do nothing on a PR page', async () => {
  const { app, posts } = await prPageApp()

  for (const [key, modifiers] of removedKeys) assert.equal(press(app, key, modifiers), false, key)
  await settle()
  assert.deepEqual(posts, [])
  assert.deepEqual(app.window.opened, [])
  assert.equal(app.elements.get('modal').open, undefined)
  assert.equal(app.context.location.hash, prHash(fooMain, 12))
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
    const { app } = await postsApp()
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

test('a back key on a worktree page entered from a PR page returns to the PRs page with its selection and filter', async () => {
  const repos = plain(prPageRepos)
  const { app } = await postsApp(repos)
  await openFilteredPrPage(app)

  repos.repos[0].worktrees.push(fixLogin)
  await app.run('poll()')
  await settle()
  assert.equal(app.context.location.hash, worktreeHashOf(fixLogin.path))

  assert.ok(press(app, 'l'))
  assert.equal(app.context.location.hash, prsHashOf(fooMain))
  assert.equal(app.run('selectedItem'), 12)

  app.window.dispatch('hashchange')
  await settle()
  assert.equal(app.elements.get('pr-filter').value, 'fix')
  assert.deepEqual(prClasses(app), ['row pr selected'])
})

test('the page shows the header and the footer', () => {
  const app = dashboard()

  assert.ok(!app.elements.get('board-header').hidden)
  assert.ok(!app.elements.get('board-footer').hidden)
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

// Returns a dashboard on the page of `shown`, a session `s1` of `o/r`, after one poll of an api that answers `api/repos` with `repos`.
async function sessionPageApp(shown = worktreeSession, repos = worktreeRepos) {
  const app = await reposApp(repos, [shown], '#/o/r/main/s1')
  await settle()
  return app
}

test('o on a session item opens the GitHub link of its worktree in a new tab and stays on the item', async () => {
  const { app, posts } = await sessionItemApp()

  assert.ok(press(app, 'o'))
  await settle()
  assert.deepEqual(plain(app.window.opened), [[repoUrl, '_blank', 'noopener']])
  assert.deepEqual(posts, [])
  assert.equal(app.context.location.hash, '#/o/r/main/s1')
})

test('the keys of the removed buttons do nothing on a session item', async () => {
  const { app, posts } = await sessionItemApp()

  for (const [key, modifiers] of removedKeys) assert.equal(press(app, key, modifiers), false, key)
  await settle()
  assert.deepEqual(posts, [])
  assert.deepEqual(app.window.opened, [])
  assert.equal(app.elements.get('modal').open, undefined)
  assert.equal(app.context.location.hash, '#/o/r/main/s1')
})

test('c on a session item does nothing', async () => {
  const { app, posts } = await sessionItemApp()

  assert.equal(press(app, 'c'), false)
  await settle()
  assert.equal(app.context.location.hash, '#/o/r/main/s1')
  assert.deepEqual(posts, [])
})

test('w and the arrows still act on a session item, and a does nothing', async () => {
  const api = fileApi({ 'walk.json': walkJson, 'overview.md': '# Overview\n', 'steps/01.md': '## 1\n' })
  const app = await openSession(api, { ...walkSession('walk'), worktree: worktreePath })
  app.context.repos = worktreeRepos
  app.run('reposState = repos')

  assert.equal(press(app, 'a'), false)

  assert.equal(app.run('sessionView.selected'), 0)
  assert.ok(press(app, 'ArrowDown'))
  assert.equal(app.run('sessionView.selected'), 1)
  app.window.dispatch('hashchange')
  await settle()

  assert.ok(press(app, 'w'))
  assert.equal(app.run('editing.path'), 'steps/01.md')
  assert.equal(editor(app).tagName, 'TEXTAREA')
})

test('o does nothing on a session item without a listed worktree', async () => {
  for (const worktree of [undefined, '', '/s/o/r/gone', mainPath]) {
    const { app, posts } = await sessionItemApp([{ ...worktreeSession, worktree }], () => response(JSON.stringify(linkedRepos)))

    assert.equal(press(app, 'o'), false, `o on worktree ${JSON.stringify(worktree)}`)
    await settle()
    assert.deepEqual(posts, [])
    assert.deepEqual(app.window.opened, [])
    assert.equal(app.context.location.hash, '#/o/r/main/s1')
  }
})

test('the card of a main checkout page names the checkout', async () => {
  const { app } = await sessionItemApp([{ ...worktreeSession, worktree: mainPath }], () => response(JSON.stringify(linkedRepos)))
  const card = () => app.elements.get('worktree-card').innerHTML

  assert.equal(textOf(card()), 'o/r o/r/main main checkout')
  assert.doesNotMatch(card(), /data-action/)
})

test('o on a session with a trailing slash opens the GitHub link of the listed worktree', async () => {
  const sessions = [{ ...worktreeSession, worktree: `${worktreePath}/` }]
  const { app, posts } = await sessionItemApp(sessions, () => response(JSON.stringify(linkedRepos)))

  assert.ok(press(app, 'o'))
  await settle()
  assert.deepEqual(plain(app.window.opened), [[repoUrl, '_blank', 'noopener']])
  assert.deepEqual(posts, [])
  assert.equal(app.context.location.hash, '#/o/r/main/s1')
})

test('the session strip holds no button', async () => {
  const app = await sessionPageApp()

  assert.doesNotMatch(app.elements.get('session-card').innerHTML, /data-action=/)
})

test('the session strip marks a finalized session', async () => {
  const app = await sessionPageApp({ ...worktreeSession, stage: 'done', finalized: true })

  assert.equal(textOf(app.elements.get('session-card').innerHTML), 'build default done finalized')
})

test('the PRs page card holds no button and the page has no name field or GitHub pop-up', async () => {
  const app = await prsApp(prPageRepos, prsJson(prList))

  assert.doesNotMatch(app.elements.get('pr-card').innerHTML, /<button|data-action=/)
  assert.doesNotMatch(html, /id="modal-input"|id="github-popup"/)
})

test('the page has no jump pop-up, and Shift+Cmd+B, Shift+Cmd+E, Shift+Cmd+W and Cmd+B do nothing', async () => {
  const app = await reposApp(selectRepos)

  for (const key of ['b', 'e', 'w']) assert.equal(press(app, key, { metaKey: true, shiftKey: true }), false, key)
  assert.equal(press(app, 'b', cmd), false)
  assert.equal(app.context.location.hash, '#/')
  assert.doesNotMatch(html, /id="jump"/)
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

test('the Everywhere shortcuts list only the shortcuts and the text size keys', () => {
  const app = dashboard()
  app.context.location.hash = '#/'
  press(app, '?', { shiftKey: true })

  assert.match(shortcutsText(app), /^Everywhere \? Show or hide the shortcuts ⌘= ⌘- Make the text of the shown tab bigger or smaller Filter field /)
})

test('a GitHub route is no page of its own', () => {
  const app = dashboard()

  assert.notEqual(app.run('parseRoute("#/github/%2Fa%2Ffeature").kind'), 'github')
})

test('opening a worktree with a session shows its first session item', async () => {
  const { app } = await worktreeApp(worktreePath, [sessionAt('s1', worktreePath), sessionAt('s2', worktreePath)])
  assert.equal(app.context.location.hash, '#/o/r/main/s1')

  navigate(app, '#/')
  navigate(app, worktreeHashOf(worktreePath))
  assert.equal(app.context.location.hash, '#/o/r/main/s1')
  await settle()
  assert.deepEqual(currentBarLinks(app), ['#/o/r/main/s1'])

  navigate(app, '#/o/r/main/s2')
  await settle()
  navigate(app, worktreeHashOf(worktreePath))
  assert.equal(app.context.location.hash, '#/o/r/main/s1')
})

test('opening a worktree with no session shows the no sessions line', async () => {
  const { app } = await worktreeApp()

  navigate(app, '#/')
  navigate(app, worktreeHashOf(worktreePath))
  assert.equal(app.context.location.hash, worktreeHashOf(worktreePath))
  assert.deepEqual(barLinks(app), [])
  assert.match(app.elements.get('page').innerHTML, /<p class="empty">no sessions<\/p>/)
})

test('the bar keys do nothing under an overlay or in the editor', async () => {
  const { app } = await worktreeApp(worktreePath, [sessionAt('s1', worktreePath), sessionAt('s2', worktreePath)])
  const start = app.context.location.hash
  const view = { closest: (selector) => (selector === '#view' ? {} : null) }

  app.run('tell("Done.")')
  assert.equal(pressStep(app, 'next'), false)
  closeModal(app, 'ok')

  press(app, '?', { shiftKey: true })
  assert.equal(pressStep(app, 'next'), false)
  press(app, '?', { shiftKey: true })

  app.run('editing = {}')
  assert.equal(pressStep(app, 'next', view), false)
  assert.equal(app.context.location.hash, start)

  app.run('editing = null')
  assert.ok(pressStep(app, 'next'))
  assert.notEqual(app.context.location.hash, start)
})

test('the zoom keys step the board font on the home page', () => {
  const app = dashboard({ hash: '#/' })

  assert.ok(press(app, '=', { metaKey: true }))
  assert.equal(app.run('fontSize'), 19)
})

test('the shortcuts dialog has no Repos, Sessions, Terminals or Pop-up section', () => {
  const app = dashboard()

  assert.deepEqual(plain(app.run('SHORTCUTS.filter((section) => ["Repos", "Sessions", "Terminals", "Pop-up"].includes(section.title))')), [])
})
