export interface ServerEvent {
  event: string
  data: string
}

/** Splits a server-sent event stream into events; feed it text as it arrives. */
export function sseParser(onEvent: (e: ServerEvent) => void) {
  let rest = ''
  return (chunk: string) => {
    const blocks = (rest + chunk).replace(/\r\n/g, '\n').split('\n\n')
    rest = blocks.pop() ?? ''
    for (const block of blocks) {
      let event = 'message'
      const data: string[] = []
      for (const line of block.split('\n')) {
        if (line.startsWith('event:')) event = line.slice(6).trim()
        else if (line.startsWith('data:')) data.push(line.slice(5).replace(/^ /, ''))
      }
      // Comments only: a keep-alive.
      if (data.length) onEvent({ event, data: data.join('\n') })
    }
  }
}
