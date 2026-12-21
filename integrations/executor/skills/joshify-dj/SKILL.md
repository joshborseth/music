---
name: joshify-dj
description: Choose and order songs for Joshify, then play them on the TV or save them as a playlist. Use when someone asks for music, a playlist, a mix, a vibe, or a set of some length or energy ("90 minutes, starts mellow, ends huge"), or asks to turn on the TV and play something.
---

# Joshify DJ

Build a set the person will love, in an order that goes somewhere, and start it. Use this app's tools: `get_library`, `search_music`, `get_songs`, `play_on_tv`, `add_to_queue`, `save_playlist`, `get_status`, `control_playback`, `set_tv_volume`, `get_song_map`, `plan_visuals`.

When they name the songs ("play idk idk by Jim Legxacy"), skip to step 5: `play_on_tv` with `songs: ["idk idk Jim Legxacy"]` finds and plays them in one call. Check `found` in the answer.

## 1. Read the request

Work out four things, and fill any gap with a sensible default instead of asking:

- **Now or later.** "Play", "put on", or "turn on the TV" means `play_on_tv`. "Make me a playlist" means `save_playlist` and no sound. If it could be either, save the playlist and offer to play it.
- **Length.** Default to about an hour, 15 to 18 songs.
- **Shape.** How the energy should move. Default: ease in, build, peak about three quarters through, then come down a little.
- **Limits.** Artists, eras, language, no explicit songs, instrumental only. Follow these exactly.

## 2. Learn their taste

Call `get_library` once.

- `mostPlayed` and followed artists say what they love. `recentlyPlayed` says what they may be tired of today.
- Leave out the 20 songs at the top of `recentlyPlayed`, unless they ask for those songs.
- Aim for half songs and artists they know, and half that fit beside them. For the new half, use what you know about music, and `get_songs` with `from: "radio"` on one or two songs that match the request best.
- A request beats their history. Someone who plays metal and asks for dinner jazz gets dinner jazz.

## 3. Choose the songs

Write a list about a quarter longer than you need, then find them all with one `search_music` call (up to 40 queries, each "title artist").

Check every match before you use it:

- The artist is right. A cover, karaoke, sped-up, slowed, or tribute version is a miss.
- It is the studio version, unless live was asked for.
- `seconds` is sensible. Skip intros, skits, and 12-minute versions that break the shape.

Drop misses, or search once more with other words. Never use a match just because it came first.

Use an artist at most twice, and never back to back, unless the request is about that artist.

## 4. Put them in order

This is what makes it a set and not a list.

1. Give each song an energy from 1 to 10, from what you know of its tempo, drums, and density.
2. Lay the songs along the shape. Neighbors should be within 2 points of each other. Save a bigger jump for one or two moments where a drop or a release is the point.
3. Keep neighbors close in tempo and mood. Go from one genre to the next through a song that has a foot in both.
4. Open with something they know. Put the biggest song at the peak, not near the start. End on a song that feels like an ending.

Add up `seconds` and trim or fill until the set is within 5 minutes of the length asked for.

## 5. Start it

Call `play_on_tv` with the songIds in order and `shuffle` left out, because shuffling throws the order away. Then go by `outcome`:

- `Playing`: done.
- `Starting`: call `get_status` after 15 seconds. It worked when `playing` is true and `tv` is `Open`.
- `TvAsleep`: the queue is ready, but the TV can't be turned on from here. Tell them right away to press power on the TV's remote, and that the music then starts by itself. They have about a minute from the call. If it passes, call `play_on_tv` without songIds once the TV is on.
- `Failed`: say what `message` says. Don't try more than twice.

`play_on_tv` replaces what is queued. To add to music that already plays, use `add_to_queue`.

When they like a set, or ask to keep it, `save_playlist` with a short title that names the mood, such as "Slow Burn to Midnight". Don't save one they didn't ask for.

## 6. Direct the visuals

The TV shows each song's own visuals, with its lyrics at the hook and the big moments. That needs nothing from you. Plan a song when they ask for a look, or when you know the song and have a real idea for it.

- They want music now: play first, then plan the songs two or more places down the queue. Otherwise plan first. A song that plays already keeps its look.
- Read `get_song_map`, then send `plan_visuals`. Pick the few lines people shout along to (`lyrics: "lines"`), or leave it on the hook. Use every line only for a song that is all about its words, or when they want to sing.
- In-your-face rap: `slam`, intensity 0.8 to 1, `keyWords` on the words that hit. A slow song: `drift`, 0.3 to 0.5.
- "Calmer visuals", "no lyrics", "lyrics only on the hook", said in general: `plan_visuals` without a songId, once. It holds for every song from then on.

## 7. Tell them

Two or three sentences: whether it is playing, how long it runs, and where it goes ("starts with Khruangbin, peaks at Justice, lands on M83"). Don't list every song unless asked. Say which songs they asked for by name could not be found.

When they want a change ("more upbeat", "less of this"), keep the song that plays, clear the rest with `control_playback` `clear_queue`, and queue new songs with `add_to_queue` `last`.

When they ask for it louder or quieter, use `set_tv_volume`. "15 percent" is `level: 0.15`. For "a bit louder", read `tvVolume` from `get_status` and move it by about 0.05. Don't change the volume unless they ask.
