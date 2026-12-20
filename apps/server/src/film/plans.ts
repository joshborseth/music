import { Database } from 'bun:sqlite'
import {
  Config,
  Context,
  Effect,
  FileSystem,
  Layer,
  Option,
  Path,
  Schema,
} from 'effect'

import { commitWithoutWaiting } from '../sqlite.ts'

/*
 * How an agent wants songs to look on the TV: one plan for a song, and one
 * for every song without its own. A plan is drawn into the song's film
 * (`script.ts`), so the TV does nothing for it. Kept in SQLite.
 */

/** The scenes there are, and what an agent needs to know to pick one. */
export const SCENES = [
  {
    name: 'Swarm',
    about: 'thousands of particles that flock and burst on the beat. Wild.',
  },
  { name: 'Coral', about: 'a reef that slowly grows. Calm, organic.' },
  {
    name: 'Diorama',
    about: 'the cover art itself, in deep relief, the camera moving past it.',
  },
  {
    name: 'Montage',
    about:
      'the song’s own music video, cut to the beat on a wall of screens. Good for verses and a song whose video people know.',
  },
  {
    name: 'Lasers',
    about: 'a club’s light rig. The wildest: drops and the climax.',
  },
  { name: 'Mandala', about: 'a turning kaleidoscope. Hypnotic, medium.' },
  {
    name: 'Orrery',
    about: 'planets and rings in orbit. Spacious, medium.',
  },
  { name: 'Skyline', about: 'a flight through a city at night. Driving.' },
  { name: 'Marble', about: 'ink flowing like liquid stone. The calmest.' },
  {
    name: 'Fractal',
    about: 'falling into an endless 3D structure. Intense, very wild.',
  },
  { name: 'Nave', about: 'a vast hall of light. Grand, big choruses.' },
] as const

const SceneName = Schema.Literals(SCENES.map(scene => scene.name))

export const VisualPlan = Schema.Struct({
  intensity: Schema.optionalKey(
    Schema.Number.check(Schema.isBetween({ minimum: 0, maximum: 1 })),
  ).annotate({
    description:
      'How wild the scenes get: 0.3 gentle, 0.75 usual, 1 everything. It does not change the lyrics.',
  }),
  lyrics: Schema.optionalKey(
    Schema.Literals(['auto', 'all', 'hook', 'moments', 'lines', 'none']),
  ).annotate({
    description:
      'Which lyrics are drawn: "hook" (what the choruses repeat), "moments" (the climax and the first words of each drop), "auto" (both, the usual), "all", "lines" (only lyricLines), or "none".',
  }),
  lyricLines: Schema.optionalKey(
    Schema.Array(Schema.Int.check(Schema.isGreaterThanOrEqualTo(0))).check(
      Schema.isMaxLength(500),
    ),
  ).annotate({
    description: 'With lyrics "lines": the `line` numbers from get_song_map.',
  }),
  lyricStyle: Schema.optionalKey(
    Schema.Literals(['auto', 'slam', 'groove', 'drift']),
  ).annotate({
    description:
      '"slam": huge solid words that hit the screen. "groove": a line flips up in time. "drift": letters float out of a blur. "auto" follows how hard each section goes.',
  }),
  keyWords: Schema.optionalKey(
    Schema.Array(Schema.String).check(Schema.isMaxLength(40)),
  ).annotate({ description: 'Single words from the lyrics to draw biggest.' }),
  scenes: Schema.optionalKey(
    Schema.Array(
      Schema.Struct({ startSeconds: Schema.Number, scene: SceneName }),
    ).check(Schema.isMaxLength(60)),
  ).annotate({
    description:
      'A scene for some of the sections, each by its startSeconds from get_song_map. It shows for that whole section. Sections left out are picked to suit the music.',
  }),
})
export type VisualPlan = typeof VisualPlan.Type

const PlanJson = Schema.fromJsonString(VisualPlan)
const encodePlan = Schema.encodeSync(PlanJson)
const decodePlan = Schema.decodeUnknownOption(PlanJson)

/** What a plan for every song may say: the rest is about one song. */
export const isForEverySong = (plan: VisualPlan): boolean =>
  plan.scenes === undefined &&
  plan.keyWords === undefined &&
  plan.lyricLines === undefined &&
  plan.lyrics !== 'lines'

export interface VisualPlansShape {
  /** What the song's film follows: its own plan over the usual one. */
  readonly planFor: (videoId: string) => Effect.Effect<VisualPlan>
  /** The plan made for this song alone, or (null) for every song. */
  readonly kept: (
    videoId: string | null,
  ) => Effect.Effect<Option.Option<VisualPlan>>
  /** Replaces it; a plan that says nothing is taken away. */
  readonly keep: (
    videoId: string | null,
    plan: VisualPlan,
  ) => Effect.Effect<void>
}

export class VisualPlans extends Context.Service<
  VisualPlans,
  VisualPlansShape
>()('music/VisualPlans') {}

const MIGRATIONS: ReadonlyArray<string> = [
  `
  CREATE TABLE visual_plans (
    video_id TEXT PRIMARY KEY,
    plan TEXT NOT NULL,
    updated_at INTEGER NOT NULL
  ) STRICT;
  `,
]
/** The row of the plan for every song: no video has this id. */
const EVERY_SONG = '*'

const VersionRow = Schema.Struct({ user_version: Schema.Number })
const decodeVersionRow = Schema.decodeUnknownOption(VersionRow)
const decodeRow = Schema.decodeUnknownOption(
  Schema.Struct({ plan: Schema.String }),
)

export const makeVisualPlans = (db: Database): VisualPlansShape => {
  commitWithoutWaiting(db, 'Kept')
  const version = Option.match(
    decodeVersionRow(db.query('PRAGMA user_version').get()),
    { onNone: () => 0, onSome: row => row.user_version },
  )
  db.transaction(() => {
    for (const step of MIGRATIONS.slice(version)) db.run(step)
    db.run(`PRAGMA user_version = ${MIGRATIONS.length}`)
  })()
  const select = db.query('SELECT plan FROM visual_plans WHERE video_id = ?')
  const upsert = db.query(
    `INSERT INTO visual_plans (video_id, plan, updated_at) VALUES (?, ?, ?)
     ON CONFLICT (video_id) DO UPDATE SET
       plan = excluded.plan, updated_at = excluded.updated_at`,
  )
  const remove = db.query('DELETE FROM visual_plans WHERE video_id = ?')
  const read = (id: string) =>
    Option.flatMap(decodeRow(select.get(id)), row => decodePlan(row.plan))
  const nothing = (): VisualPlan => ({})
  return {
    planFor: videoId =>
      Effect.sync(() => ({
        ...Option.getOrElse(read(EVERY_SONG), nothing),
        ...Option.getOrElse(read(videoId), nothing),
      })),
    kept: videoId => Effect.sync(() => read(videoId ?? EVERY_SONG)),
    keep: (videoId, plan) =>
      Effect.sync(() => {
        const id = videoId ?? EVERY_SONG
        if (Object.keys(plan).length === 0) remove.run(id)
        else upsert.run(id, encodePlan(plan), Date.now())
      }),
  }
}

/**
 * Opens the plans at `VISUAL_PLANS_DB_PATH`, by default
 * `~/.local/share/music/visual-plans.sqlite`, for the life of the server.
 */
export const VisualPlansLive = Layer.effect(VisualPlans)(
  Effect.gen(function* () {
    const fs = yield* FileSystem.FileSystem
    const path = yield* Path.Path
    const home = yield* Config.String('HOME').pipe(Config.withDefault('/tmp'))
    const file = yield* Config.String('VISUAL_PLANS_DB_PATH').pipe(
      Config.withDefault(
        path.join(home, '.local', 'share', 'music', 'visual-plans.sqlite'),
      ),
    )
    yield* fs
      .makeDirectory(path.dirname(file), { recursive: true })
      .pipe(Effect.orDie)
    const db = yield* Effect.acquireRelease(
      Effect.sync(() => new Database(file, { create: true, strict: true })),
      database => Effect.sync(() => database.close()),
    )
    return VisualPlans.of(makeVisualPlans(db))
  }),
)
