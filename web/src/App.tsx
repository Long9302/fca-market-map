import { useEffect, useState } from 'react'

type Health = { status: 'loading' } | { status: 'ok'; body: string } | { status: 'error'; message: string }

function App() {
  const [health, setHealth] = useState<Health>({ status: 'loading' })

  useEffect(() => {
    fetch('/api/health')
      .then(async (res) => {
        const body = await res.text()
        if (!res.ok) throw new Error(`HTTP ${res.status}: ${body}`)
        setHealth({ status: 'ok', body })
      })
      .catch((err: unknown) => setHealth({ status: 'error', message: String(err) }))
  }, [])

  return (
    <main>
      <h1>fca-market-map</h1>
      <p>
        API health:{' '}
        {health.status === 'loading' && 'checking…'}
        {health.status === 'ok' && <strong>{health.body}</strong>}
        {health.status === 'error' && <span className="error">{health.message}</span>}
      </p>
    </main>
  )
}

export default App
