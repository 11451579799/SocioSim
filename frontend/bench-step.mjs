// Node 22.18+. Run from the repository root with a release binary and,
// optionally, an older binary as the full-history reference.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { createServer } from 'node:net'
import { resolve } from 'node:path'
import { getState, post, stepFrom } from './src/lib/api.ts'

const [current, original = current] = process.argv.slice(2)
assert(current, 'Usage: node frontend/bench-step.mjs <sim-web> [original-sim-web]')
const nativeFetch = globalThis.fetch

async function measure(binary, incremental) {
  // Never touch a running workbench or its saves.
  const probe = createServer().listen(0, '127.0.0.1')
  await once(probe, 'listening')
  const { port } = probe.address()
  await new Promise(done => probe.close(done))
  const server = spawn(resolve(binary), [], {
    env: { ...process.env, SOCIO_SIM_WEB_PORT: String(port), SOCIO_SIM_WEB_BIND: '127.0.0.1' },
    windowsHide: true,
    stdio: ['ignore', 'pipe', 'inherit'],
  })
  let bytes = 0
  globalThis.fetch = async (path, options) => {
    const response = await nativeFetch(new URL(path, `http://127.0.0.1:${port}`), options)
    bytes = Number(response.headers.get('content-length'))
    return response
  }
  try {
    await Promise.race([
      once(server.stdout, 'data', { signal: AbortSignal.timeout(30_000) }),
      once(server, 'exit').then(([code]) => { throw new Error(`Server exited (${code})`) }),
    ])
    let state = await getState()
    if (incremental) assert(state.history_cursor, 'The current binary lacks step cursors')
    const results = []
    for (const start of [24, 240, 960]) {
      while (state.tick < start) state = await stepFrom(state, Math.min(240, start - state.tick))
      const samples = []
      let totalBytes = 0
      for (let i = 1; i <= 51; i++) {
        const before = performance.now()
        const next = incremental ? await stepFrom(state, 1) : await post('/api/step', { ticks: 1 })
        samples.push(performance.now() - before)
        assert(bytes > 0, 'Response is missing Content-Length')
        totalBytes += bytes
        assert.equal(next.tick, start + i)
        assert.equal(next.report_history.length, next.tick)
        assert.equal(next.ledger.net_financial_assets_raw, '0')
        if (incremental) assert.equal(next.report_history[0], state.report_history[0])
        state = next
      }
      const { history_cursor, ...snapshot } = state
      results.push({ start, ms: samples.sort((a, b) => a - b)[25], bytes: totalBytes / samples.length, snapshot })
    }
    return results
  } finally {
    globalThis.fetch = nativeFetch
    server.kill()
  }
}

const full = await measure(original, false)
const delta = await measure(current, true)
console.table(full.map(({ start, ms, bytes, snapshot }, i) => {
  const after = delta[i]
  assert.deepEqual(after.snapshot, snapshot)
  return {
    start, fullMedianMs: ms.toFixed(3), deltaMedianMs: after.ms.toFixed(3),
    speedup: (ms / after.ms).toFixed(1), fullMeanBytes: Math.round(bytes), deltaMeanBytes: Math.round(after.bytes),
  }
}))
