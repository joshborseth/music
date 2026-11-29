import { Schema } from 'effect'

/*
 * The singer's mic: a phone on the home network listens to whoever holds
 * it, works out their pitch itself (`pitch.ts`), and sends only the numbers
 * to the server over a WebSocket (`MIC_PATH`), which passes them on to the
 * TV over its own (`TV_LISTEN_PATH`); the TV scores them against the
 * song's chart. Mirrored by serde types in `apps/tv/src/mic.rs`, with the
 * fixtures in `fixtures/karaoke/`.
 *
 * Neither end shares a clock with the other, so a sample says how long
 * before its message was sent it was heard (`msAgo`), and the TV lines the
 * singing up with the song itself, by how well it fits the chart.
 */

export const MIC_PATH = '/karaoke/mic'
export const TV_LISTEN_PATH = '/tv/karaoke/listen'

/**
 * One reading of the singer: `[msAgo, midi, level]`. `midi` is their pitch
 * (fractional), null when no pitch is clear; `level` how loud, 0 to 1.
 */
export const MicSample = Schema.Tuple([
  Schema.Number,
  Schema.NullOr(Schema.Number),
  Schema.Number,
])
export type MicSample = typeof MicSample.Type

// PHONE → SERVER

/** The first message: who sings. */
export const MicHello = Schema.TaggedStruct('Hello', {
  name: Schema.String,
})

/** What the mic heard since the last message, about ten a second. */
export const MicPitch = Schema.TaggedStruct('Pitch', {
  samples: Schema.Array(MicSample),
})

export const MicMessage = Schema.Union([MicHello, MicPitch])
export type MicMessage = typeof MicMessage.Type

// SERVER → PHONE

/**
 * Whether a TV is listening, and when this phone is not the mic (another
 * phone took over, or it isn't on the home network), why.
 */
export const MicStatus = Schema.TaggedStruct('Status', {
  tvListening: Schema.Boolean,
  message: Schema.NullOr(Schema.String),
})
export type MicStatus = typeof MicStatus.Type

// SERVER → TV

/** Who holds the mic now; null when nobody does. */
export const TvSinger = Schema.TaggedStruct('Singer', {
  name: Schema.NullOr(Schema.String),
})

/** The singer's samples, as the phone sent them. */
export const TvPitch = Schema.TaggedStruct('Pitch', {
  samples: Schema.Array(MicSample),
})

export const TvMicMessage = Schema.Union([TvSinger, TvPitch])
export type TvMicMessage = typeof TvMicMessage.Type
