import type { Database } from 'bun:sqlite'

/*
 * `bun:sqlite` runs on the server's one thread, the one that also sends the
 * TV its audio, its film, and what the remote does. SQLite's default has
 * every commit wait for the disk, and this machine's SSD can take a second
 * or two to answer that, which stopped everything for as long: the TV's film
 * fell out of step whenever a song's analysis was saved. So no commit waits
 * here.
 */

/** What a power cut may cost a database. */
export type Durability =
  /** Its last few changes, but never the database: for what people made. */
  | 'Kept'
  /** All of it, at worst: for what can be worked out again. */
  | 'Cache'

/** Sets a database up so that its commits don't wait for the disk. */
export const commitWithoutWaiting = (
  db: Database,
  durability: Durability,
): void => {
  db.run('PRAGMA journal_mode = WAL')
  // NORMAL waits only as the log is folded back into the database, once
  // every thousand pages; OFF never does.
  db.run(`PRAGMA synchronous = ${durability === 'Kept' ? 'NORMAL' : 'OFF'}`)
}
