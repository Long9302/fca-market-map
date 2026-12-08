/** The seed's fca_url links are a year old, so search the Register by FRN. */
export const registerSearchUrl = (frn: string) =>
  `https://register.fca.org.uk/s/search?q=${encodeURIComponent(frn)}&type=Companies`
