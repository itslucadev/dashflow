/** Who sells Dashflow, as the law wants it on the legal notice, the privacy policy and the terms. */
interface Seller {
  name: string;
  /** Undefined outside Vercel: the pages then show a visible gap. */
  street: string | undefined;
  /** Postcode and city. */
  city: string | undefined;
  /** The company that runs the mailbox behind `contact`, such as "Fastmail Pty Ltd, Australia". */
  mailProvider: string;
  /** The numbers only if there are any; without them there is no line. */
  vatId?: string;
  businessId?: string;
  register?: string;
}

export const site = {
  /**
   * Polar's checkout links. At the first release: the live links, and test: false.
   * Keep Polar's default tax behavior, "Location based": the pages say where tax is included.
   * `team` stays null until Luca has created the product in Polar (docs/adr/0004); its buttons then ask people to write.
   */
  checkout: {
    lifetime:
      "https://buy.polar.sh/polar_cl_2k02tHPOzVjcSUqs4BLVchNddUjD0aAZJdBxQ34XgqH",
    pro: "https://buy.polar.sh/polar_cl_fv8NW2Jb6s1aiQLnt3WyasiZt7LmTYAVW7anw073uaB",
    // SAFETY: only widens null to the type it has once the product exists.
    team: null as string | null,
    test: false,
  },
  /** The public support address, the one lucabecker.dev shows too. */
  contact: "mail@lucabecker.dev",
  description:
    "One dash away: Dashflow is an open-source launcher, window switcher and clipboard history for your Mac.",
  /** Set at the first release. Until then every download button leads to #get. */
  // SAFETY: only widens null to the type it has from the first release on.
  downloadUrl:
    "https://github.com/itslucadev/dashflow/releases/download/v1.0.0/Dashflow-1.0.0.dmg" as
      | string
      | null,
  github: "https://github.com/itslucadev/dashflow",
  name: "Dashflow",
  /** Polar's hosted customer portal. At the first release: the live organization's URL, and test: false. */
  portal: { test: false, url: "https://polar.sh/dashflow/portal" },
  /**
   * Public on three pages. The home address comes from the environment (Vercel's project settings): this repository is public, its history
   * keeps everything, and a copy of the site must not name Luca's address. The build refuses `url` without it.
   */
  // SAFETY: only widens to the optional numbers.
  seller: {
    city: process.env.SELLER_CITY,
    mailProvider: "Hostinger",
    name: "Luca Becker",
    street: process.env.SELLER_STREET,
  } as Seller,
  /** In US dollars. Pro and Lifetime: decided in docs/adr/0002. `team`, per person and year: a PROPOSAL (docs/adr/0004) for Luca to confirm. */
  price: { lifetime: "$34.99", team: "$12.99", yearly: "$14.99" },
  /** The smallest Dashflow Team. A PROPOSAL like its price. */
  teamMinimum: 3,
  /**
   * The final address, such as "https://example.com", set at the first release. It turns on canonical links, the sitemap, link previews and
   * breadcrumbs. Until then every page asks search engines not to list it.
   */
  // SAFETY: only widens null to the type it has once the domain exists.
  url: "https://getdashflow.app" as string | null,
  title: "Dashflow: launcher, window switcher and clipboard for Mac",
};
