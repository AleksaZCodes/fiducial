import { describe, it, before } from 'node:test'
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { cpSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { createRegistry } from '../dist/index.js'
import { DeclarationError, loadDeclaredAssets, readPublicKey, verifyDeclaredDir } from '../dist/verify.js'

const repo = fileURLToPath(new URL('../../..', import.meta.url))
let dir
let key

before(() => {
  dir = mkdtempSync(join(tmpdir(), 'fid-declared-'))
  const run = spawnSync('cargo', ['run', '-q', '-p', 'fiducial-declare', '--example', 'fixture', '--', dir], {
    cwd: repo,
    encoding: 'utf8',
  })
  assert.equal(run.status, 0, run.stderr)
  key = readPublicKey(join(dir, 'signing-key.pub.json'))
})

const copy = () => {
  const target = mkdtempSync(join(tmpdir(), 'fid-declared-copy-'))
  cpSync(join(dir, 'declared'), target, { recursive: true })
  return target
}

describe('declarations signed by the Rust gate are verified by the CMS ingest', () => {
  it('verifies every declared asset', () => {
    const report = verifyDeclaredDir(join(dir, 'declared'), key)
    assert.deepEqual(report.failures, [])
    assert.deepEqual(report.verified.map((m) => m.id), ['hero', 'terms'])
  })

  it('loads the signed descriptors into a registry and renders them', () => {
    const registry = createRegistry(loadDeclaredAssets(join(dir, 'declared'), key))
    assert.match(registry.html('hero'), /alt="A fiducial marker"/)
    assert.match(registry.html('terms'), /\/assets\/terms\/terms\.pdf/)
  })

  it('refuses a tampered file', () => {
    const root = copy()
    writeFileSync(join(root, 'hero', 'hero.png'), 'swapped')
    assert.throws(() => loadDeclaredAssets(root, key), (e) => e instanceof DeclarationError && e.code === 'hash-mismatch:hero.png')
  })

  it('refuses a tampered manifest', () => {
    const root = copy()
    const path = join(root, 'terms', 'manifest.json')
    writeFileSync(path, readFileSync(path, 'utf8').replace('"Terms"', '"Other"'))
    assert.throws(() => loadDeclaredAssets(root, key), (e) => e.code === 'signature-invalid')
  })

  it('refuses a file nobody signed', () => {
    const root = copy()
    writeFileSync(join(root, 'hero', 'extra.png'), 'x')
    assert.throws(() => loadDeclaredAssets(root, key), (e) => e.code === 'unlisted-file:extra.png')
  })

  it('refuses an asset with no declaration', () => {
    const root = copy()
    writeFileSync(join(root, 'loose.png'), 'x')
    const report = verifyDeclaredDir(root, key)
    assert.deepEqual(report.failures.map((f) => [f.id, f.code]), [['loose.png', 'unsigned-asset']])
  })

  it('refuses a different key', () => {
    const other = { ...key, key_id: '0000000000000000' }
    assert.throws(() => loadDeclaredAssets(join(dir, 'declared'), other), (e) => e.code === 'signature-invalid' || e.code === 'key-mismatch')
  })
})
