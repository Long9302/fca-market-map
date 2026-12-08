export function ComingSoon({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="coming-soon">
      <h2>{title}</h2>
      <p className="muted">{children}</p>
    </section>
  )
}
