import { Section } from './Section'

export function ServicesSection({ services }: { services: string[] }) {
  return (
    <Section title="Services">
      {services.length === 0 ? (
        <p className="muted">No services listed in the seed.</p>
      ) : (
        <ul className="chips">
          {services.map((s) => (
            <li key={s} className="chip">
              {s}
            </li>
          ))}
        </ul>
      )}
    </Section>
  )
}
