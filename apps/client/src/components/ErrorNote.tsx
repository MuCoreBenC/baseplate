import { AlertTriangle, X } from 'lucide-react'
import { useState } from 'react'

type Props = {
  message: string
  code?: string
  detail?: string | null
  onClose: () => void
}

export default function ErrorNote({ message, code, detail, onClose }: Props) {
  const [copied, setCopied] = useState(false)

  const copy = () => {
    const text = [message, code, detail].filter(Boolean).join(' / ')
    navigator.clipboard
      .writeText(text)
      .then(() => {
        setCopied(true)
        window.setTimeout(() => setCopied(false), 1600)
      })
      .catch(() => setCopied(false))
  }

  return (
    <div className="mt-5 flex items-start gap-3 rounded-xl border border-bad/25 bg-bad/6 px-4 py-3 animate-rise">
      <AlertTriangle size={16} className="mt-0.5 shrink-0 text-bad" />
      <div className="min-w-0 flex-1">
        <p className="text-[13px] font-medium text-body">
          {message}
          {code && <span className="num ml-2 rounded bg-bad/10 px-1.5 py-0.5 text-[11px] text-bad">{code}</span>}
        </p>
        {detail && <p className="num mt-1 break-all text-[11px] text-muted">{detail}</p>}
      </div>
      <button type="button" onClick={copy} className="shrink-0 rounded px-2 py-0.5 text-[11px] text-muted transition hover:text-body">
        {copied ? '已复制' : '复制'}
      </button>
      <button type="button" onClick={onClose} className="shrink-0 rounded p-1 text-muted transition hover:text-body" aria-label="关闭">
        <X size={14} />
      </button>
    </div>
  )
}
