import { Option, Schema } from 'effect'

import { Karaoke } from '@music/shared'

import { makeBatch, makeListener, noteName } from './listen'

/*
 * The Sing page (`/sing/`): the phone as the singer's mic for the TV's
 * Karaoke mode. It isn't part of the Foldkit app: it only listens, works
 * out the singer's pitch (`listen.ts`), and sends the numbers to the
 * server (`apps/server/src/karaoke/mic.ts`), which passes them to the TV.
 * The mic needs a secure page, so it is opened at the home network's
 * HTTPS address the TV's code points to.
 */

const READ_EVERY_MS = 30
const SEND_EVERY_MS = 100
const NAME_KEY = 'joshify-singer'
const RECONNECT_MS = [500, 1000, 2000, 5000] as const

const decodeStatus = Schema.decodeUnknownOption(
  Schema.fromJsonString(Schema.toCodecJson(Karaoke.MicStatus)),
)
const encodeMessage = Schema.encodeSync(
  Schema.fromJsonString(Schema.toCodecJson(Karaoke.MicMessage)),
)

const element = <T extends HTMLElement>(id: string, kind: new () => T): T => {
  const found = document.getElementById(id)
  if (!(found instanceof kind)) throw new Error(`The page has no #${id}`)
  return found
}

const nameInput = element('name', HTMLInputElement)
const micButton = element('mic', HTMLButtonElement)
const micLabel = element('mic-label', HTMLSpanElement)
const noteText = element('note', HTMLDivElement)
const levelBar = element('level', HTMLDivElement)
const statusText = element('status', HTMLParagraphElement)

const readName = (): string => {
  try {
    return localStorage.getItem(NAME_KEY) ?? ''
  } catch {
    return ''
  }
}
nameInput.value = readName()

const singer = () => nameInput.value.trim() || 'Singer'

const say = (text: string) => {
  statusText.textContent = text
}

// THE SOCKET

let socket: WebSocket | null = null
let failures = 0
let wanted = false

const send = (message: Karaoke.MicMessage) => {
  if (socket?.readyState === WebSocket.OPEN) socket.send(encodeMessage(message))
}

const connect = () => {
  const scheme = location.protocol === 'https:' ? 'wss:' : 'ws:'
  const opened = new WebSocket(`${scheme}//${location.host}${Karaoke.MIC_PATH}`)
  socket = opened
  opened.addEventListener('open', () => {
    failures = 0
    send({ _tag: 'Hello', name: singer() })
  })
  opened.addEventListener('message', event => {
    if (typeof event.data !== 'string') return
    Option.match(decodeStatus(event.data), {
      onNone: () => {},
      onSome: status => {
        if (status.message !== null) say(status.message)
        else if (!status.tvListening)
          say('The TV isn’t listening: turn on Karaoke mode on the TV.')
        else say('The TV hears you. Sing along!')
      },
    })
  })
  opened.addEventListener('close', () => {
    if (socket !== opened) return
    socket = null
    if (!wanted) return
    say('Reconnecting to the TV…')
    const wait =
      RECONNECT_MS[Math.min(failures, RECONNECT_MS.length - 1)] ?? 5000
    failures++
    setTimeout(() => {
      if (wanted && socket === null) connect()
    }, wait)
  })
}

// THE MIC

let stopMic: (() => void) | null = null

const startMic = async () => {
  const stream = await navigator.mediaDevices.getUserMedia({
    audio: {
      echoCancellation: false,
      noiseSuppression: false,
      autoGainControl: false,
    },
  })
  const context = new AudioContext()
  const source = context.createMediaStreamSource(stream)
  const analyser = context.createAnalyser()
  analyser.fftSize = 4096
  analyser.smoothingTimeConstant = 0
  source.connect(analyser)
  const buffer = new Float32Array(analyser.fftSize)
  const listener = makeListener(context.sampleRate)
  const batch = makeBatch()
  const reading = setInterval(() => {
    analyser.getFloatTimeDomainData(buffer)
    const heard = listener.listen(buffer)
    batch.add(heard, performance.now())
    noteText.textContent = heard.midi === null ? '' : noteName(heard.midi)
    levelBar.style.width = `${Math.round(heard.level * 100)}%`
  }, READ_EVERY_MS)
  const sending = setInterval(() => {
    const samples = batch.take(performance.now())
    if (samples.length > 0) send({ _tag: 'Pitch', samples })
  }, SEND_EVERY_MS)
  // Keep the screen on, so the phone keeps listening.
  const lock = await navigator.wakeLock?.request('screen').catch(() => null)
  stopMic = () => {
    clearInterval(reading)
    clearInterval(sending)
    stream.getTracks().forEach(track => track.stop())
    void context.close()
    void lock?.release()
    noteText.textContent = ''
    levelBar.style.width = '0%'
  }
}

const setOn = (on: boolean) => {
  micButton.dataset['on'] = String(on)
  micLabel.textContent = on ? 'Stop singing' : 'Start singing'
}

micButton.addEventListener('click', () => {
  if (wanted) {
    wanted = false
    stopMic?.()
    stopMic = null
    socket?.close()
    socket = null
    setOn(false)
    say(
      'Hold your phone near your mouth, like a mic. The TV scores how well you hit the notes.',
    )
    return
  }
  try {
    localStorage.setItem(NAME_KEY, nameInput.value.trim())
  } catch {
    // Private browsing: the name just isn't kept.
  }
  wanted = true
  setOn(true)
  say('Asking for the mic…')
  startMic().then(
    () => {
      if (!wanted) {
        stopMic?.()
        return
      }
      connect()
    },
    () => {
      wanted = false
      setOn(false)
      say(
        'The mic isn’t allowed. Allow it for this page in your browser’s settings, and try again.',
      )
    },
  )
})

nameInput.addEventListener('change', () => {
  if (wanted) send({ _tag: 'Hello', name: singer() })
})
