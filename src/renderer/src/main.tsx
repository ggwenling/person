import { createRoot } from 'react-dom/client'
import { App } from './App'
import './styles.css'

window.addEventListener('keydown', (event) => {
  if (!event.repeat && (event.key === 'F5' || (event.ctrlKey && event.key.toLowerCase() === 'r'))) {
    event.preventDefault()
    window.location.reload()
  }
})

createRoot(document.getElementById('root')!).render(<App />)
