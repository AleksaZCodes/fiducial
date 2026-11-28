import { createHash, createPublicKey, verify } from 'node:crypto'
import { readFileSync, readdirSync, statSync } from 'node:fs'
import { join, basename } from 'node:path'
import type { Asset } from './model.js'

export interface PublicKeyFile {
  algorithm: string
  key_id: string
  public_key: string
}

export interface FileEntry {
  name: string
  sha256: string
  bytes: number
}

export interface DeclarationManifest {
  version: number
  id: string
  title: string
  disposition: 'preview' | 'public'
  tool_version: string
  key_id: string
  files: FileEntry[]
}

export class DeclarationError extends Error {
  readonly code: string
  readonly id: string
  constructor(code: string, id: string) {
    super(`${id}: ${code}`)
    this.name = 'DeclarationError'
    this.code = code
    this.id = id
  }
}

const SPKI_PREFIX = Buffer.from('302a300506032b6570032100', 'hex')
const SAFE = /^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$/
const MANIFEST = 'manifest.json'
const SIGNATURE = 'manifest.sig'

const sha256 = (data: Uint8Array): string => createHash('sha256').update(data).digest('hex')

export function readPublicKey(path: string): PublicKeyFile {
  let parsed: PublicKeyFile
  try {
    parsed = JSON.parse(readFileSync(path, 'utf8'))
  } catch {
    throw new DeclarationError('public-key-invalid', basename(path))
  }
  const raw = Buffer.from(parsed.public_key ?? '', 'hex')
  if (parsed.algorithm !== 'ed25519' || raw.length !== 32 || sha256(raw).slice(0, 16) !== parsed.key_id) {
    throw new DeclarationError('public-key-invalid', basename(path))
  }
  return parsed
}

export function verifyDeclaration(dir: string, key: PublicKeyFile): DeclarationManifest {
  const id = basename(dir)
  let body: Buffer
  try {
    body = readFileSync(join(dir, MANIFEST))
  } catch {
    throw new DeclarationError('manifest-missing', id)
  }
  let signature: Buffer
  try {
    signature = Buffer.from(readFileSync(join(dir, SIGNATURE), 'utf8').trim(), 'hex')
  } catch {
    throw new DeclarationError('signature-missing', id)
  }
  const publicKey = createPublicKey({
    key: Buffer.concat([SPKI_PREFIX, Buffer.from(key.public_key, 'hex')]),
    format: 'der',
    type: 'spki',
  })
  if (signature.length !== 64 || !verify(null, body, publicKey, signature)) {
    throw new DeclarationError('signature-invalid', id)
  }
  let manifest: DeclarationManifest
  try {
    manifest = JSON.parse(body.toString('utf8'))
  } catch {
    throw new DeclarationError('manifest-unreadable', id)
  }
  if (manifest.version !== 1 || !Array.isArray(manifest.files)) {
    throw new DeclarationError('manifest-unreadable', id)
  }
  if (manifest.key_id !== key.key_id) throw new DeclarationError('key-mismatch', id)
  if (manifest.disposition !== 'public' && manifest.disposition !== 'preview') {
    throw new DeclarationError('disposition-private', id)
  }
  if (manifest.id !== id) throw new DeclarationError('id-mismatch', id)

  const listed = new Set<string>()
  for (const entry of manifest.files) {
    if (!SAFE.test(entry.name) || entry.name === MANIFEST || entry.name === SIGNATURE) {
      throw new DeclarationError('unsafe-name', id)
    }
    let bytes: Buffer
    try {
      bytes = readFileSync(join(dir, entry.name))
    } catch {
      throw new DeclarationError(`file-missing:${entry.name}`, id)
    }
    if (sha256(bytes) !== entry.sha256 || bytes.length !== entry.bytes) {
      throw new DeclarationError(`hash-mismatch:${entry.name}`, id)
    }
    listed.add(entry.name)
  }
  for (const name of readdirSync(dir)) {
    if (name !== MANIFEST && name !== SIGNATURE && !listed.has(name)) {
      throw new DeclarationError(`unlisted-file:${name}`, id)
    }
  }
  return manifest
}

export interface DeclaredReport {
  verified: DeclarationManifest[]
  failures: DeclarationError[]
}

export function verifyDeclaredDir(root: string, key: PublicKeyFile): DeclaredReport {
  const report: DeclaredReport = { verified: [], failures: [] }
  let names: string[]
  try {
    names = readdirSync(root).sort()
  } catch {
    return report
  }
  for (const name of names) {
    if (name === '.gitkeep') continue
    const path = join(root, name)
    if (!statSync(path).isDirectory()) {
      report.failures.push(new DeclarationError('unsigned-asset', name))
      continue
    }
    try {
      report.verified.push(verifyDeclaration(path, key))
    } catch (err) {
      if (err instanceof DeclarationError) report.failures.push(err)
      else throw err
    }
  }
  return report
}

export function loadDeclaredAssets(root: string, key: PublicKeyFile): Asset[] {
  const report = verifyDeclaredDir(root, key)
  if (report.failures.length > 0) throw report.failures[0]
  return report.verified.map((manifest) => {
    const descriptor = JSON.parse(readFileSync(join(root, manifest.id, 'asset.json'), 'utf8')) as Asset
    if (descriptor.id !== manifest.id) throw new DeclarationError('descriptor-id-mismatch', manifest.id)
    return descriptor
  })
}
