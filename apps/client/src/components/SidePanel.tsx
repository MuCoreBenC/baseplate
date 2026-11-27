import { CheckCircle2, Fingerprint, Hash, Layers, ShieldCheck } from 'lucide-react'
import { shortTime } from '../types'
import type { State, VersionRow } from '../types'

type Props = {
  state: State | null
  active: VersionRow | null
  onApply: () => void
  busy: boolean
}

export default function SidePanel({ state, active, onApply, busy }: Props) {
  const adopted = state?.adopted ?? null
  const applied = state?.active ?? null
  const canApply = adopted !== null && adopted.serial !== applied?.serial

  return (
    <aside className="space-y-4">
      <section className="rounded-xl2 border border-line bg-card p-4 shadow-card">
        <p className="text-[11px] uppercase tracking-[0.14em] text-muted">本机</p>
        <div className="mt-3 flex items-center gap-3">
          <div className={`flex h-9 w-9 items-center justify-center rounded-full ${applied ? 'bg-good/10 text-good' : 'bg-paper text-muted'}`}>
            <CheckCircle2 size={17} />
          </div>
          <div className="min-w-0">
            <p className="text-[13px] font-medium text-body">
              {applied ? `使用中：第 ${applied.serial} 版` : '还没有安装任何版本'}
            </p>
            <p className="num text-[11px] text-muted">
              {applied ? `装于 ${shortTime(applied.appliedAt)} · ${applied.files} 份文件` : '下载之后点「应用」才生效'}
            </p>
          </div>
        </div>
        <div className="mt-3 rounded-lg bg-paper px-3 py-2 text-[11px] text-muted">
          已下载：{adopted ? `第 ${adopted.serial} 版` : '无'} · 下载不等于接受，点「应用」才写进使用中那一份。
        </div>
        <button
          type="button"
          onClick={onApply}
          disabled={!canApply || busy}
          className={`mt-3 w-full rounded-lg px-3 py-2 text-[12px] font-medium transition ${
            canApply && !busy
              ? 'bg-ink text-white hover:bg-[#1c2534]'
              : 'cursor-not-allowed bg-paper text-muted'
          }`}
        >
          {busy ? '应用中…' : canApply ? `应用第 ${adopted?.serial} 版` : '已是最新安装'}
        </button>
      </section>

      <section className="rounded-xl2 border border-line bg-card p-4 shadow-card">
        <p className="text-[11px] uppercase tracking-[0.14em] text-muted">这个版本的四个数</p>
        {active ? (
          <dl className="mt-3 space-y-3">
            <Field icon={<Hash size={13} />} term="预设序号" value={`第 ${active.serial} 版`} hint="一份不可变内容" />
            <Field icon={<Fingerprint size={13} />} term="内容指纹" value={active.revision.slice(0, 12)} hint="改一个字节就变" mono />
            <Field icon={<Layers size={13} />} term="目录标识" value={active.catalogRevision.slice(0, 12)} hint="范围变了它也变" mono />
            <Field
              icon={<ShieldCheck size={13} />}
              term="适用范围"
              value={active.clientVersionRange}
              hint={active.consumable ? '本机可以用' : '本机不适用'}
              mono
            />
          </dl>
        ) : (
          <p className="mt-3 text-[12px] text-muted">点左边任意一行看详情。</p>
        )}
      </section>

      <section className="rounded-xl2 border border-line bg-gradient-to-br from-paper to-card p-4">
        <p className="text-[12px] font-medium text-body">三个数各答一件事</p>
        <ul className="mt-2 space-y-1.5 text-[11px] leading-5 text-muted">
          <li>· 序号：这是第几版预设内容</li>
          <li>· 内容指纹：内容有没有被改写</li>
          <li>· 目录标识：目录信息（含适用范围内）有没有变</li>
          <li>· 适用范围：当前软件能不能用它</li>
        </ul>
      </section>
    </aside>
  )
}

function Field(props: { icon: React.ReactNode; term: string; value: string; hint: string; mono?: boolean }) {
  return (
    <div>
      <dt className="flex items-center gap-1.5 text-[11px] text-muted">
        <span className="text-brand">{props.icon}</span>
        {props.term}
      </dt>
      <dd className={`mt-0.5 text-[12px] text-body ${props.mono ? 'num break-all' : ''}`}>{props.value}</dd>
      <p className="text-[10px] text-muted">{props.hint}</p>
    </div>
  )
}
