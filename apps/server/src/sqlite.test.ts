import { Database } from 'bun:sqlite'
import { describe, expect, test } from 'bun:test'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

import { type Durability, commitWithoutWaiting } from './sqlite.ts'

const settingsOf = (durability: Durability) => {
  const dir = mkdtempSync(join(tmpdir(), 'joshify-sqlite-'))
  const db = new Database(join(dir, 'test.sqlite'), { create: true })
  try {
    commitWithoutWaiting(db, durability)
    return {
      journal: db.query('PRAGMA journal_mode').values()[0]?.[0],
      synchronous: db.query('PRAGMA synchronous').values()[0]?.[0],
    }
  } finally {
    db.close()
    rmSync(dir, { recursive: true })
  }
}

describe('commitWithoutWaiting', () => {
  test('what people made survives a power cut, without a wait per commit', () => {
    expect(settingsOf('Kept')).toEqual({ journal: 'wal', synchronous: 1 })
  })

  test('a cache never waits', () => {
    expect(settingsOf('Cache')).toEqual({ journal: 'wal', synchronous: 0 })
  })
})
