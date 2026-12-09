import { serviceLabel } from '../text'
import { Section } from './Section'

export function ServicesSection({ services }: { services: string[] }) {
  return (
    <Section title="Services">
      {services.length === 0 ? (
        <p className="muted">No services listed in the seed.</p>
      ) : (
        <p className="services">{services.map(serviceLabel).join(' · ')}</p>
      )}
    </Section>
  )
}
