export const site = {
  /**
   * Polar's checkout links. At the first release: the live links, and test: false.
   * Keep Polar's default tax behavior, "Location based": the pages say where tax is included.
   * `team` stays null until Luca has created the product in Polar (docs/adr/0004); its buttons then ask people to write.
   */
  checkout: {
    lifetime:
      "https://sandbox-api.polar.sh/v1/checkout-links/polar_cl_z8ui5z2d9oZAGT2bmfQUCqXKvoAfHjpxUOgbD2toQJz/redirect",
    pro: "https://sandbox-api.polar.sh/v1/checkout-links/polar_cl_qJsAD1JRLhengju0VKGtg9tSvnlMlRL0Al14q1N9WGX/redirect",
    // SAFETY: only widens null to the type it has once the product exists.
    team: null as string | null,
    test: true,
  },
  /** The public support address. There is none yet: pages show [CONTACT EMAIL] until it is set. Never a private address. */
  // SAFETY: only widens null to the type it has once the address exists.
  contact: null as string | null,
  description:
    "One dash away: Dashflow is an open-source launcher, window switcher and clipboard history for your Mac.",
  /** Set at the first release. Until then every download button leads to #get. */
  // SAFETY: only widens null to the type it has from the first release on.
  downloadUrl: null as string | null,
  github: "https://github.com/itslucadev/dashflow",
  name: "Dashflow",
  /** Polar's hosted customer portal. At the first release: the live organization's URL, and test: false. */
  portal: { test: true, url: "https://sandbox.polar.sh/dashflow-inc/portal" },
  /** In US dollars. Pro and Lifetime: decided in docs/adr/0002. `team`, per person and year: a PROPOSAL (docs/adr/0004) for Luca to confirm. */
  price: { lifetime: "$34.99", team: "$12.99", yearly: "$14.99" },
  /** The smallest Dashflow Team. A PROPOSAL like its price. */
  teamMinimum: 3,
  /**
   * The final address, such as "https://example.com", set at the first release. It turns on canonical links, the sitemap, link previews and
   * breadcrumbs. Until then every page asks search engines not to list it.
   */
  // SAFETY: only widens null to the type it has once the domain exists.
  url: null as string | null,
  title: "Dashflow: launcher, window switcher and clipboard for Mac",
};
